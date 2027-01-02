//! Dispositivi collegati: elenco, riconoscimento, programmi consigliati,
//! impostazioni e immagini, con la parte di API che li mostra ai client.

use super::*;

const FACTS_REFRESH: Duration = Duration::from_secs(300);

/// Programmi trovati, salvati per averli subito al prossimo avvio.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedPrograms {
    at: u64,
    programs: Vec<lanusb_core::software::InstalledApp>,
}

fn programs_file(dir: &std::path::Path) -> PathBuf {
    dir.join("programmi.json")
}

fn save_programs(dir: &std::path::Path, list: &[lanusb_core::software::InstalledApp]) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(j) = serde_json::to_vec(&SavedPrograms { at, programs: list.to_vec() }) {
        let tmp = programs_file(dir).with_extension("tmp");
        if std::fs::write(&tmp, j).is_ok() {
            let _ = std::fs::rename(tmp, programs_file(dir));
        }
    }
}

fn load_programs(dir: &std::path::Path) -> Option<(Vec<lanusb_core::software::InstalledApp>, std::time::SystemTime)> {
    let s: SavedPrograms = serde_json::from_slice(&std::fs::read(programs_file(dir)).ok()?).ok()?;
    Some((s.programs, std::time::UNIX_EPOCH + Duration::from_secs(s.at)))
}

impl Server {
    /// Rilegge i dispositivi dal backend e allinea lo stato.
    pub fn refresh_devices(&self) {
        let locals = self.locals();
        {
            // Rimasti in errore dopo un collegamento caduto: rifiuterebbero
            // ogni nuovo tentativo. Non insieme agli altri comandi.
            let _turn = self.apply_turn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (busid, r) in self.cfg.backend.recover() {
                match r {
                    Ok(()) => tracing::warn!("{busid}: bloccato in errore dopo un collegamento caduto, rimesso in condivisione"),
                    Err(e) => tracing::warn!("{busid}: bloccato in errore, ripristino non riuscito: {e}"),
                }
            }
        }
        let list = match self.cfg.backend.list() {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("lettura dispositivi non riuscita: {e}");
                return;
            }
        };
        let now = self.now();
        let mut effects = Vec::new();
        let mut awake = Vec::new();
        let announce = self.scanned.swap(true, std::sync::atomic::Ordering::SeqCst);
        let mut news: Vec<(DeviceKey, String, crate::events::EventKind)> = Vec::new();
        {
            let mut g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let inner = &mut *g;
            let seen: Vec<DeviceKey> = list.iter().map(UsbDeviceInfo::key).collect();
            for info in list {
                let key = info.key();
                match inner.devices.get_mut(&key) {
                    Some(e) => {
                        if !e.online {
                            tracing::info!("{} di nuovo collegato", e.info.description);
                            news.push((key.clone(), e.info.description.clone(), crate::events::EventKind::Plugged));
                        }
                        e.info = info;
                        e.online = true;
                    }
                    None => {
                        let detected = classify(&info).0;
                        let mut settings = match inner.store.get_or_create(&key, detected) {
                            Ok(s) => s,
                            Err(e) => {
                                tracing::error!("salvataggio impostazioni non riuscito: {e}");
                                DeviceSettings::for_kind(detected)
                            }
                        };
                        let (kind, kind_reason) = kind_of(&info, &mut settings.kind_override);
                        let kind_reason = kind_reason.to_string();
                        let special = special_of(&settings, &info, kind);
                        tracing::info!("nuovo dispositivo {} ({}) {key}: {}{}, {}", info.description, info.busid, kind.label_it(), special.map(|s| format!(" · {}", s.label())).unwrap_or_default(), settings.mode.label_it());
                        let mut e = DeviceEntry { info, kind, kind_reason, settings, arbiter: Arbiter::new(Mode::Disabled, Default::default()), online: true, gone: now, special, physical: self.cfg.backend.physical() };
                        e.arbiter = Arbiter::new(e.settings.mode, e.policy());
                        news.push((key.clone(), e.info.description.clone(), crate::events::EventKind::Plugged));
                        inner.devices.insert(key.clone(), e);
                    }
                }
            }
            for (key, e) in inner.devices.iter_mut() {
                if e.online && !seen.contains(key) {
                    tracing::info!("{} scollegato dal server", e.info.description);
                    news.push((key.clone(), e.info.description.clone(), crate::events::EventKind::Unplugged));
                    e.online = false;
                    e.gone = now;
                    let acts = e.arbiter.device_removed(now);
                    collect_effects(e, &acts, self.cfg.share_keeps_local_access, &locals, &mut effects);
                }
            }
            drop_gone(&mut inner.devices, now);
            close_stale_tunnels(&inner.devices, &mut inner.tunnels);
            // Gaming e lavori lunghi: niente sospensione automatica USB.
            inner.awake.retain(|(b, k)| inner.devices.get(k).is_some_and(|e| e.online && e.info.busid == *b && e.usage().keep_awake()));
            for (k, e) in &inner.devices {
                let id = (e.info.busid.clone(), k.clone());
                if e.online && e.usage().keep_awake() && !inner.awake.contains(&id) {
                    inner.awake.insert(id);
                    awake.push(e.info.busid.clone());
                }
            }
            for e in inner.devices.values() {
                if e.online {
                    desired_share_state(e, self.cfg.share_keeps_local_access, &locals, &mut effects);
                    enforce_attachment(e, &inner.client_ips, &inner.tunnels, &mut effects);
                }
            }
        }
        if announce {
            for (key, name, kind) in news {
                self.events.push(&key.0, &name, kind);
            }
        }
        for busid in awake {
            match self.cfg.backend.keep_awake(&busid) {
                Ok(true) => tracing::info!("{busid}: sospensione automatica USB spenta"),
                Ok(false) => {}
                Err(e) => tracing::warn!("{busid}: sospensione automatica USB non spenta: {e}"),
            }
        }
        self.apply(effects);
    }

    /// Stampanti senza coda di stampa: la si cerca tra le code del sistema
    /// (porta USB con lo stesso VID/PID e numero di serie, o modello nel nome)
    /// e, se si trova con sicurezza, si salva nelle impostazioni. Un tentativo
    /// al minuto per stampante: il driver può arrivare dopo il dispositivo.
    pub(super) fn detect_print_queues(&self) {
        let todo: Vec<(DeviceKey, UsbDeviceInfo)> = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut probe = self.queue_probe.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            probe.retain(|k, _| g.devices.get(k).is_some_and(|e| e.settings.printer_queue.is_none()));
            g.devices
                .iter()
                .filter(|(_, e)| e.online && e.kind == DeviceKind::Printer && e.settings.printer_queue.is_none() && e.arbiter.holder_client().is_none())
                .filter(|(k, _)| probe.get(*k).is_none_or(|t| t.elapsed() >= Duration::from_secs(60)))
                .map(|(k, e)| (k.clone(), e.info.clone()))
                .collect()
        };
        if todo.is_empty() {
            return;
        }
        {
            let mut probe = self.queue_probe.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (k, _) in &todo {
                probe.insert(k.clone(), std::time::Instant::now());
            }
        }
        let queues = match self.cfg.spooler.queue_details() {
            Ok(q) => q,
            Err(e) => {
                tracing::debug!("elenco delle code di stampa non riuscito: {e}");
                return;
            }
        };
        for (key, info) in todo {
            let name = info.product.clone().filter(|p| !p.trim().is_empty()).map(|p| format!("{} {p}", info.description)).unwrap_or_else(|| info.description.clone());
            let Some(q) = lanusb_core::spooler::find_queue(&queues, info.vid, info.pid, info.serial.as_deref(), &name) else { continue };
            let mut g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let inner = &mut *g;
            let Some(e) = inner.devices.get_mut(&key).filter(|e| e.settings.printer_queue.is_none()) else { continue };
            e.settings.printer_queue = Some(q.clone());
            if let Err(err) = inner.store.set(key.clone(), e.settings.clone()) {
                tracing::warn!("coda di stampa di {} non salvata: {err}", e.info.description);
            }
            tracing::info!("{}: coda di stampa trovata da sola: {q}", e.info.description);
        }
    }

    /// Rilegge driver, code, scanner e programmi installati (lento: fuori
    /// dal lucchetto dello stato, in un thread a parte).
    pub fn refresh_facts(&self, force: bool) {
        if !self.cfg.gather_facts {
            return;
        }
        {
            let mut f = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let due = f.at.is_none_or(|t| t.elapsed() >= FACTS_REFRESH);
            if !(due || force || f.rescan) || f.searching {
                return;
            }
            f.searching = true;
            f.rescan = false;
        }
        let t0 = std::time::Instant::now();
        let host = recognize::gather::host_facts();
        let raw = software::installed();
        let mut f = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        f.host = host;
        match raw {
            Ok(list) => {
                f.installed = software::match_catalog(&list);
                f.searched_at = Some(std::time::SystemTime::now());
                save_programs(&self.cfg.data_dir, &list);
                tracing::info!("ricerca programmi finita in {} ms: {} installati, {} noti per i dispositivi", t0.elapsed().as_millis(), list.len(), f.installed.len());
            }
            Err(e) => tracing::warn!("ricerca programmi non riuscita: {e}"),
        }
        f.at = Some(std::time::Instant::now());
        f.searching = false;
    }

    /// Thread della ricerca: subito i risultati salvati dall'ultima volta,
    /// poi una ricerca nuova ogni pochi minuti o quando la si chiede.
    pub fn spawn_facts(self: &Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) {
        if !self.cfg.gather_facts {
            return;
        }
        if let Some((list, at)) = load_programs(&self.cfg.data_dir) {
            let mut f = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            f.installed = software::match_catalog(&list);
            f.searched_at = Some(at);
        }
        let me = self.clone();
        let _ = std::thread::Builder::new().name("lanusb-programmi".into()).spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                // Un errore qui non deve fermare il servizio.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.refresh_facts(false))).is_err() {
                    me.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).searching = false;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }

    /// Stato della ricerca programmi, per la finestra.
    pub fn programs_status(&self) -> serde_json::Value {
        let f = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::json!({
            "searching": f.searching || f.rescan,
            "searched_at": f.searched_at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| lanusb_core::time::rfc3339(d.as_secs())),
            "found": f.installed.len(),
            "available": self.cfg.gather_facts,
        })
    }

    pub fn request_rescan(&self) {
        self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).rescan = true;
    }

    /// Profilo di riconoscimento di un dispositivo.
    pub fn profile(&self, key: &DeviceKey) -> Option<DeviceProfile> {
        let (info, settings) = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let e = g.devices.get(key)?;
            (e.info.clone(), e.settings.clone())
        };
        let mut p = self.profile_found(key, info)?;
        // Scelte a mano: programmi tolti e programmi aggiunti.
        p.apps.retain(|a| !settings.hidden_programs.iter().any(|h| h == a.id.as_ref()));
        for (i, m) in settings.programs.iter().enumerate() {
            p.apps.insert(
                i,
                recognize::AppSuggestion {
                    id: format!("manual:{}", m.exe).into(),
                    name: m.name.clone().into(),
                    installed: true,
                    version: None,
                    role: lanusb_core::catalog::AppRole::Main,
                    remote_app: false,
                    processes: vec![m.process()],
                },
            );
        }
        Some(p)
    }

    fn profile_found(&self, key: &DeviceKey, info: lanusb_core::model::UsbDeviceInfo) -> Option<DeviceProfile> {
        let mut f = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut p = recognize::profile(&info, &f.host, &f.installed);
        let held = p.access.contains(&recognize::Access::HeldBySharing);
        if held {
            if let Some(last) = f.last_local.get(key) {
                p.drivers = last.drivers.clone();
                let extra: Vec<_> = last.access.iter().filter(|a| !p.access.contains(a)).cloned().collect();
                p.access.extend(extra);
                p.recommendation = last.recommendation.clone();
            }
        } else {
            f.last_local.insert(key.clone(), p.clone());
        }
        Some(p)
    }

    /// Segno dell'immagine del dispositivo; la prima volta la cerca in
    /// sottofondo (comparirà al prossimo aggiornamento della finestra).
    fn device_image_token(&self, key: &DeviceKey, e: &DeviceEntry) -> Option<String> {
        if self.images.start_lookup(&key.0) {
            let lookup = crate::device_image::Lookup { vid: e.info.vid, pid: e.info.pid, queue: e.settings.printer_queue.clone(), system: self.cfg.gather_facts };
            let (images, k) = (self.images.clone(), key.0.clone());
            match tokio::runtime::Handle::try_current() {
                Ok(h) => {
                    h.spawn(async move {
                        images.resolve(&k, lookup).await;
                    });
                }
                Err(_) => {
                    // Fuori dal runtime (non succede): si riproverà.
                    self.images.cancel_lookup(&k);
                }
            }
        }
        self.images.token(&key.0)
    }

    /// La richiesta arriva dal PC server: da solo, o con la sua stessa identità
    /// passando dall'indirizzo di rete.
    pub(super) fn at_server(&self, addr: &SocketAddr, who: &Option<axum::Extension<AuthClient>>) -> bool {
        addr.ip().is_loopback() || who.as_ref().is_none_or(|w| w.0.id == self.identity.id())
    }

    pub(super) fn device_view(&self, key: &DeviceKey, e: &DeviceEntry, now: Millis) -> DeviceView {
        DeviceView {
            key: key.clone(),
            busid: e.info.busid.clone(),
            name: e.settings.display_name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| e.info.description.clone()),
            description: e.info.description.clone(),
            kind: e.kind,
            kind_reason: e.kind_reason.clone(),
            mode: e.settings.mode,
            online: e.online,
            attached_client: e.info.attached_client.clone(),
            printer_queue: e.settings.printer_queue.clone(),
            state: e.arbiter.snapshot(now),
            vid: e.info.vid,
            pid: e.info.pid,
            serial: e.info.serial.clone(),
            services: services(e),
            functions: e.functions(),
            special: e.special,
            usage: e.usage(),
            device_type: lanusb_core::types::chosen(e.settings.device_type.as_deref(), e.settings.kind_override).map(|t| t.id.to_string()),
            image: self.device_image_token(key, e),
            group: e.settings.group.clone(),
            note: e.settings.note.clone(),
            hours: e.settings.hours,
            closed: e.settings.hours.is_some_and(|h| { let (d, m) = crate::favorites::local_clock(); !h.contains(d, m) }),
            pool: e.settings.pool && e.kind == DeviceKind::Printer,
            pool_id: Self::pool_group(e),
            pool_mix: e.settings.pool_mix,
            pool_roll: e.settings.pool_roll,
            mini: e.settings.mini && e.kind == DeviceKind::Printer,
        }
    }

    /// Ammesso, e nell'orario di condivisione. Il PC che ospita il
    /// dispositivo lo usa sempre.
    pub(super) fn may_use(&self, st: &DeviceSettings, client: &str) -> bool {
        st.is_allowed(client) && (st.hours.is_none() || client == self.cfg.name || st.open_at(crate::favorites::local_clock()))
    }

    /// Fuori orario: quando torna disponibile.
    pub(super) fn closed_text(&self, st: &DeviceSettings) -> Option<String> {
        let h = st.hours.filter(|_| !st.open_at(crate::favorites::local_clock()))?;
        Some(lanusb_core::tr!(format!("fuori orario: questo dispositivo è condiviso {}", h.text()), format!("outside sharing hours: this device is shared {}", h.text())))
    }
}

/// Modi d'uso che il server offre ai client per un dispositivo condiviso.
pub(super) fn services(e: &DeviceEntry) -> Vec<String> {
    if e.settings.mode == Mode::Disabled {
        return Vec::new();
    }
    let mut v = Vec::new();
    if e.policy().allow_exclusive_borrow {
        v.push("physical");
    }
    match e.kind {
        DeviceKind::Printer if e.settings.printer_queue.is_some() => v.push("print"),
        DeviceKind::Scanner => v.push("scan"),
        // La multifunzione scansiona anche senza coda di stampa.
        DeviceKind::Printer => {}
        DeviceKind::Webcam => v.push("video"),
        DeviceKind::Storage => v.push("files"),
        DeviceKind::Bluetooth => v.push("bluetooth"),
        DeviceKind::Network => v.push("internet"),
        // Il mirino dal vivo si usa anche come webcam («video»).
        DeviceKind::StillCamera if e.settings.mode == Mode::AutoShare => v.extend(["camera", "video"]),
        _ => {}
    }
    if e.kind != DeviceKind::Scanner && e.can_scan() {
        v.push("scan");
    }
    if e.settings.mode == Mode::AutoShare && e.has_audio() {
        v.push("audio");
    }
    if e.settings.mode == Mode::AutoShare && e.has_serial() {
        v.push("serial");
    }
    v.into_iter().map(String::from).collect()
}

pub(super) async fn devices(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Json<Vec<DeviceView>> {
    let now = s.now();
    // I dispositivi bloccati li vede solo chi è davanti al server.
    let here = s.at_server(&addr, &who);
    // Fotocamere e microfoni dei telefoni collegati alla pagina web.
    let phones = s.portal.device_views();
    let v: Vec<DeviceView> = {
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut v: Vec<DeviceView> = g.devices.iter().filter(|(_, e)| here || e.settings.mode != Mode::Disabled).map(|(k, e)| {
            let mut d = s.device_view(k, e, now);
            // La finestrella all'avvio solo su chi può usarla.
            d.mini &= who.as_ref().is_none_or(|w| s.may_use(&e.settings, &w.name));
            d
        }).chain(phones).collect();
        v.sort_by_key(|d| g.store.rank(&d.key));
        v
    };
    Json(v)
}

#[derive(serde::Deserialize)]
pub(super) struct Order {
    keys: Vec<DeviceKey>,
}

/// L'ordine delle schede: lo cambia qualsiasi postazione abbinata e vale per tutte.
pub(super) async fn put_order(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Json(o): Json<Order>) -> Result<StatusCode, ApiErr> {
    let phones = s.portal.device_views();
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut now: Vec<DeviceKey> = g.devices.keys().cloned().chain(phones.into_iter().map(|d| d.key)).collect();
    now.sort_by_key(|k| g.store.rank(k));
    g.store.arrange(&now, &o.keys).map_err(|io| api_err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!(format!("salvataggio non riuscito: {io}"), format!("saving failed: {io}"))))?;
    tracing::info!("ordine dei dispositivi cambiato da {}", who.as_ref().map_or("questo PC", |w| w.name.as_str()));
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn device_profile(State(s): State<Arc<Server>>, Path(key): Path<String>) -> ApiResult<DeviceProfile> {
    match s.profile(&DeviceKey(key)) {
        Some(p) => Ok(Json(p)),
        None => err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")),
    }
}

pub(super) async fn programs_status(State(s): State<Arc<Server>>) -> Json<serde_json::Value> {
    Json(s.programs_status())
}

pub(super) async fn programs_rescan(State(s): State<Arc<Server>>) -> Json<serde_json::Value> {
    s.request_rescan();
    Json(s.programs_status())
}

/// Un programma di questo PC da offrire ai client.
#[derive(serde::Serialize)]
pub(super) struct Offerable {
    #[serde(flatten)]
    program: software::Program,
    /// Dispositivi per cui è fatto, secondo il catalogo.
    devices: Vec<DeviceKey>,
}

/// I programmi che si aprono da questo PC. Solo per chi è davanti al server:
/// i client non devono sapere che cosa c'è installato.
pub(super) async fn programs_list(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> ApiResult<Vec<Offerable>> {
    if !s.at_server(&addr, &who) {
        return err(StatusCode::FORBIDDEN, lanusb_core::tr!("i programmi remoti si scelgono dal PC server", "remote programs are chosen on the server PC"));
    }
    if !s.cfg.gather_facts {
        return Ok(Json(vec![]));
    }
    tokio::task::spawn_blocking(move || {
        let known = load_programs(&s.cfg.data_dir).map(|p| p.0).unwrap_or_default();
        let keys: Vec<DeviceKey> = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.keys().cloned().collect();
        // Per ogni dispositivo, i nomi dei programmi fatti per lui.
        let made: Vec<(DeviceKey, Vec<String>)> = keys.into_iter().filter_map(|k| s.profile(&k).map(|p| (k, p.apps.into_iter().filter(|a| a.installed).flat_map(|a| a.processes).collect()))).collect();
        let list = software::startable(&known).into_iter().map(|program| {
            let file = program.exe.rsplit(['\\', '/']).next().unwrap_or_default();
            let file = file.to_lowercase().trim_end_matches(".exe").to_string();
            let devices = made.iter().filter(|(_, names)| names.iter().any(|n| lanusb_core::catalog::glob_match(n.to_lowercase().trim_end_matches(".exe"), &file))).map(|(k, _)| k.clone()).collect();
            Offerable { program, devices }
        });
        Json(list.collect())
    })
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

pub(super) async fn get_settings(State(s): State<Arc<Server>>, Path(key): Path<String>) -> ApiResult<DeviceSettings> {
    let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match g.devices.get(&DeviceKey(key)) {
        Some(e) => Ok(Json(e.settings.clone())),
        None => err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")),
    }
}

/// Categoria speciale: quella del tipo scelto a mano, altrimenti riconosciuta.
fn special_of(s: &DeviceSettings, info: &UsbDeviceInfo, kind: DeviceKind) -> Option<Special> {
    match lanusb_core::types::chosen(s.device_type.as_deref(), s.kind_override) {
        Some(t) => t.special,
        None => detect_special(info, kind),
    }
}

/// Un client cambia le impostazioni di un dispositivo: non può far aprire
/// al server programmi che nessuno ha scelto lì, né usare i nomi dei
/// dispositivi per passare opzioni ai programmi.
fn remote_change_allowed(old: &DeviceSettings, new: &DeviceSettings, client: &str) -> Result<(), String> {
    if !old.is_allowed(client) {
        return Err(lanusb_core::tr!("questo client non può usare il dispositivo, quindi nemmeno cambiarne le impostazioni", "this client may not use the device, so it cannot change its settings either").into());
    }
    if let Some(a) = new.remote_apps.iter().find(|a| !old.remote_apps.iter().any(|o| o.exe == a.exe && o.args == a.args)) {
        return Err(lanusb_core::tr!(format!("«{}»: i programmi remoti si aggiungono solo dal server", a.name), format!("“{}”: remote programs can only be added on the server", a.name)));
    }
    let ids = [(&old.printer_queue, &new.printer_queue), (&old.scanner_id, &new.scanner_id), (&old.camera_id, &new.camera_id), (&old.audio_id, &new.audio_id), (&old.video_mode, &new.video_mode), (&old.video_codec, &new.video_codec)];
    if let Some(v) = ids.iter().filter(|(o, n)| o != n).filter_map(|(_, n)| n.as_deref()).find(|v| v.starts_with('-') || v.chars().any(char::is_control)) {
        return Err(lanusb_core::tr!(format!("valore non valido: {}", v.escape_debug()), format!("invalid value: {}", v.escape_debug())));
    }
    Ok(())
}

/// Immagine vera del dispositivo (vedi [`crate::device_image`]).
pub(super) async fn device_image(State(s): State<Arc<Server>>, Path(key): Path<String>) -> axum::response::Response {
    let img = match s.images.get(&key) {
        Some(i) => Some(i),
        None => {
            let lookup = {
                let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                g.devices.get(&DeviceKey(key.clone())).map(|e| crate::device_image::Lookup { vid: e.info.vid, pid: e.info.pid, queue: e.settings.printer_queue.clone(), system: s.cfg.gather_facts })
            };
            match lookup {
                Some(l) => s.images.resolve(&key, l).await,
                None => None,
            }
        }
    };
    match img {
        Some(i) => ([(axum::http::header::CONTENT_TYPE, i.content_type.to_string()), (axum::http::header::CACHE_CONTROL, "max-age=86400".to_string())], i.bytes.clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!("nessuna immagine per questo dispositivo", "no image for this device").into() })).into_response(),
    }
}

/// Foto scelta per il dispositivo.
pub(super) async fn put_device_image(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, body: axum::body::Bytes) -> ApiResult<serde_json::Value> {
    may_manage(&s, &addr, &who)?;
    if !s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.contains_key(&DeviceKey(key.clone())) {
        return err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device"));
    }
    match s.images.set_custom(&key, &body) {
        Ok(i) => Ok(Json(serde_json::json!({ "image": i.token() }))),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

pub(super) async fn delete_device_image(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>) -> Result<StatusCode, ApiErr> {
    may_manage(&s, &addr, &who)?;
    s.images.remove_custom(&key);
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie dall'elenco un dispositivo scollegato. Le impostazioni restano: se
/// torna ricompare com'era.
pub(super) async fn forget_device(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>) -> Result<StatusCode, ApiErr> {
    may_manage(&s, &addr, &who)?;
    let key = DeviceKey(key);
    let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match g.devices.get(&key) {
        None => return Err(api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device"))),
        Some(e) if e.online => return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo è collegato: prima staccalo dal server", "the device is plugged in: unplug it from the server first"))),
        Some(e) => tracing::info!("{} tolto dall'elenco a mano", e.info.description),
    }
    g.devices.remove(&key);
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn put_settings(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    who: Option<axum::Extension<AuthClient>>,
    Path(key): Path<String>,
    Json(mut new): Json<DeviceSettings>,
) -> ApiResult<DeviceView> {
    let remote = may_manage(&s, &addr, &who)?;
    let key = DeviceKey(key);
    let now = s.now();
    let mut effects = Vec::new();
    let view = {
        let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let inner = &mut *g;
        let Some(e) = inner.devices.get_mut(&key) else {
            return err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device"));
        };
        if let Some(c) = &remote {
            if let Err(m) = remote_change_allowed(&e.settings, &new, c) {
                return err(StatusCode::FORBIDDEN, m);
            }
        }
        if let Err(io) = inner.store.set(key.clone(), new.clone()) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!(format!("salvataggio non riuscito: {io}"), format!("saving failed: {io}")));
        }
        // Una coda di stampa vecchia in pausa per noi va ripresa.
        if e.settings.printer_queue != new.printer_queue && e.arbiter.snapshot(now).shared_paused {
            if let Some(q) = &e.settings.printer_queue {
                effects.push(Effect::ResumeQueue(q.clone()));
            }
        }
        if new.kind_override.is_some() || e.settings.kind_override.is_some() {
            let (k, r) = kind_of(&e.info, &mut new.kind_override);
            e.kind = k;
            e.kind_reason = r.into();
        }
        e.special = special_of(&new, &e.info, e.kind);
        e.settings = DeviceSettings { mode: new.mode.normalized(), ..new };
        e.arbiter.set_policy(e.policy());
        let acts = e.arbiter.set_mode(e.settings.mode, now);
        log_actions(e, &acts, &s.events);
        collect_effects(e, &acts, s.cfg.share_keeps_local_access, &s.locals(), &mut effects);
        s.events.push(&key.0, &e.info.description, crate::events::EventKind::AppsChanged);
        tracing::info!("impostazioni di {} aggiornate da {}: {}", e.info.description, remote.as_deref().unwrap_or("questo PC"), e.settings.mode.label_it());
        s.device_view(&key, e, now)
    };
    let s2 = s.clone();
    tokio::task::spawn_blocking(move || s2.apply(effects)).await.ok();
    Ok(Json(view))
}

pub(super) async fn print_queues(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> ApiResult<Vec<String>> {
    may_manage(&s, &addr, &who)?;
    let s2 = s.clone();
    match tokio::task::spawn_blocking(move || s2.cfg.spooler.queues()).await {
        Ok(Ok(q)) => Ok(Json(q)),
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Quando rileggere l'elenco dei dispositivi USB. Su Windows ogni lettura è
/// un programma lanciato: se il sistema avvisa dei cambiamenti e nessuno ha
/// dispositivi in prestito, basta un'occhiata ogni tanto.
#[derive(Default)]
pub(super) struct ListPace {
    read: Option<std::time::Instant>,
    /// Ultimo movimento: per un po' si guarda spesso.
    stir: Option<std::time::Instant>,
    seen: u64,
}

impl ListPace {
    const CALM: Duration = Duration::from_secs(15);

    pub(super) fn due(&mut self, refresh: Duration, changes: Option<u64>, holding: bool, now: std::time::Instant) -> bool {
        let ago = |t: Option<std::time::Instant>| t.map(|t| now.saturating_duration_since(t));
        if changes.is_some_and(|c| c != self.seen) || holding || self.read.is_none() {
            self.seen = changes.unwrap_or_default();
            self.stir = Some(now);
        }
        let calm = changes.is_some() && ago(self.stir).is_some_and(|t| t >= Self::CALM);
        let due = !calm || ago(self.read).is_none_or(|t| t >= Self::CALM.max(refresh));
        if due {
            self.read = Some(now);
        }
        due
    }
}

#[cfg(test)]
mod pace_tests {
    use super::*;

    /// Letture in un'ora, con un giro ogni due secondi.
    fn reads(changes: impl Fn(u64) -> Option<u64>, holding: bool) -> usize {
        let (mut p, t0, two) = (ListPace::default(), std::time::Instant::now(), Duration::from_secs(2));
        (0..1800u64).filter(|n| p.due(two, changes(*n), holding, t0 + two * *n as u32)).count()
    }

    #[test]
    fn the_usb_list_is_read_often_only_when_it_matters() {
        assert_eq!(reads(|_| None, false), 1800, "senza avvisi dal sistema: come prima");
        assert_eq!(reads(|_| Some(0), true), 1800, "con un prestito in corso: come prima");
        let calm = reads(|_| Some(0), false);
        assert!(calm < 260, "{calm}");
        // Un dispositivo collegato si vede al giro successivo.
        let mut p = ListPace::default();
        let t0 = std::time::Instant::now();
        let s = Duration::from_secs;
        assert!(p.due(s(2), Some(0), false, t0));
        assert!(p.due(s(2), Some(0), false, t0 + s(100)));
        assert!(!p.due(s(2), Some(0), false, t0 + s(102)));
        assert!(p.due(s(2), Some(1), false, t0 + s(104)));
        assert!(p.due(s(2), Some(1), false, t0 + s(106)));
    }
}
