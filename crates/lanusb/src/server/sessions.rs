//! Prestiti in USB fisico: chiedere un dispositivo, aspettare il turno, tenerlo
//! vivo, rilasciarlo. La scelta di chi tocca è di [`lanusb_core::arbiter`]; qui
//! le decisioni diventano azioni (condividere, staccare, fermare le code).

use super::*;

/// Per quanto un dispositivo scollegato resta nell'elenco, di qualunque tipo.
const GONE_AFTER: Dur = Dur::mins(6);

/// Chi non torna esce dall'elenco. Le impostazioni restano salvate: se si
/// ricollega le ritrova.
pub(super) fn drop_gone(devices: &mut BTreeMap<DeviceKey, DeviceEntry>, now: Millis) {
    devices.retain(|_, e| {
        let stay = e.online || now.since(e.gone) < GONE_AFTER;
        if !stay {
            tracing::info!("{} non è tornato: tolto dall'elenco", e.info.description);
        }
        stay
    });
}

impl Server {
    /// Code lasciate in pausa da un prestito che il servizio non ha visto
    /// finire (PC riavviato o spento): Windows e CUPS ricordano la pausa, e
    /// senza riprenderle le stampe restavano ferme.
    pub(super) fn resume_leftover_queues(&self) {
        let left = self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).leftover();
        for q in left {
            // Insieme agli altri effetti, uno alla volta: così non si riprende
            // una coda che un prestito nuovo sta mettendo in pausa.
            let _turn = self.apply_turn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if !self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_leftover(&q) {
                continue;
            }
            match self.cfg.spooler.resume(&q) {
                Ok(()) => {
                    self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&q);
                    tracing::info!("coda «{q}» ripresa: era in pausa per un prestito USB interrotto dal riavvio");
                }
                Err(e) => {
                    let gone = self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).failed(&q);
                    if gone {
                        tracing::warn!("coda «{q}» rimasta in pausa e non ripresa: {e}");
                    }
                }
            }
        }
    }

    /// AutoShare: stato delle code di stampa → arbitro.
    pub(super) fn refresh_shared_status(&self) {
        let queues: Vec<(DeviceKey, String)> = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            g.devices
                .iter()
                .filter(|(_, e)| e.online && e.settings.mode == Mode::AutoShare)
                .filter_map(|(k, e)| e.settings.printer_queue.clone().map(|q| (k.clone(), q)))
                .collect()
        };
        for (key, queue) in queues {
            let busy = match self.cfg.spooler.job_count(&queue) {
                Ok(n) => n > 0,
                Err(e) => {
                    tracing::debug!("coda {queue}: {e}");
                    continue;
                }
            };
            let now = self.now();
            if let Some(e) = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get_mut(&key) {
                e.arbiter.set_shared_busy(busy, now);
            }
        }
    }

    /// Valuta le regole di tutti i dispositivi ed esegue le conseguenze.
    pub fn tick(&self) {
        let now = self.now();
        let locals = self.locals();
        let mut effects = Vec::new();
        {
            let mut g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let inner = &mut *g;
            for e in inner.devices.values_mut() {
                let acts = e.arbiter.tick(now);
                log_actions(e, &acts, &self.events);
                collect_effects(e, &acts, self.cfg.share_keeps_local_access, &locals, &mut effects);
            }
            // Ricorda quali sessioni appartengono a quale dispositivo.
            let mut new_sessions = Vec::new();
            for (k, e) in &inner.devices {
                if let Some(s) = e.arbiter.holder_session() {
                    new_sessions.push((s, k.clone()));
                }
            }
            for (s, k) in new_sessions {
                inner.sessions.insert(s, k);
            }
            // Richieste e sessioni finite: l'arbitro le ha già dimenticate.
            let devices = &inner.devices;
            inner.requests.retain(|id, k| devices.get(k).is_some_and(|e| e.arbiter.knows_request(*id)));
            inner.sessions.retain(|s, k| devices.get(k).is_some_and(|e| e.arbiter.knows_session(*s)));
        }
        self.apply(effects);
    }

    pub(super) fn apply(&self, effects: Vec<Effect>) {
        if effects.is_empty() {
            return;
        }
        crate::usbwatch::poke();
        // Uno alla volta e nell'ordine: rilascio e nuova concessione dello
        // stesso dispositivo non si accavallano.
        let _turn = self.apply_turn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for eff in effects {
            let b = &self.cfg.backend;
            if let Effect::Share(busid) = &eff {
                self.serial.free(busid);
                self.tether.free(busid);
                self.disktest.free(busid);
                self.release_disk(busid);
            }
            let res = match &eff {
                Effect::Share(busid) => b.share(busid),
                Effect::Unshare(busid) => b.unshare(busid),
                Effect::Disconnect(busid) => b.disconnect(busid),
                Effect::PauseQueue(q) => {
                    self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).add(q);
                    self.cfg.spooler.pause(q)
                }
                Effect::ResumeQueue(q) => {
                    let r = self.cfg.spooler.resume(q);
                    if r.is_ok() {
                        self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(q);
                    }
                    r
                }
            };
            match res {
                Ok(()) => tracing::info!("dispositivo: {eff:?} eseguito"),
                Err(e) => tracing::warn!("{eff:?} non riuscito: {e}"),
            }
        }
    }
}

pub(super) fn log_actions(e: &DeviceEntry, acts: &[Action], events: &crate::events::EventLog) {
    use crate::events::EventKind;
    let key = e.info.key().0;
    let key = key.as_str();
    let name = e.settings.display_name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
    // Passaggio: chi l'aveva prima è l'ultimo a cui è stato tolto.
    let mut last_revoked: Option<String> = None;
    for a in acts {
        match a {
            Action::Granted { client, .. } => events.push(key, &name, EventKind::Granted { client: client.clone(), from: last_revoked.take() }),
            Action::HandoffRequested { client, to, .. } => events.push(key, &name, EventKind::HandoffRequested { client: client.clone(), to: to.clone() }),
            Action::Revoked { client, reason, .. } => {
                events.push(key, &name, EventKind::Revoked { client: client.clone(), reason: *reason });
                last_revoked = Some(client.clone());
            }
            Action::PauseShared | Action::ResumeShared => {}
        }
        match a {
            Action::Granted { client, .. } => tracing::info!("{} assegnato a {client}", e.info.description),
            Action::HandoffRequested { client, to, .. } => tracing::info!("{}: chiesto a {client} di cederlo a {to}", e.info.description),
            Action::Revoked { client, reason, .. } => tracing::info!("{} tolto a {client}: {}", e.info.description, reason.label_it()),
            Action::PauseShared => tracing::info!("{}: coda in pausa per prestito USB", e.info.description),
            Action::ResumeShared => tracing::info!("{}: coda ripresa", e.info.description),
        }
    }
}

pub(super) fn collect_effects(e: &DeviceEntry, acts: &[Action], keeps_local: bool, locals: &std::collections::HashSet<String>, out: &mut Vec<Effect>) {
    let busid = e.info.busid.clone();
    for a in acts {
        match a {
            // Chi è su questo stesso PC usa il dispositivo direttamente:
            // USB fisico lo toglie a usbipd, AutoShare non cambia nulla.
            Action::Granted { client, .. } if locals.contains(client) => {
                if e.settings.mode == Mode::Physical && e.online && e.info.shared {
                    out.push(Effect::Unshare(busid.clone()));
                }
            }
            Action::Revoked { client, .. } if locals.contains(client) => {
                if e.settings.mode == Mode::Physical && e.online {
                    out.push(Effect::Share(busid.clone()));
                }
            }
            Action::Granted { .. } => {
                if e.settings.mode == Mode::AutoShare && !keeps_local && e.online {
                    out.push(Effect::Share(busid.clone()));
                }
            }
            Action::Revoked { .. } => {
                if e.online {
                    out.push(Effect::Disconnect(busid.clone()));
                    if e.settings.mode == Mode::AutoShare && !keeps_local {
                        out.push(Effect::Unshare(busid.clone()));
                    }
                }
            }
            Action::PauseShared => {
                if let Some(q) = &e.settings.printer_queue {
                    out.push(Effect::PauseQueue(q.clone()));
                }
            }
            Action::ResumeShared => {
                if let Some(q) = &e.settings.printer_queue {
                    out.push(Effect::ResumeQueue(q.clone()));
                }
            }
            Action::HandoffRequested { .. } => {}
        }
    }
}

/// Esportazione USB/IP coerente con la modalità.
pub(super) fn desired_share_state(e: &DeviceEntry, keeps_local: bool, locals: &std::collections::HashSet<String>, out: &mut Vec<Effect>) {
    let local = e.arbiter.holder_client().is_some_and(|c| locals.contains(c));
    let want = match e.settings.mode {
        Mode::Disabled => false,
        Mode::Physical => !local,
        // In AutoShare il server usa il dispositivo: esportato solo
        // durante un prestito, oppure sempre se il backend lo lascia usabile.
        Mode::AutoShare => keeps_local || (e.arbiter.holder_client().is_some() && !local),
    };
    if want && !e.info.shared {
        out.push(Effect::Share(e.info.busid.clone()));
    } else if !want && e.info.shared {
        out.push(Effect::Unshare(e.info.busid.clone()));
    }
}

/// Solo chi ha il dispositivo può esserci collegato: chiunque altro
/// (collegamento diretto alla porta 3240, o postazione che non ha ancora
/// scollegato dopo un passaggio) viene scollegato.
pub(super) fn enforce_attachment(e: &DeviceEntry, client_ips: &HashMap<String, IpAddr>, tunnels: &HashMap<String, Vec<TunnelEntry>>, out: &mut Vec<Effect>) {
    let Some(attached) = &e.info.attached_client else { return };
    let legit = match e.arbiter.holder_client() {
        None => false,
        Some(holder) => match (attached.parse::<IpAddr>().ok(), client_ips.get(holder)) {
            // Dal PC stesso: è il tunnel cifrato, e deve essere del titolare.
            (Some(a), _) if a.is_loopback() => tunnels.get(&e.info.busid).is_some_and(|v| v.iter().any(|t| t.client == holder)),
            (Some(a), Some(h)) => same_host(a, *h),
            // Indirizzo non noto (es. Linux non lo espone): ci si fida del titolare.
            _ => true,
        },
    };
    if !legit {
        tracing::warn!("{}: collegamento non autorizzato da {attached}, scollego", e.info.description);
        out.push(Effect::Disconnect(e.info.busid.clone()));
    }
}

/// Chiude i tunnel di chi non ha più il dispositivo (passato ad altri,
/// rilasciato, scollegato dal server).
pub(super) fn close_stale_tunnels(devices: &BTreeMap<DeviceKey, DeviceEntry>, tunnels: &mut HashMap<String, Vec<TunnelEntry>>) {
    for (busid, list) in tunnels.iter_mut() {
        let holder = devices.values().find(|e| &e.info.busid == busid && e.online).and_then(|e| e.arbiter.holder_session());
        list.retain(|t| {
            let keep = holder == Some(t.session);
            if !keep {
                tracing::info!("{busid}: chiudo il tunnel di {} (non ha più il dispositivo)", t.client);
                t.stop.cancel();
            }
            keep
        });
    }
    tunnels.retain(|_, v| !v.is_empty());
}

fn same_host(a: IpAddr, b: IpAddr) -> bool {
    let canon = |ip: IpAddr| match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    };
    canon(a) == canon(b)
}

pub(super) async fn use_device(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    who: Option<axum::Extension<AuthClient>>,
    Path(key): Path<String>,
    Json(req): Json<UseRequest>,
) -> ApiResult<UseResponse> {
    // Una postazione riconosciuta usa il nome registrato sul principale,
    // non quello che dichiara.
    let client = who.map(|w| w.0.name).unwrap_or(req.client).trim().to_string();
    if client.is_empty() {
        return err(StatusCode::BAD_REQUEST, lanusb_core::tr!("nome client mancante", "client name missing"));
    }
    let key = DeviceKey(key);
    let now = s.now();
    {
        let mut l = s.local_clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Lo stesso PC: chiede da 127.0.0.1 con il nome del server.
        if addr.ip().is_loopback() && client.eq_ignore_ascii_case(&s.cfg.name) {
            l.insert(client.clone());
        } else {
            l.remove(&client);
        }
    }
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let inner = &mut *g;
    inner.client_ips.insert(client.clone(), addr.ip());
    let Some(e) = inner.devices.get_mut(&key) else {
        return err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device"));
    };
    if !e.online {
        return err(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è collegato al server", "the device is not plugged into the server"));
    }
    if !s.may_use(&e.settings, &client) {
        return err(StatusCode::FORBIDDEN, s.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {client} non è ammesso per questo dispositivo"), format!("client {client} is not allowed for this device")).to_string()));
    }
    let priority = e.settings.priority_of(&client);
    match e.arbiter.request(&client, priority, req.urgent, now) {
        Ok(RequestOutcome::Queued(id)) => {
            inner.requests.insert(id, key);
            Ok(Json(UseResponse::Queued { request_id: id }))
        }
        Ok(RequestOutcome::AlreadyHolding(session)) => {
            Ok(Json(UseResponse::AlreadyHolding { session, busid: e.info.busid.clone(), usbip_port: USBIP_PORT, tunnel_port: s.tunnel_port(), local: s.local_clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&client) }))
        }
        Err(x) => err(StatusCode::CONFLICT, x.to_string()),
    }
}

pub(super) async fn poll(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>) -> ApiResult<PollResponse> {
    let id = RequestId(id);
    let now = s.now();
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let inner = &mut *g;
    let Some(key) = inner.requests.get(&id).cloned() else {
        return Ok(Json(PollResponse { status: PollStatus::Unknown, busid: None, usbip_port: None, tunnel_port: None, mode: None, local: false }));
    };
    let Some(e) = inner.devices.get_mut(&key) else {
        return Ok(Json(PollResponse { status: PollStatus::Unknown, busid: None, usbip_port: None, tunnel_port: None, mode: None, local: false }));
    };
    let status = e.arbiter.poll(id, now);
    let granted = matches!(status, PollStatus::Granted { .. });
    if let PollStatus::Granted { session } = &status {
        inner.sessions.insert(*session, key.clone());
    }
    Ok(Json(PollResponse {
        status,
        busid: granted.then(|| e.info.busid.clone()),
        usbip_port: granted.then_some(USBIP_PORT),
        tunnel_port: if granted { s.tunnel_port() } else { None },
        mode: Some(e.settings.mode),
        local: granted && e.arbiter.holder_client().is_some_and(|c| s.local_clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(c)),
    }))
}

pub(super) async fn cancel(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>) -> StatusCode {
    let id = RequestId(id);
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let inner = &mut *g;
    if let Some(key) = inner.requests.remove(&id) {
        if let Some(e) = inner.devices.get_mut(&key) {
            e.arbiter.cancel(id);
        }
    }
    StatusCode::NO_CONTENT
}

fn with_session<T>(s: &Server, id: uuid::Uuid, f: impl FnOnce(&mut DeviceEntry, SessionId, Millis) -> T) -> Option<T> {
    let session = SessionId(id);
    let now = s.now();
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let inner = &mut *g;
    let key = inner.sessions.get(&session)?.clone();
    let e = inner.devices.get_mut(&key)?;
    Some(f(e, session, now))
}

pub(super) async fn heartbeat(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>, Json(hb): Json<HeartbeatRequest>) -> Json<HeartbeatResponse> {
    let status = with_session(&s, id, |e, session, now| e.arbiter.heartbeat(session, &hb.report, now))
        .unwrap_or(lanusb_core::arbiter::HeartbeatStatus::Unknown);
    Json(HeartbeatResponse { status })
}

pub(super) async fn extend(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>) -> Json<ExtendResponse> {
    let extended = with_session(&s, id, |e, session, now| e.arbiter.extend(session, now)).unwrap_or(false);
    Json(ExtendResponse { extended })
}

pub(super) async fn release(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>) -> StatusCode {
    let keeps_local = s.cfg.share_keeps_local_access;
    let locals = s.locals();
    let events = s.events.clone();
    let effects = with_session(&s, id, |e, session, now| {
        let acts = e.arbiter.release(session, now);
        log_actions(e, &acts, &events);
        let mut out = Vec::new();
        collect_effects(e, &acts, keeps_local, &locals, &mut out);
        out
    })
    .unwrap_or_default();
    // Si risponde subito: il dispositivo torna al server dietro le quinte
    // (usbipd può metterci qualche secondo) e chi rilascia non aspetta.
    let s2 = s.clone();
    tokio::task::spawn_blocking(move || s2.apply(effects));
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod gone_tests {
    use super::*;

    fn entry(desc: &str, kind: DeviceKind, special: Option<Special>, online: bool) -> (DeviceKey, DeviceEntry) {
        let settings = DeviceSettings::for_kind(kind);
        let mut e = DeviceEntry {
            info: UsbDeviceInfo { description: desc.into(), ..Default::default() },
            kind,
            kind_reason: String::new(),
            arbiter: Arbiter::new(Mode::AutoShare, Default::default()),
            settings,
            online,
            gone: Millis(0),
            special,
            physical: true,
        };
        e.arbiter = Arbiter::new(Mode::AutoShare, e.policy());
        (DeviceKey(desc.into()), e)
    }

    #[test]
    fn unplugged_devices_leave_the_list() {
        let mut d: BTreeMap<DeviceKey, DeviceEntry> = [
            entry("chiavetta", DeviceKind::Storage, None, false),
            entry("disco collegato", DeviceKind::Storage, None, true),
            entry("webcam", DeviceKind::Webcam, None, false),
            entry("stampante", DeviceKind::Printer, None, false),
            entry("licenza", DeviceKind::Other, Some(Special::LicenseKey), false),
        ]
        .into();
        let names = |d: &BTreeMap<DeviceKey, DeviceEntry>| d.keys().map(|k| k.0.clone()).collect::<Vec<_>>();
        drop_gone(&mut d, Millis(6 * 60_000 - 1));
        assert_eq!(d.len(), 5);
        drop_gone(&mut d, Millis(6 * 60_000));
        assert_eq!(names(&d), ["disco collegato"]);
    }
}
