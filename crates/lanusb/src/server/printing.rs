//! La parte del server che riguarda i lavori: scansioni e stampe mandate dai
//! client, smistamento tra più stampanti, code del sistema, ristampe,
//! materiali e colori. La coda vera è in [`crate::jobs`], la scelta della
//! stampante in [`crate::pool`]: qui si collegano al server e alla sua API.

use super::*;
use crate::jobs::{JobDevice, JobKind, JobView, ScanRequest};
use lanusb_core::autoshare::jobs::JobId;

/// Stampante, precedenza, impostazioni e carta su cui deve uscire.
type Routed = (JobDevice, lanusb_core::model::Priority, lanusb_core::autoshare::print::PrintSettings, Option<crate::pool::Loaded>);

/// Il turno di una stampa che sta arrivando.
pub(super) type Turn = Arc<tokio::sync::Mutex<()>>;

/// Una stampa come la chiede il client.
struct Order {
    name: String,
    settings: lanusb_core::autoshare::print::PrintSettings,
    /// Proprio su questa stampante, anche con lo smistamento della coda.
    stay: bool,
    /// Numero dato dal client: la stessa richiesta due volte è una stampa sola.
    once: Option<String>,
}

/// Per smistare la carta montata si rilegge se è più vecchia di così.
const POOL_FRESH: Duration = Duration::from_secs(15);

impl Server {
    pub(super) fn job_device(key: &DeviceKey, e: &DeviceEntry) -> JobDevice {
        JobDevice {
            key: key.clone(),
            name: e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone()),
            busid: e.info.busid.clone(),
            scanner_id: e.settings.scanner_id.clone(),
            color_fix: e.settings.color_fix,
            printer_queue: e.settings.printer_queue.clone(),
            print_presets: e.settings.print_presets.clone(),
            paused: e.arbiter.holder_client().is_some(),
        }
    }

    /// Dispositivi che eseguono lavori adesso (collegati, in AutoShare).
    fn job_devices(&self) -> Vec<JobDevice> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices
            .iter()
            .filter(|(_, e)| e.online && e.settings.mode == Mode::AutoShare && (matches!(e.kind, DeviceKind::Scanner | DeviceKind::Printer) || e.can_scan()))
            .map(|(k, e)| Self::job_device(k, e))
            .collect()
    }

    fn job_target(&self, key: &str, client: &str, kind: JobKind) -> Result<(JobDevice, lanusb_core::model::Priority), (StatusCode, Json<ApiError>)> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = DeviceKey(key.to_string());
        let fail = |c: StatusCode, m: String| (c, Json(ApiError { error: m }));
        let e = g.devices.get(&key).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device").into()))?;
        if e.settings.mode != Mode::AutoShare {
            return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è condiviso dal server", "the device is not shared by the server").into()));
        }
        let ok_kind = match kind {
            JobKind::Scan => e.can_scan(),
            JobKind::Print => e.kind == DeviceKind::Printer,
        };
        if !ok_kind {
            return Err(fail(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è {}", e.info.description, if kind == JobKind::Scan { "uno scanner" } else { "una stampante" }), format!("{} is not {}", e.info.description, if kind == JobKind::Scan { "a scanner" } else { "a printer" }))));
        }
        if client.trim().is_empty() {
            return Err(fail(StatusCode::BAD_REQUEST, lanusb_core::tr!("nome client mancante", "client name missing").into()));
        }
        if !self.may_use(&e.settings, client) {
            return Err(fail(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {client} non è ammesso per questo dispositivo"), format!("client {client} is not allowed for this device"))).to_string()));
        }
        Ok((Self::job_device(&key, e), e.settings.priority_of(client)))
    }

    /// Stampanti su cui può stampare il telefono `client`.
    pub fn portal_printers(&self, client: &str) -> Vec<serde_json::Value> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices
            .iter()
            .filter(|(_, e)| e.online && e.kind == DeviceKind::Printer && e.settings.mode == Mode::AutoShare && e.settings.printer_queue.is_some() && self.may_use(&e.settings, client))
            .map(|(k, e)| serde_json::json!({ "key": k.0, "name": e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone()) }))
            .collect()
    }

    /// Foto da stampare mandata da un telefono (bloccante: scrive su disco).
    pub async fn portal_print(self: &Arc<Self>, key: &str, client: &str, name: &str, settings: lanusb_core::autoshare::print::PrintSettings, data: axum::body::Bytes) -> Result<JobView, ApiErr> {
        self.print_on(key, client, Order { name: name.into(), settings, stay: false, once: None }, data).await
    }

    /// Stampa su `key` o, con lo smistamento della coda, su chi conviene del suo
    /// gruppo. `stay`: proprio su quella (foglio dei colori, scelta a mano).
    async fn print_on(self: &Arc<Self>, key: &str, client: &str, order: Order, data: axum::body::Bytes) -> Result<JobView, ApiErr> {
        let Order { name, settings, stay, once } = order;
        let first = self.job_target(key, client, JobKind::Print)?;
        let whole = |p| (first.0.clone(), first.1, settings.clone(), p);
        let to = if stay { vec![whole(None)] } else { self.sort_queue(&first, client, &settings).await.unwrap_or_else(|| vec![whole(None)]) };
        let (s, client) = (self.clone(), client.to_string());
        let done = tokio::task::spawn_blocking(move || {
            // Le foto degli iPhone le stampanti non le aprono: diventano JPEG.
            let (name, data) = if crate::heif::is_heic(&data) {
                let j = crate::heif::to_jpeg(&data).map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("«{name}»: {e}")))?;
                (crate::heif::renamed(&name), axum::body::Bytes::from(j))
            } else {
                (name, data)
            };
            let mut out: Option<JobView> = None;
            let mut sent = Vec::new();
            let many = to.len() > 1;
            let target = to.first().map(|(d, ..)| (d.key.0.clone(), d.name.clone())).unwrap_or_default();
            for (dev, prio, st, paper) in to {
                let n = st.copies;
                let v = match s.jobs.print(&dev, &client, prio, &name, st, paper, &data, once.as_deref(), s.now()) {
                    Ok(v) => v,
                    // Divisa a metà (disco pieno…): o tutta o niente, così chi
                    // la rimanda non stampa due volte la parte già in coda.
                    Err(e) => {
                        sent.into_iter().for_each(|id| drop(s.jobs.cancel(id, None, s.now())));
                        return jobs_err(e).map(|Json(v)| v);
                    }
                };
                sent.push(v.id);
                let part = (dev.name.clone(), n);
                let v = out.get_or_insert(v);
                if many {
                    v.parts.push(part);
                }
            }
            if let Some(v) = &out {
                s.events.push(&target.0, &target.1, crate::events::EventKind::JobReceived { client, job: v.id.0.to_string(), title: v.title.clone() });
            }
            out.ok_or_else(|| api_err(StatusCode::INTERNAL_SERVER_ERROR, "print"))
        });
        done.await.unwrap_or_else(|e| Err(api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())))
    }

    /// Come [`Self::print_on`], ma la stessa richiesta arrivata due volte fa una
    /// stampa sola. Va avanti da sé: se chi l'ha mandata sparisce a metà, quando
    /// ci riprova trova la sua stampa già in coda.
    async fn print_once(self: &Arc<Self>, key: String, client: String, mut order: Order, data: axum::body::Bytes) -> Result<JobView, ApiErr> {
        order.once = order.once.filter(|t| (8..=64).contains(&t.len()));
        let Some(token) = order.once.clone() else { return self.print_on(&key, &client, order, data).await };
        let s = self.clone();
        let done = tokio::spawn(async move {
            let id = (client.clone(), token.clone());
            let turn = s.sending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(id).or_default().clone();
            let r = {
                let _turn = turn.lock().await;
                match s.jobs.sent(&client, &token) {
                    Some(v) => {
                        tracing::info!("stampa «{}» di {client} già in coda: la seconda richiesta non ne fa un'altra", order.name);
                        Ok(v)
                    }
                    None => s.print_on(&key, &client, order, data).await,
                }
            };
            drop(turn);
            s.sending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|_, t| Arc::strong_count(t) > 1);
            r
        });
        done.await.unwrap_or_else(|e| Err(api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())))
    }

    /// Il gruppo di stampanti con cui lavora questa, se lo smistamento è acceso:
    /// quello scelto o, senza, quelle dello stesso modello.
    pub(super) fn pool_group(e: &DeviceEntry) -> Option<String> {
        if !e.settings.pool || e.kind != DeviceKind::Printer {
            return None;
        }
        e.settings.pool_id.clone().filter(|g| !g.trim().is_empty()).or_else(|| Some(format!("{:04x}:{:04x}", e.info.vid?, e.info.pid?)))
    }

    /// Le stampanti che lavorano insieme a `key`. `key` è la prima; da sola il
    /// gruppo è vuoto.
    fn pool_of(&self, key: &DeviceKey, client: Option<&str>) -> Vec<JobDevice> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let on = |e: &DeviceEntry| Self::pool_group(e).filter(|_| e.settings.mode == Mode::AutoShare && e.settings.printer_queue.is_some());
        let Some((me, group)) = g.devices.get(key).and_then(|e| Some((e, on(e)?))) else { return vec![] };
        let mut v: Vec<JobDevice> = g
            .devices
            .iter()
            .filter(|(k, e)| *k != key && on(e).as_ref() == Some(&group) && client.is_none_or(|c| self.may_use(&e.settings, c)))
            .map(|(k, e)| Self::job_device(k, e))
            .collect();
        if v.is_empty() {
            return v;
        }
        v.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.key.0.cmp(&b.key.0)));
        v.insert(0, Self::job_device(key, me));
        v
    }

    /// Come stanno le stampanti di un gruppo: carta, ferme o no, lavoro davanti.
    async fn seats(&self, pool: &[JobDevice], age: Duration) -> Vec<crate::pool::Seat> {
        let mut found = Vec::new();
        for d in pool {
            let (online, roll, model) = {
                let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                g.devices.get(&d.key).map_or((false, None, None), |e| (e.online, e.settings.pool_roll, e.info.vid.zip(e.info.pid)))
            };
            let away = !online || d.paused;
            let st = match &d.printer_queue {
                Some(q) if !away => self.printer_state(q, age).await,
                _ => None,
            };
            let (load, stuck) = self.jobs.load(&d.key);
            found.push((crate::pool::Seat { model, unfit: false, loaded: roll.map(|w| crate::pool::Loaded::roll(w, None)), away, blocked: stuck || st.as_ref().is_some_and(crate::pool::blocked), load }, st.and_then(|s| s.paper)));
        }
        let papers: Vec<Option<crate::supplies::Paper>> = found.iter().map(|f| f.1.clone()).collect();
        let twin = |i: usize, p: &crate::supplies::Paper| p.guess && papers.iter().enumerate().any(|(j, o)| j != i && o.as_ref().is_some_and(|o| (o.width_mm, o.left_cm) == (p.width_mm, p.left_cm)));
        found
            .into_iter()
            .enumerate()
            .map(|(i, (mut s, p))| {
                // La stessa carta letta per due stampanti: non si sa di quale sia.
                if let Some(p) = p.filter(|p| s.loaded.is_none() && !twin(i, p)) {
                    s.loaded = crate::pool::Loaded::of(&p);
                }
                s
            })
            .collect()
    }

    /// Smistamento della coda: a chi mandare una stampa, e su quale carta deve
    /// uscire. None se il dispositivo lavora da solo.
    async fn sort_queue(self: &Arc<Self>, first: &(JobDevice, lanusb_core::model::Priority), client: &str, settings: &lanusb_core::autoshare::print::PrintSettings) -> Option<Vec<Routed>> {
        use lanusb_core::autoshare::driver::Kind;
        let pool = self.pool_of(&first.0.key, Some(client));
        let resolved = settings.resolve(&first.0.print_presets).ok().filter(|_| pool.len() > 1)?;
        let mut seats = self.seats(&pool, POOL_FRESH).await;
        // I nomi dei formati e delle voci li sa ogni driver (può metterci).
        let caps = self.pool_caps(&pool, &seats).await;
        let own = &caps[0];
        let size = resolved.media.as_deref().and_then(|m| crate::pool::size_of(m, own));
        // Per un altro modello la stampa va ridetta come vuole il suo driver.
        let mut said: Vec<Option<lanusb_core::autoshare::print::PrintSettings>> = Vec::new();
        for i in 0..seats.len() {
            let st = if i == 0 || seats[i].twin(&seats[0]) { None } else { crate::pool::refit(&resolved, own, &caps[i], seats[i].loaded.as_ref()) };
            seats[i].unfit = i > 0 && st.is_none() && !seats[i].twin(&seats[0]);
            said.push(st);
        }
        let to = crate::pool::choose(&seats, size, resolved.copies.max(1), self.pool_mix(&first.0.key));
        let routed: Vec<Routed> = to
            .into_iter()
            .map(|(i, copies)| {
                let mut st = lanusb_core::autoshare::print::PrintSettings { copies, ..said[i].clone().unwrap_or_else(|| resolved.clone()) };
                if i != 0 && said[i].is_none() {
                    st.preset = None;
                    // Un'altra superficie: il tipo di carta è quello che ha sotto lei.
                    let same = seats[0].loaded.as_ref().zip(seats[i].loaded.as_ref()).is_some_and(|(a, b)| a.finish == b.finish);
                    if !same {
                        st.media_type = None;
                        for o in own.options.iter().filter(|o| matches!(o.kind, Kind::Media)) {
                            st.options.remove(&o.key);
                        }
                    }
                }
                let prio = if i == 0 { first.1 } else { self.job_target(&pool[i].key.0, client, JobKind::Print).map_or(first.1, |t| t.1) };
                // La può prendere un'altra solo se il formato esce davvero da questa carta.
                let paper = seats[i].loaded.clone().filter(|l| size.is_none_or(|z| l.fits(z)));
                (pool[i].clone(), prio, st, paper)
            })
            .collect();
        if routed.len() > 1 || routed[0].0.key != first.0.key {
            let who: Vec<String> = routed.iter().map(|r| format!("{} ×{}", r.0.name, r.2.copies)).collect();
            tracing::info!("smistamento: {} chiesta a «{}» va a {}", resolved.media.as_deref().unwrap_or("stampa"), first.0.name, who.join(", "));
        }
        Some(routed)
    }

    /// Modelli diversi con la stessa carta si dividono le foto?
    pub(super) fn pool_mix(&self, key: &DeviceKey) -> bool {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get(key).is_some_and(|e| e.settings.pool_mix)
    }

    /// Che cosa offre il driver di ogni stampante del gruppo. Le uguali alla
    /// prima hanno le stesse cose: non si chiede.
    async fn pool_caps(self: &Arc<Self>, pool: &[JobDevice], seats: &[crate::pool::Seat]) -> Vec<lanusb_core::autoshare::print::PrintCaps> {
        let ask: Vec<Option<String>> = pool.iter().zip(seats).enumerate().map(|(i, (d, x))| d.printer_queue.clone().filter(|_| i == 0 || !x.twin(&seats[0]))).collect();
        let (s, n) = (self.clone(), ask.len());
        tokio::task::spawn_blocking(move || ask.iter().map(|q| q.as_deref().map(|q| s.caps_of(q)).unwrap_or_default()).collect()).await.unwrap_or_else(|_| vec![Default::default(); n])
    }

    /// Formati e voci di una coda, e se la carta è in rotolo (chiede al driver).
    fn caps_of(&self, queue: &str) -> lanusb_core::autoshare::print::PrintCaps {
        let mut c = self.jobs.print_caps(queue);
        c.roll |= lanusb_core::spooler::windows_queue_state(queue).is_some_and(|q| crate::surelab::is_one(&q.driver));
        c
    }

    /// Smistamento: chi non ha niente da fare prende le stampe che aspettano
    /// dietro a un'altra stampante con la stessa carta, occupata o ferma.
    pub(super) fn spawn_pool_worker(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep((s.cfg.refresh * 2).clamp(Duration::from_millis(200), Duration::from_secs(2))).await;
                let keys: Vec<DeviceKey> = {
                    let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    g.devices.iter().filter(|(_, e)| e.settings.pool && e.kind == DeviceKind::Printer).map(|(k, _)| k.clone()).collect()
                };
                for from in keys.iter().filter(|k| s.jobs.movable(k)) {
                    let pool = s.pool_of(from, None);
                    // Nessuna libera: inutile chiedere come stanno.
                    if !pool.iter().skip(1).any(|d| s.jobs.load(&d.key).0 == 0) {
                        continue;
                    }
                    let seats = s.seats(&pool, POOL_FRESH).await;
                    let me = &seats[0];
                    // Un altro modello solo se può dividere, o se questa è ferma.
                    let any = me.away || me.blocked || s.pool_mix(from);
                    let idle: Vec<usize> = (1..pool.len()).filter(|&i| { let x = &seats[i]; !x.away && !x.blocked && x.load == 0 && x.loaded.is_some() && (any || x.twin(me)) }).collect();
                    if idle.is_empty() {
                        continue;
                    }
                    let caps = s.pool_caps(&pool, &seats).await;
                    for i in idle {
                        let (dev, seat) = (&pool[i], &seats[i]);
                        let Some(have) = &seat.loaded else { continue };
                        let refit = |st: &lanusb_core::autoshare::print::PrintSettings| if seat.twin(me) { Some(st.clone()) } else { crate::pool::refit(st, &caps[0], &caps[i], Some(have)) };
                        if let Some(id) = s.jobs.take_over(dev, have, from, me.away, &refit) {
                            tracing::info!("smistamento: il lavoro {} passa da «{}» a «{}», che è libera", id.0, pool[0].name, dev.name);
                        }
                    }
                }
            }
        })
    }

    pub fn job(&self, id: &str) -> Option<JobView> {
        self.jobs.get(lanusb_core::autoshare::jobs::JobId(uuid::Uuid::parse_str(id).ok()?))
    }

    pub fn post(&self) -> &Arc<crate::post::PostOffice> {
        &self.post
    }

    /// Scatto in studio visto da un telefono o tablet ammesso alla fotocamera:
    /// (chiave, nome della fotocamera).
    pub fn portal_studio(&self, client: &str) -> Option<(String, String)> {
        let key = self.tether.open_key()?;
        self.camera_target(&key, Some(client)).ok()?;
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.clone()))?;
        Some((key, e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone())))
    }

    pub fn tether(&self) -> &crate::tether::Tether {
        &self.tether
    }

    pub fn clip(&self) -> &Arc<crate::clip::hub::Hub> {
        &self.clip
    }

    pub fn desk(&self) -> &Arc<crate::desk::hub::Hub> {
        &self.desk
    }

    /// PC a cui un telefono può mandare qualcosa (e se sono accesi).
    pub fn post_people(&self) -> Vec<(String, bool)> {
        let here = crate::client::default_client_name();
        let mut names: Vec<String> = self.clients().into_iter().filter(|c| c.status == lanusb_core::identity::ClientStatus::Approved).map(|c| c.name).collect();
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&here)) {
            names.insert(0, here);
        }
        names.into_iter().map(|n| (n.clone(), self.post.is_online(&n))).collect()
    }

    /// Avvenimento per un lavoro finito o che aspetta l'originale.
    fn job_event(&self, id: lanusb_core::autoshare::jobs::JobId) {
        use crate::events::EventKind;
        use lanusb_core::autoshare::jobs::JobState;
        let Some(j) = self.jobs.get(id) else { return };
        let job = id.0.to_string();
        let kind = match &j.state {
            JobState::Done => EventKind::JobDone { client: j.client.clone(), job, title: j.title.clone(), scan: j.kind == crate::jobs::JobKind::Scan },
            JobState::Failed { error } => EventKind::JobFailed { client: j.client.clone(), job, title: j.title.clone(), error: error.clone() },
            JobState::WaitingConfirm => EventKind::JobWaitingConfirm { client: j.client.clone(), job, title: j.title.clone() },
            _ => return,
        };
        // Un lavoro non riuscito è un errore del dispositivo: vale la sua scelta.
        let to = if matches!(kind, EventKind::JobFailed { .. }) { self.alerts_to(&j.device) } else { Default::default() };
        self.events.push_to(&j.device, &j.device_name, kind, to);
    }

    /// Chi riceve gli avvisi del dispositivo.
    fn alerts_to(&self, key: &str) -> lanusb_core::settings::AlertsTo {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices.get(&DeviceKey(key.to_string())).map(|e| e.settings.alerts).unwrap_or_default()
    }

    /// Scansioni che arrivano in cima alla coda e aspettano "originale
    /// posizionato": avvenimento (e notifica) una volta per lavoro.
    pub(super) fn spawn_job_watcher(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            let mut told: std::collections::HashSet<lanusb_core::autoshare::jobs::JobId> = Default::default();
            loop {
                let changed = s.jobs.changed.notified();
                let waiting: Vec<_> = s
                    .job_devices()
                    .iter()
                    .flat_map(|d| s.jobs.list(&d.key))
                    .filter(|j| j.state == lanusb_core::autoshare::jobs::JobState::WaitingConfirm)
                    .map(|j| j.id)
                    .collect();
                for id in &waiting {
                    if told.insert(*id) {
                        s.job_event(*id);
                    }
                }
                told.retain(|id| waiting.contains(id));
                tokio::select! {
                    _ = changed => {}
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        })
    }

    /// Nessuno ai PC e nessun lavoro in corso.
    fn quiet(&self) -> bool {
        self.presence.nobody() && !self.jobs.busy()
    }

    /// Stato di una coda, letto adesso o al massimo `age` fa.
    async fn printer_state(&self, queue: &str, age: Duration) -> Option<crate::supplies::PrinterStatus> {
        let states = || self.printer_states.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, st)) = states().get(queue).filter(|(t, _)| t.elapsed() < age) {
            return st.clone();
        }
        let st = crate::supplies::printer_status(queue).await;
        states().insert(queue.to_string(), (std::time::Instant::now(), st.clone()));
        st
    }

    /// Stampanti AutoShare: ogni minuto lo stato della coda (ogni 5 senza
    /// nessuno ai PC, se non stampa niente); un avviso nuovo
    /// (carta finita, inceppamento, consumabile) diventa un avvenimento,
    /// notificato a chi ha stampato per ultimo con LanUSB.
    pub(super) fn spawn_printer_watch(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            let mut seen: HashMap<DeviceKey, std::collections::BTreeMap<String, String>> = HashMap::new();
            // Consumabili già segnalati: un livello che balla sul 10% o un
            // giro senza risposta non li ripete.
            let mut told: HashMap<(DeviceKey, String), std::time::Instant> = HashMap::new();
            loop {
                let queues: Vec<(DeviceKey, String, String)> = {
                    let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    g.devices
                        .iter()
                        // In prestito in USB fisico la coda del server risulta spenta: niente avvisi.
                        .filter(|(_, e)| e.online && e.settings.mode == Mode::AutoShare && e.kind == DeviceKind::Printer && e.arbiter.holder_client().is_none())
                        .filter_map(|(k, e)| {
                            let name = e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
                            e.settings.printer_queue.clone().map(|q| (k.clone(), q, name))
                        })
                        .collect()
                };
                seen.retain(|k, _| queues.iter().any(|q| &q.0 == k));
                let mut printing = false;
                for (key, queue, name) in queues {
                    let Some(st) = s.printer_state(&queue, Duration::ZERO).await else { continue };
                    printing |= st.state.as_deref() == Some("processing");
                    let now = crate::supplies::alerts(&st);
                    let before = seen.insert(key.clone(), now.clone());
                    // Alla prima lettura niente avvisi per lo stato che c'era già.
                    let Some(before) = before else { continue };
                    for (reason, text) in now.iter().filter(|(r, _)| !before.contains_key(*r)) {
                        if crate::supplies::is_supply(reason) {
                            told.retain(|_, at| at.elapsed() < Duration::from_secs(6 * 3600));
                            if told.insert((key.clone(), reason.clone()), std::time::Instant::now()).is_some() {
                                continue;
                            }
                        }
                        // Chi stampa adesso, o chi ha stampato per ultimo.
                        let client = s.jobs.list(&key).into_iter().find(|j| j.kind == crate::jobs::JobKind::Print).map(|j| j.client).unwrap_or_default();
                        tracing::warn!("stampante {name}: {text}");
                        // «marker-supply-low:Magenta» → «marker-supply-low».
                        let reason = reason.split(':').next().unwrap_or(reason).to_string();
                        s.events.push_to(&key.0, &name, crate::events::EventKind::PrinterAlert { client, reason, text: text.clone() }, s.alerts_to(&key.0));
                    }
                }
                // Ogni minuto (nelle prove, con l'aggiornamento rapido, prima).
                let pace = (s.cfg.refresh * 30).min(crate::presence::PACE);
                tokio::time::sleep(pace).await;
                // Nessuno: si aspetta ancora, finché qualcuno torna o parte un lavoro.
                let since = std::time::Instant::now();
                while !printing && s.quiet() && since.elapsed() + pace < crate::presence::SLOW {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        })
    }

    /// Coda di stampa del dispositivo: (coda, nome, in prestito USB fisico).
    fn print_queue_target(&self, key: &str) -> Result<(String, String, bool), ApiErr> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let fail = |c: StatusCode, m: &str| (c, Json(ApiError { error: m.to_string() }));
        let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        let q = e
            .settings
            .printer_queue
            .clone()
            .ok_or_else(|| fail(StatusCode::CONFLICT, lanusb_core::tr!("nessuna coda di stampa impostata per il dispositivo", "no print queue set for the device")))?;
        let name = e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
        Ok((q, name, e.arbiter.holder_client().is_some()))
    }

    /// La coda del sistema è in pausa?
    async fn queue_paused(&self, queue: &str) -> bool {
        if !self.cfg.gather_facts {
            return false;
        }
        if cfg!(windows) {
            let q = queue.to_string();
            return tokio::task::spawn_blocking(move || lanusb_core::spooler::windows_queue_state(&q)).await.ok().flatten().is_some_and(|st| st.reasons.iter().any(|r| r == "paused"));
        }
        crate::supplies::printer_status(queue).await.is_some_and(|st| st.reasons.iter().any(|r| r == "paused"))
    }

    async fn print_queue_view(&self, key: &str, by: Option<&str>) -> Result<crate::printq::QueueView, ApiErr> {
        let (queue, name, loaned) = self.print_queue_target(key)?;
        let (sp, q2) = (self.cfg.spooler.clone(), queue.clone());
        let jobs = tokio::task::spawn_blocking(move || sp.jobs(&q2))
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() })))?
            .map_err(|e| (StatusCode::BAD_GATEWAY, Json(ApiError { error: lanusb_core::tr!(format!("coda di stampa non letta: {e}"), format!("print queue not read: {e}")) })))?;
        let queue_paused = self.queue_paused(&queue).await;
        let autoshare = self.jobs.print_refs();
        let mut w = self.print_watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut v = crate::printq::view(&mut w, crate::printq::ViewInput { queue: &queue, device_name: &name, jobs, now: unix_now(), by, autoshare: &autoshare, loaned, queue_paused });
        // Le stampe di LanUSB: qui si sa anche perché sono ferme.
        v.explain(|id| self.jobs.note(id));
        Ok(v)
    }

    /// Controllo delle code di stampa del sistema: i lavori rimasti in errore
    /// (stampante spenta o scollegata, porta USB sparita durante un prestito)
    /// ripartono da soli quando la stampante è di nuovo collegata.
    pub(super) fn spawn_print_queue_watch(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            // Code che non si leggono (es. CUPS assente): si riprova più tardi.
            let mut skip: HashMap<String, std::time::Instant> = HashMap::new();
            loop {
                let targets: Vec<(String, String, bool)> = {
                    let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let mut v: Vec<(String, String, bool)> = Vec::new();
                    for e in g.devices.values().filter(|e| e.kind == DeviceKind::Printer) {
                        let Some(q) = e.settings.printer_queue.clone() else { continue };
                        if v.iter().any(|(x, _, _)| *x == q) {
                            continue;
                        }
                        let name = e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
                        v.push((q, name, e.online && e.arbiter.holder_client().is_none()));
                    }
                    v
                };
                skip.retain(|_, t| t.elapsed() < Duration::from_secs(300));
                for (queue, name, ready) in targets {
                    if skip.contains_key(&queue) {
                        continue;
                    }
                    let (sp, q2) = (s.cfg.spooler.clone(), queue.clone());
                    let jobs = match tokio::task::spawn_blocking(move || sp.jobs(&q2)).await {
                        Ok(Ok(j)) => j,
                        _ => {
                            skip.insert(queue, std::time::Instant::now());
                            continue;
                        }
                    };
                    let restart = {
                        let mut w = s.print_watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        crate::printq::auto_restarts(&mut w, &queue, &jobs, unix_now(), ready)
                    };
                    for id in restart {
                        let doc = jobs.iter().find(|j| j.id == id).map(|j| j.document.clone()).unwrap_or_default();
                        let (sp, q2) = (s.cfg.spooler.clone(), queue.clone());
                        match tokio::task::spawn_blocking(move || sp.control(&q2, id, lanusb_core::spooler::JobAction::Restart)).await {
                            Ok(Ok(())) => tracing::warn!("stampante {name}: «{doc}» era fermo in errore nella coda «{queue}», rimandato in stampa"),
                            Ok(Err(e)) => tracing::warn!("stampante {name}: «{doc}» fermo in errore, non rimandato: {e}"),
                            Err(_) => {}
                        }
                    }
                }
                tokio::time::sleep((s.cfg.refresh * 10).clamp(Duration::from_millis(500), Duration::from_secs(15))).await;
            }
        })
    }

    /// Lavoratore: avvia i lavori pronti e li esegue in parallelo tra
    /// dispositivi diversi (uno alla volta per dispositivo).
    pub(super) fn spawn_job_worker(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            loop {
                let ready = s.jobs.start_ready(&s.job_devices(), s.now());
                for (dev, id, spec) in ready {
                    let s2 = s.clone();
                    tokio::spawn(async move {
                        tracing::info!("AutoShare: avvio lavoro {} su {}", id.0, dev.name);
                        let s3 = s2.clone();
                        let d2 = dev.clone();
                        let r = tokio::task::spawn_blocking(move || s3.jobs.execute(&d2, id, &spec)).await.unwrap_or_else(|e| Err(e.to_string()));
                        s2.jobs.finish(&dev.key, id, r, s2.now());
                        s2.job_event(id);
                    });
                }
                let changed = s.jobs.changed.notified();
                tokio::select! {
                    _ = changed => {}
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
            }
        })
    }
}

#[derive(serde::Deserialize)]
pub(super) struct EventsQuery {
    #[serde(default)]
    since: u64,
    /// Secondi di attesa se non c'è niente di nuovo (massimo 30).
    #[serde(default)]
    wait: u64,
    client: Option<String>,
    /// Livello degli avvenimenti che la postazione conosce: 0 fino alla
    /// 0.3.8 (non sa scartare quelli nuovi), 1 dalla 0.3.9 (avvisi delle
    /// stampanti e tipi futuri ignorati), 2 dalla 0.4.3 (l'agente risponde
    /// alla raccolta dei log), 3 dalla 0.4.25 (prova della rete chiesta dal
    /// server).
    #[serde(default)]
    ext: u32,
}

pub(super) async fn list_events(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<EventsQuery>) -> Json<crate::events::EventPage> {
    let me = requester(&who, q.client.as_deref());
    if let Some(c) = me.as_deref().filter(|_| q.ext >= 2) {
        s.logs.listening(c);
        if q.ext >= 3 && !s.at_server(&addr, &who) {
            s.nettests.listening(c);
        }
        // Solo l'agente aspetta a lungo: la finestra chiede e basta.
        if q.wait > 0 {
            s.presence.heard(c);
        }
    }
    let mut page = tokio::select! {
        p = s.events.since(q.since, Duration::from_secs(q.wait.min(60)), me.as_deref()) => p,
        _ = s.leaving() => s.events.since(q.since, Duration::ZERO, me.as_deref()).await,
    };
    if q.ext < 1 {
        use crate::events::EventKind as K;
        page.events.retain(|e| !matches!(e.kind, K::JobReceived { .. } | K::Security { .. } | K::PrinterAlert { .. } | K::Plugged | K::Unplugged | K::Motion { .. } | K::Guest { .. }));
    }
    // Dei dispositivi bloccati i client non sanno niente.
    if !s.at_server(&addr, &who) {
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        page.events.retain(|e| g.devices.get(&DeviceKey(e.device.clone())).is_none_or(|d| d.settings.mode != Mode::Disabled));
    }
    if q.ext < 4 {
        page.events.retain(|e| !matches!(e.kind, crate::events::EventKind::AppsChanged));
    }
    if q.ext < 3 {
        page.events.retain(|e| !matches!(e.kind, crate::events::EventKind::NetTest { .. }));
    }
    if q.ext < 2 {
        page.events.retain(|e| !matches!(e.kind, crate::events::EventKind::LogRequest { .. }));
    }
    Json(page)
}

/// Chi fa la richiesta: la postazione riconosciuta, oppure (dallo stesso
/// PC) il nome indicato; `None` come "operatore" se non lo indica.
/// Secondi Unix adesso.
pub(super) fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub(super) fn requester(who: &Option<axum::Extension<AuthClient>>, declared: Option<&str>) -> Option<String> {
    match who {
        Some(w) => Some(w.0.name.clone()),
        None => declared.map(str::to_string).filter(|c| !c.is_empty()),
    }
}

fn jobs_err<T>(e: crate::jobs::JobsError) -> ApiResult<T> {
    use crate::jobs::JobsError as E;
    use lanusb_core::autoshare::jobs::JobError as J;
    let code = match &e {
        E::Invalid(_) => StatusCode::BAD_REQUEST,
        E::Unknown | E::Job(J::Unknown) => StatusCode::NOT_FOUND,
        E::Job(J::NotOwner) => StatusCode::FORBIDDEN,
        E::Job(_) => StatusCode::CONFLICT,
        E::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    err(code, e.to_string())
}

pub(super) async fn submit_scan(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Json(r): Json<ScanRequest>) -> ApiResult<JobView> {
    let client = requester(&who, Some(&r.client)).unwrap_or_default();
    let (dev, prio) = s.job_target(&key, &client, JobKind::Scan)?;
    match s.jobs.scan(&dev, &client, prio, r.settings, s.now()) {
        Ok(v) => {
            tracing::info!("AutoShare: {client} chiede {} su {}", v.title, dev.name);
            Ok(Json(v))
        }
        Err(e) => jobs_err(e),
    }
}

#[derive(serde::Deserialize, serde::Serialize, Default)]
pub struct PrintQuery {
    #[serde(default)]
    pub client: String,
    pub name: String,
    /// Impostazioni di stampa in JSON.
    #[serde(default)]
    pub settings: Option<String>,
    /// Proprio su questa stampante, anche con lo smistamento della coda.
    #[serde(default)]
    pub stay: Option<u8>,
    /// Numero della stampa, scelto da chi la manda (dalla 0.4.30).
    #[serde(default)]
    pub once: Option<String>,
}

pub(super) async fn submit_print(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path(key): Path<String>,
    Query(q): Query<PrintQuery>,
    body: axum::body::Bytes,
) -> ApiResult<JobView> {
    let client = requester(&who, Some(&q.client)).unwrap_or_default();
    let settings: lanusb_core::autoshare::print::PrintSettings = match q.settings.as_deref().map(serde_json::from_str).transpose() {
        Ok(x) => x.unwrap_or_default(),
        Err(e) => return err(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("impostazioni di stampa non valide: {e}"), format!("invalid print settings: {e}"))),
    };
    s.print_once(key, client, Order { name: q.name, settings, stay: q.stay == Some(1), once: q.once }, body).await.map(Json)
}

/// Le ultime stampe (dalla 0.4.4): le proprie, o di tutti se scelto.
pub(super) async fn prints_list(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Json<serde_json::Value> {
    let r = &s.jobs.reprints;
    Json(serde_json::json!({ "conf": r.conf(), "can_change": may_manage(&s, &addr, &who).is_ok(), "prints": r.list(who.as_ref().map(|w| w.0.name.as_str())) }))
}

pub(super) async fn prints_conf(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(c): Json<crate::reprint::Conf>) -> ApiResult<crate::reprint::Conf> {
    let by = may_manage(&s, &addr, &who)?;
    s.jobs.reprints.set_conf(c);
    let c = s.jobs.reprints.conf();
    tracing::info!("ristampa: {} giorni, {} (da {})", c.days, if c.everyone { "di tutti" } else { "ognuno le sue" }, by.as_deref().unwrap_or("server"));
    Ok(Json(c))
}

#[derive(serde::Deserialize)]
pub(super) struct PrintAgain {
    #[serde(default)]
    client: String,
    copies: Option<u32>,
}

fn print_kept(s: &Server, id: uuid::Uuid, who: &Option<axum::Extension<AuthClient>>) -> Result<(crate::reprint::Print, PathBuf), ApiErr> {
    s.jobs.reprints.get(id, who.as_ref().map(|w| w.0.name.as_str())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("questa stampa non c'è più", "this print is no longer there")))
}

/// Ristampa: stessa stampante e stesse impostazioni, con le copie chieste.
pub(super) async fn prints_again(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>, Json(r): Json<PrintAgain>) -> ApiResult<JobView> {
    let (p, path) = print_kept(&s, id, &who)?;
    let client = requester(&who, Some(&r.client)).unwrap_or_default();
    let settings = lanusb_core::autoshare::print::PrintSettings { copies: r.copies.unwrap_or(p.settings.copies), ..p.settings };
    let data = tokio::fs::read(path).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    s.print_on(&p.device, &client, Order { name: p.name, settings, stay: false, once: None }, data.into()).await.map(Json)
}

pub(super) async fn prints_remove(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>) -> ApiResult<bool> {
    print_kept(&s, id, &who)?;
    Ok(Json(s.jobs.reprints.remove(id, who.as_ref().map(|w| w.0.name.as_str()))))
}

pub(super) async fn prints_file(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiErr> {
    let (p, path) = print_kept(&s, id, &who)?;
    Ok(crate::transfer::serve_file(&path, &p.name, None, &headers, true).await)
}

pub(super) async fn prints_thumb(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>) -> Result<axum::response::Response, ApiErr> {
    let (_, path) = print_kept(&s, id, &who)?;
    Ok(crate::thumb::serve(path, 1).await)
}

pub(super) async fn list_jobs(State(s): State<Arc<Server>>, Path(key): Path<String>) -> Json<Vec<JobView>> {
    Json(s.jobs.list(&DeviceKey(key)))
}

/// Un PC dice se è fermo ([`crate::presence`]).
pub(super) async fn presence_put(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<JobClientQuery>, Json(v): Json<serde_json::Value>) -> StatusCode {
    match (requester(&who, q.client.as_deref()), v["away"].as_bool()) {
        (Some(name), Some(away)) => {
            s.presence.tell(&name, away);
            StatusCode::NO_CONTENT
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

pub(super) async fn presence_get(State(s): State<Arc<Server>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "nobody": s.quiet() }))
}

/// Stato della stampante e livelli dei consumabili (inchiostro, nastro), letti
/// dalla coda di stampa del sistema. Vuoto se la coda non li riporta.
pub(super) async fn printer_supplies(State(s): State<Arc<Server>>, Path(key): Path<String>) -> ApiResult<serde_json::Value> {
    // Sempre un oggetto intero: i client più vecchi si aspettano gli elenchi.
    let empty = || serde_json::to_value(crate::supplies::PrinterStatus::default()).unwrap_or_default();
    let key = DeviceKey(key);
    let (queue, lent) = {
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match g.devices.get(&key) {
            Some(e) => (e.settings.printer_queue.clone(), e.arbiter.holder_client().is_some()),
            None => return err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")),
        }
    };
    if lent {
        // La stampante è attaccata a un altro PC: vale quello che dice lui.
        let g = s.lent_supplies.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        return Ok(Json(g.get(&key).filter(|(at, _)| at.elapsed() < LENT_SUPPLIES).map(|(_, v)| v.clone()).unwrap_or_else(empty)));
    }
    let Some(queue) = queue else { return Ok(Json(empty())) };
    let age = if s.quiet() { crate::presence::SLOW } else { (s.cfg.refresh * 15).min(crate::presence::PACE / 2) };
    Ok(Json(s.printer_state(&queue, age).await.and_then(|v| serde_json::to_value(v).ok()).unwrap_or_else(empty)))
}

/// Campioni e correzioni dei colori ([`crate::color_fix`]).
pub(super) async fn colors_get(State(s): State<Arc<Server>>) -> Json<crate::color_fix::Colors> {
    Json(tokio::task::spawn_blocking(move || crate::color_fix::read(&s.cfg.data_dir)).await.unwrap_or_default())
}

#[derive(serde::Deserialize)]
pub(super) struct ColorsQuery {
    paper: String,
}

pub(super) async fn colors_put(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<ColorsQuery>, Json(v): Json<serde_json::Value>) -> ApiResult<()> {
    let by = may_manage(&s, &addr, &who)?;
    let known = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.contains_key(&DeviceKey(key.clone()));
    // La correzione e quella in prova: tabelle 17×17×17 in base64.
    let lut = |c: Option<&serde_json::Value>| c.is_none_or(|c| c.is_null() || c.as_str().is_some_and(|c| crate::color_fix::Lut::parse(c).is_some()));
    let good = known && ["any", "gloss", "satin", "matte"].contains(&q.paper.as_str()) && v.is_object() && v.to_string().len() <= 64 << 10 && lut(v.get("lut")) && lut(v.get("trial").and_then(|t| t.get("lut")));
    if !good {
        return err(StatusCode::BAD_REQUEST, lanusb_core::tr!("dati dei colori non validi", "invalid colour data"));
    }
    static ONE: Mutex<()> = Mutex::new(());
    let done = tokio::task::spawn_blocking(move || {
        let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut all = crate::color_fix::read(&s.cfg.data_dir);
        all.entry(key.clone()).or_default().insert(q.paper.clone(), v);
        let path = s.cfg.data_dir.join("colori.json");
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(&all).unwrap_or_default()).and_then(|()| std::fs::rename(&tmp, &path)).map(|()| tracing::info!("colori di {key} ({}) aggiornati da {}", q.paper, by.as_deref().unwrap_or("server")))
    });
    match done.await {
        Ok(Ok(())) => Ok(Json(())),
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Dopo tanto senza notizie dal PC che ha la stampante non si mostra più niente.
/// (senza nessuno ai PC li manda ogni 5 minuti).
const LENT_SUPPLIES: Duration = Duration::from_secs(12 * 60);

/// Consumabili letti dal PC che ha la stampante in USB fisico.
pub(super) async fn lent_supplies(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<JobClientQuery>, Json(v): Json<serde_json::Value>) -> ApiResult<()> {
    let key = DeviceKey(key);
    let by = requester(&who, q.client.as_deref());
    {
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(e) = g.devices.get(&key) else { return err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")) };
        if by.is_none() || e.arbiter.holder_client() != by.as_deref() {
            return err(StatusCode::FORBIDDEN, lanusb_core::tr!("la stampante è di un altro PC", "the printer is with another PC"));
        }
    }
    let good = v.is_object() && v.get("supplies").is_some_and(serde_json::Value::is_array) && v.get("reasons").is_some_and(serde_json::Value::is_array) && v.to_string().len() <= 16 << 10;
    if !good {
        return err(StatusCode::BAD_REQUEST, lanusb_core::tr!("dati della stampante non validi", "invalid printer data"));
    }
    s.lent_supplies.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key, (std::time::Instant::now(), v));
    Ok(Json(()))
}

#[derive(serde::Serialize, Default)]
pub(super) struct PrintPaper {
    #[serde(flatten)]
    paper: crate::icc::Paper,
    /// C'è una correzione dei colori per questa carta, e si applica da sola.
    fix: bool,
    auto_fix: bool,
    /// Misure lette dallo scanner per formato: quanto ingrandisce la stampante.
    sizes: serde_json::Value,
}

/// Che carta c'è sotto e se ha una correzione dei colori.
pub(super) async fn print_paper(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<PaperQuery>) -> ApiResult<PrintPaper> {
    let client = requester(&who, q.client.as_deref()).unwrap_or_default();
    let (dev, _) = s.job_target(&key, &client, JobKind::Print)?;
    let Some(queue) = dev.printer_queue else { return Ok(Json(PrintPaper::default())) };
    let done = tokio::task::spawn_blocking(move || {
        let paper = crate::icc::paper_for(&queue, q.finish.as_deref());
        let all = crate::color_fix::read(&s.cfg.data_dir);
        let fix = crate::color_fix::Lut::of(&all, &key, paper.finish).is_some();
        let sizes = all.get(&key).and_then(|m| m.get(paper.finish.unwrap_or("any"))).and_then(|e| e.get("sizes")).cloned().unwrap_or_default();
        PrintPaper { paper, fix, auto_fix: dev.color_fix, sizes }
    });
    Ok(Json(done.await.unwrap_or_default()))
}

/// Coda di stampa del sistema del dispositivo (vedi [`crate::printq`]).
pub(super) async fn print_queue(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<JobClientQuery>) -> ApiResult<crate::printq::QueueView> {
    let by = requester(&who, q.client.as_deref());
    s.print_queue_view(&key, by.as_deref()).await.map(Json)
}

/// Elimina un lavoro dalla coda del sistema: il proprietario, l'operatore del
/// server o, se il lavoro è bloccato, qualsiasi postazione.
pub(super) async fn print_queue_delete(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path((key, id)): Path<(String, u32)>,
    Query(q): Query<JobClientQuery>,
) -> ApiResult<crate::printq::QueueView> {
    use lanusb_core::spooler::{JobAction, JobProblem};
    let by = requester(&who, q.client.as_deref());
    let v = s.print_queue_view(&key, by.as_deref()).await?;
    let Some(j) = v.jobs.iter().find(|j| j.id == id).cloned() else {
        return err(StatusCode::NOT_FOUND, lanusb_core::tr!("il lavoro non è più in coda", "the job is no longer in the queue"));
    };
    if !j.can_delete {
        return err(
            StatusCode::FORBIDDEN,
            lanusb_core::tr!(
                "il lavoro è di un'altra postazione: si può eliminare solo quando è bloccato",
                "the job belongs to another workstation: it can only be deleted when it is stuck"
            ),
        );
    }
    // Stampa AutoShare: si annulla (chi la segue la toglie anche dalla coda
    // del sistema, e la coda AutoShare va avanti).
    if let Some(jid) = j.lanusb_job {
        let _ = s.jobs.cancel(jid, None, s.now());
    }
    let (sp, queue) = (s.cfg.spooler.clone(), v.queue.clone());
    let r = tokio::task::spawn_blocking(move || sp.control(&queue, id, JobAction::Delete)).await.unwrap_or_else(|e| Err(lanusb_core::backend::BackendError::Unavailable(e.to_string())));
    let who_did = by.clone().unwrap_or_else(|| lanusb_core::tr!("operatore del server", "server operator").into());
    match r {
        Ok(()) => tracing::info!("coda «{}»: lavoro {id} «{}» eliminato da {who_did}", v.queue, j.document),
        Err(e) => {
            // Sparito nel frattempo (stampato o tolto): va bene così.
            let still = s.print_queue_view(&key, by.as_deref()).await.map(|v| v.jobs.iter().any(|x| x.id == id)).unwrap_or(true);
            if still && j.lanusb_job.is_none() {
                tracing::warn!("coda «{}»: lavoro {id} non eliminato: {e}", v.queue);
                return err(StatusCode::BAD_GATEWAY, lanusb_core::tr!(format!("il sistema non ha eliminato il lavoro: {e}"), format!("the system did not delete the job: {e}")));
            }
        }
    }
    // Windows ci mette un attimo: si aspetta che sparisca o resti «in eliminazione».
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        match s.print_queue_view(&key, by.as_deref()).await {
            Ok(v) if v.jobs.iter().all(|x| x.id != id || x.problem == Some(JobProblem::Deleting)) => return Ok(Json(v)),
            Ok(_) => {}
            Err(e) => return Err(e),
        }
    }
    s.print_queue_view(&key, by.as_deref()).await.map(Json)
}

#[derive(serde::Serialize)]
pub(super) struct UnblockResult {
    /// Cosa è stato fatto, per la postazione.
    done: Vec<String>,
    queue: crate::printq::QueueView,
}

/// «Sblocca»: coda in pausa ripresa, lavori fermi per un errore passato
/// rimandati, lavori rimasti «in eliminazione» tolti a forza.
pub(super) async fn print_queue_unblock(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<JobClientQuery>) -> ApiResult<UnblockResult> {
    use lanusb_core::spooler::{JobAction, JobProblem};
    let by = requester(&who, q.client.as_deref());
    let v = s.print_queue_view(&key, by.as_deref()).await?;
    if v.loaned {
        return err(
            StatusCode::CONFLICT,
            lanusb_core::tr!("la stampante è in prestito in USB fisico: la coda riparte quando torna al server", "the printer is lent in physical USB: the queue restarts when it comes back to the server"),
        );
    }
    if by.is_some() && !v.can_unblock {
        return err(StatusCode::CONFLICT, lanusb_core::tr!("la coda non è bloccata", "the queue is not stuck"));
    }
    let who_did = by.clone().unwrap_or_else(|| lanusb_core::tr!("operatore del server", "server operator").into());
    let sp = s.cfg.spooler.clone();
    let queue = v.queue.clone();
    let jobs = v.jobs.clone();
    let paused = v.paused;
    let done = tokio::task::spawn_blocking(move || {
        let mut done = Vec::new();
        if paused {
            match sp.resume(&queue) {
                Ok(()) => done.push(lanusb_core::tr!("coda ripresa", "queue resumed").to_string()),
                Err(e) => done.push(lanusb_core::tr!(format!("coda non ripresa: {e}"), format!("queue not resumed: {e}"))),
            }
        }
        // Rimasti «in eliminazione»: solo fermando lo spooler.
        let deleting: Vec<u32> = jobs.iter().filter(|j| j.problem == Some(JobProblem::Deleting)).map(|j| j.id).collect();
        if !deleting.is_empty() {
            match sp.purge_stuck(&queue, &deleting) {
                Ok(()) => done.push(match deleting.len() {
                    1 => lanusb_core::tr!("tolto il documento rimasto «in eliminazione» (servizio di stampa riavviato)", "removed the document stuck “deleting” (print service restarted)").to_string(),
                    n => lanusb_core::tr!(format!("tolti {n} documenti rimasti «in eliminazione» (servizio di stampa riavviato)"), format!("removed {n} documents stuck “deleting” (print service restarted)")),
                }),
                Err(e) => done.push(lanusb_core::tr!(format!("lavori «in eliminazione» non tolti: {e}"), format!("jobs “deleting” not removed: {e}"))),
            }
        }
        for j in &jobs {
            let Some(p) = j.problem else { continue };
            let action = match p {
                JobProblem::Paused => Some(JobAction::Resume),
                // Ristampa dall'inizio solo se non ha stampato nulla (niente doppioni).
                p if (p.restartable() || p == JobProblem::NoProgress) && j.pages_printed == 0 => Some(JobAction::Restart),
                _ => None,
            };
            match action {
                Some(a) => match sp.control(&queue, j.id, a) {
                    Ok(()) => done.push(lanusb_core::tr!(format!("«{}» rimandato in stampa", j.document), format!("“{}” sent to print again", j.document))),
                    Err(e) => done.push(lanusb_core::tr!(format!("«{}» non rimandato: {e}", j.document), format!("“{}” not sent again: {e}", j.document))),
                },
                None if p != JobProblem::Deleting => done.push(format!(
                    "«{}»: {} — {}",
                    j.document,
                    j.problem_text.clone().unwrap_or_default(),
                    lanusb_core::tr!("serve un intervento sulla stampante, oppure eliminalo", "the printer needs attention, or delete it")
                )),
                None => {}
            }
        }
        done
    })
    .await
    .unwrap_or_default();
    tracing::info!("coda «{}» sbloccata da {who_did}: {}", v.queue, if done.is_empty() { "niente da fare".to_string() } else { done.join(" · ") });
    let queue = s.print_queue_view(&key, by.as_deref()).await?;
    Ok(Json(UnblockResult { done, queue }))
}

pub(super) async fn get_job(State(s): State<Arc<Server>>, Path(id): Path<uuid::Uuid>) -> ApiResult<JobView> {
    match s.jobs.get(JobId(id)) {
        Some(v) => Ok(Json(v)),
        None => err(StatusCode::NOT_FOUND, lanusb_core::tr!("lavoro sconosciuto", "unknown job")),
    }
}

#[derive(serde::Deserialize, Default)]
pub(super) struct PaperQuery {
    #[serde(default)]
    client: Option<String>,
    /// La superficie scelta, se non è quella montata.
    #[serde(default)]
    finish: Option<String>,
}

#[derive(serde::Deserialize, Default)]
pub(super) struct JobClientQuery {
    #[serde(default)]
    client: Option<String>,
}

pub(super) async fn confirm_job(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>, Query(q): Query<JobClientQuery>) -> ApiResult<JobView> {
    let by = requester(&who, q.client.as_deref());
    if let Err(e) = s.jobs.confirm(JobId(id), by.as_deref()) {
        return jobs_err(e);
    }
    get_job(State(s), Path(id)).await
}

pub(super) async fn cancel_job(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>, Query(q): Query<JobClientQuery>) -> ApiResult<JobView> {
    let by = requester(&who, q.client.as_deref());
    if let Err(e) = s.jobs.cancel(JobId(id), by.as_deref(), s.now()) {
        return jobs_err(e);
    }
    get_job(State(s), Path(id)).await
}

pub(super) async fn job_result(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<uuid::Uuid>, Query(q): Query<JobClientQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let by = requester(&who, q.client.as_deref());
    let files = match s.jobs.results(JobId(id), by.as_deref()) {
        Ok(x) => x,
        Err(e) => return jobs_err::<()>(e).unwrap_err().into_response(),
    };
    // Più foto: tutte insieme in uno ZIP (anche per i client più vecchi).
    if files.len() > 1 {
        let entries = files.into_iter().filter_map(|(path, _)| Some(crate::transfer::ZipEntry { name: path.file_name()?.to_string_lossy().into_owned(), path })).collect();
        return crate::transfer::zip_response(entries, &crate::jobs::zip_name(JobId(id)));
    }
    send_result(files.into_iter().next(), &headers).await
}

/// Una sola delle foto separate (la prima è la 1).
pub(super) async fn job_result_one(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((id, n)): Path<(uuid::Uuid, usize)>, Query(q): Query<JobClientQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let by = requester(&who, q.client.as_deref());
    match s.jobs.results(JobId(id), by.as_deref()) {
        Ok(f) => send_result(n.checked_sub(1).and_then(|n| f.into_iter().nth(n)), &headers).await,
        Err(e) => jobs_err::<()>(e).unwrap_err().into_response(),
    }
}

/// Formati di carta della stampante (dalla 0.4.4), per impaginare le foto.
pub(super) async fn print_caps(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<JobClientQuery>) -> ApiResult<lanusb_core::autoshare::print::PrintCaps> {
    let client = requester(&who, q.client.as_deref()).unwrap_or_default();
    let (dev, _) = s.job_target(&key, &client, JobKind::Print)?;
    let Some(queue) = dev.printer_queue else { return Ok(Json(Default::default())) };
    let caps = tokio::task::spawn_blocking(move || s.caps_of(&queue));
    Ok(Json(caps.await.unwrap_or_default()))
}

/// Risoluzioni, area e originali dello scanner, come li dichiara il driver.
pub(super) async fn scan_caps(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<JobClientQuery>) -> ApiResult<lanusb_core::autoshare::scan::ScanCaps> {
    let client = requester(&who, q.client.as_deref()).unwrap_or_default();
    let (dev, _) = s.job_target(&key, &client, JobKind::Scan)?;
    Ok(Json(tokio::task::spawn_blocking(move || s.jobs.scan_caps(&dev)).await.unwrap_or_default()))
}

async fn send_result(file: Option<(PathBuf, &'static str)>, headers: &axum::http::HeaderMap) -> axum::response::Response {
    let Some((path, mime)) = file else { return (StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!("file non trovato", "file not found").into() })).into_response() };
    if !path.is_file() {
        return (StatusCode::GONE, Json(ApiError { error: lanusb_core::tr!("file non più disponibile", "file no longer available").into() })).into_response();
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Le scansioni TIFF viaggiano compresse (vedi transfer::Compressible).
    crate::transfer::serve_file(&path, &name, Some(mime), headers, false).await
}
