//! Programmi remoti: quali si offrono, l'apertura nell'agente della sessione
//! utente e la finestra trasmessa dal vivo.

use super::*;

#[derive(serde::Deserialize)]
pub(super) struct ClientQuery {
    client: String,
}

impl Server {
    /// Programmi offerti a una postazione.
    pub fn app_offers(&self, client: &str) -> Vec<RemoteAppOffer> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        shortcuts::offers_for(g.devices.iter().map(|(k, e)| (k.0.as_str(), e.info.description.as_str(), &e.settings)), client)
    }

    /// Configurazione di un programma offerto (qualunque postazione).
    fn app_config(&self, id: &str) -> Option<(String, RemoteAppConfig, DeviceSettings)> {
        if let Some(a) = self.adhoc_apps.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(id) {
            let settings = DeviceSettings { mode: lanusb_core::model::Mode::AutoShare, ..DeviceSettings::default() };
            return Some((String::new(), a.clone(), settings));
        }
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices.iter().find_map(|(k, e)| {
            e.settings.remote_apps.iter().find(|a| shortcuts::offer_id(&k.0, &a.name) == id).map(|a| (k.0.clone(), a.clone(), e.settings.clone()))
        })
    }

    /// Icona del programma in PNG, letta una volta e conservata.
    fn app_icon_png(&self, id: &str) -> Option<Vec<u8>> {
        let (_, app, _) = self.app_config(id)?;
        let tag = shortcuts::app_tag(&app);
        let cache = self.cfg.data_dir.join("icons").join(format!("{id}-{tag}.png"));
        if let Ok(b) = std::fs::read(&cache) {
            return Some(b);
        }
        if !self.cfg.gather_facts {
            return None;
        }
        let missing = || self.no_icon.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if missing().get(&app.exe).is_some_and(|t| t.elapsed() < Duration::from_secs(6 * 3600)) {
            return None;
        }
        let Some(png) = apphost::icon_png(&app.exe) else {
            tracing::info!("nessuna icona per «{}» ({}): non si cerca più per 6 ore", app.name, app.exe);
            missing().insert(app.exe.clone(), std::time::Instant::now());
            return None;
        };
        let _ = std::fs::create_dir_all(cache.parent()?);
        let _ = std::fs::write(&cache, &png);
        Some(png)
    }
}

pub(super) async fn list_apps(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<ClientQuery>) -> Json<Vec<RemoteAppOffer>> {
    Json(s.app_offers(&who.map(|w| w.0.name).unwrap_or(q.client)))
}

pub(super) async fn app_icon(State(s): State<Arc<Server>>, Path(id): Path<String>) -> axum::response::Response {
    let s2 = s.clone();
    match tokio::task::spawn_blocking(move || s2.app_icon_png(&id)).await.ok().flatten() {
        Some(png) => ([(axum::http::header::CONTENT_TYPE, "image/png")], png).into_response(),
        None => (StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!("icona non disponibile", "icon not available").into() })).into_response(),
    }
}

pub(super) async fn open_app(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Json(mut req): Json<UseRequest>) -> ApiResult<LaunchOutcome> {
    if let Some(w) = who {
        req.client = w.0.name;
    }
    let Some((_, app, settings)) = s.app_config(&id) else {
        return err(StatusCode::NOT_FOUND, lanusb_core::tr!("programma non più offerto da questo PC", "program no longer offered by this PC"));
    };
    if settings.mode == lanusb_core::model::Mode::Disabled || !s.may_use(&settings, &req.client) || !app.allowed(&req.client) {
        return err(StatusCode::FORBIDDEN, s.closed_text(&settings).unwrap_or_else(|| lanusb_core::tr!("questo client non è ammesso a questo programma", "this client is not allowed to use this program").to_string()));
    }
    if !s.cfg.gather_facts {
        // Prove e dispositivi finti: non si apre nulla davvero.
        return Ok(Json(LaunchOutcome::Attached { pid: 0 }));
    }
    if s.cfg.launch_via_agent {
        let rx = {
            let mut l = s.launches.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            l.next_id += 1;
            let id = l.next_id;
            l.pending.push_back((id, app));
            let (tx, rx) = tokio::sync::oneshot::channel();
            l.waiting.insert(id, tx);
            rx
        };
        s.launch_ready.notify_waiters();
        return match tokio::time::timeout(Duration::from_secs(20), rx).await {
            Ok(Ok(Ok(o))) => Ok(Json(o)),
            Ok(Ok(Err(e))) => err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!(format!("il programma non si apre sul server: {e}"), format!("the program does not open on the server: {e}"))),
            _ => err(StatusCode::SERVICE_UNAVAILABLE, lanusb_core::tr!("nessuno ha fatto l'accesso a Windows sul server: serve un utente collegato per aprire i programmi", "nobody is signed in to Windows on the server: a signed-in user is needed to open programs")),
        };
    }
    match tokio::task::spawn_blocking(move || apphost::launch(&app)).await {
        Ok(Ok(o)) => {
            tracing::info!("App remota {id} aperta per {}: {o:?}", req.client);
            Ok(Json(o))
        }
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!(format!("il programma non si apre sul server: {e}"), format!("the program does not open on the server: {e}"))),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// L'agente della sessione utente chiede la prossima apertura (attesa
/// fino a 25 s; 204 se non c'è nulla).
/// Client e telefoni in attesa di un sì, per l'agente: risponde appena ce
/// n'è uno.
pub(super) async fn agent_pending(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Query(q): Query<WaitQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    loopback_only(&addr)?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(q.wait.min(60));
    loop {
        let asking = s.asking.notified();
        let clients: Vec<ClientRecord> = s.clients().into_iter().filter(|c| c.status == ClientStatus::Pending && !c.code.is_empty()).collect();
        let phones = s.portal.waiting();
        let over = tokio::time::Instant::now() >= deadline;
        if over || !clients.is_empty() || !phones.is_empty() {
            return Ok(Json(serde_json::json!({ "clients": clients, "phones": phones })));
        }
        tokio::select! {
            _ = asking => {}
            _ = tokio::time::sleep_until(deadline) => {}
            _ = s.leaving() => return Ok(Json(serde_json::json!({ "clients": [], "phones": [] }))),
        }
    }
}

pub(super) async fn agent_next_launch(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> axum::response::Response {
    if let Err(e) = loopback_only(&addr) {
        return e.into_response();
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(55);
    loop {
        let notified = s.launch_ready.notified();
        if let Some((id, app)) = s.launches.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pending.pop_front() {
            return Json(serde_json::json!({ "id": id, "app": app })).into_response();
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return StatusCode::NO_CONTENT.into_response();
        }
    }
}

pub(super) async fn agent_launch_result(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path(id): Path<u64>,
    Json(r): Json<Result<LaunchOutcome, String>>,
) -> StatusCode {
    if loopback_only(&addr).is_err() {
        return StatusCode::FORBIDDEN;
    }
    if let Some(tx) = s.launches.lock().unwrap_or_else(std::sync::PoisonError::into_inner).waiting.remove(&id) {
        let _ = tx.send(r);
    }
    StatusCode::NO_CONTENT
}

#[derive(serde::Deserialize)]
pub(super) struct ViewQuery {
    #[serde(default)]
    client: String,
    /// Il client sa mostrare più finestre (dalla 0.3.5): `multi=1` o `true`.
    #[serde(default, deserialize_with = "flag")]
    multi: bool,
    /// Il client sa ricomporre le zone cambiate (dalla 0.3.9).
    #[serde(default, deserialize_with = "flag")]
    patches: bool,
}

/// Interruttore nell'indirizzo: 1/0, true/false, yes/no.
pub(super) fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let s = <String as serde::Deserialize>::deserialize(d)?;
    Ok(matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// Una postazione apre la finestra di un programma (WebSocket): riceve le
/// immagini e manda mouse e tastiera.
pub(super) async fn view_app(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path(id): Path<String>,
    Query(q): Query<ViewQuery>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> axum::response::Response {
    let client = who.map(|w| w.0.name).unwrap_or(q.client);
    let client = if client.trim().is_empty() { "server".to_string() } else { client };
    let Some((_, app, settings)) = s.app_config(&id) else {
        return (StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!("programma non più offerto da questo PC", "program no longer offered by this PC").into() })).into_response();
    };
    if settings.mode == lanusb_core::model::Mode::Disabled || !s.may_use(&settings, &client) || !app.allowed(&client) {
        return (StatusCode::FORBIDDEN, Json(ApiError { error: lanusb_core::tr!("questo client non è ammesso a questo programma", "this client is not allowed to use this program").into() })).into_response();
    }
    let hub = s.remote.get_or_create(&id, app);
    if hub.needs_host() {
        s.start_remote_host(&hub);
    }
    let (multi, patches) = (q.multi, q.multi && q.patches);
    ws.on_upgrade(move |sock| remote_viewer(s, hub, client, multi, patches, sock))
}

async fn remote_viewer(s: Arc<Server>, hub: Arc<crate::remote::RemoteHub>, client: String, multi: bool, patches: bool, sock: axum::extract::ws::WebSocket) {
    use axum::extract::ws::Message;
    use futures_util::{SinkExt, StreamExt};
    use tokio::sync::broadcast::error::RecvError;
    let (vid, mut sub) = hub.join_with(&client, patches);
    tracing::info!("App remota «{}»: {client} guarda", hub.app.name);
    let (mut tx, mut rx) = sock.split();
    let state = |hub: &crate::remote::RemoteHub| Message::Text(serde_json::to_string(&hub.state_for(vid)).unwrap_or_default().into());
    // Prima si segna visto, poi si legge lo stato: un cambiamento che arriva
    // mentre lo si manda (il programma che parte) non va perso.
    sub.changed.borrow_and_update();
    let mut ok = tx.send(state(&hub)).await.is_ok();
    // Ai client di prima solo la finestra principale, senza numero.
    // Le zone solo a chi le sa ricomporre.
    let pass = |f: bytes::Bytes| match () {
        _ if !multi => crate::remote::legacy_frame(&f, hub.main_window()),
        _ if !patches && crate::remote::is_patch(&f) => None,
        _ => Some(f),
    };
    for f in std::mem::take(&mut sub.first) {
        if let Some(f) = pass(f) {
            ok = ok && tx.send(Message::Binary(f)).await.is_ok();
        }
    }
    while ok {
        tokio::select! {
            f = sub.frames.recv() => match f {
                Ok(f) => {
                    if let Some(f) = pass(f) {
                        ok = tx.send(Message::Binary(f)).await.is_ok();
                    }
                }
                // Immagini perse per la rete lenta: le zone dopo non
                // basterebbero, servono immagini intere.
                Err(RecvError::Lagged(_)) => hub.refresh(),
                Err(RecvError::Closed) => break,
            },
            c = sub.changed.changed() => {
                if c.is_err() {
                    break;
                }
                ok = tx.send(state(&hub)).await.is_ok();
            }
            m = rx.next() => match m {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(msg) = serde_json::from_str::<crate::remote::Input>(&t) {
                        hub.input(vid, msg);
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
        }
    }
    tracing::info!("App remota «{}»: {client} ha chiuso", hub.app.name);
    if hub.leave(vid) == 0 {
        tokio::spawn(async move {
            tokio::time::sleep(hub.linger()).await;
            if s.remote.remove_if_idle(&hub) {
                tracing::info!("App remota «{}»: trasmissione fermata", hub.app.name);
            }
        });
    }
}

/// Programmi trasmessi ora: chi guarda e chi comanda.
pub(super) async fn live_apps(State(s): State<Arc<Server>>) -> Json<serde_json::Value> {
    let v: Vec<_> = s.remote.status().into_iter().map(|(app, viewers, controller)| serde_json::json!({ "app": app, "viewers": viewers, "controller": controller })).collect();
    Json(serde_json::Value::Array(v))
}

/// L'agente chiede la prossima trasmissione da avviare (attesa fino a
/// 25 s; 204 se non c'è nulla).
pub(super) async fn agent_next_stream(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> axum::response::Response {
    if let Err(e) = loopback_only(&addr) {
        return e.into_response();
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(55);
    loop {
        let notified = s.stream_ready.notified();
        if let Some(r) = s.streams.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pop_front() {
            return Json(r).into_response();
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return StatusCode::NO_CONTENT.into_response();
        }
    }
}

/// L'agente trasmette la finestra (immagini) e riceve l'input.
pub(super) async fn agent_stream(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path((hub, gen)): Path<(String, u64)>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> axum::response::Response {
    if let Err(e) = loopback_only(&addr) {
        return e.into_response();
    }
    let Some(hub) = s.remote.get(&hub) else {
        return (StatusCode::GONE, Json(ApiError { error: lanusb_core::tr!("nessuno guarda più questo programma", "nobody is watching this program any more").into() })).into_response();
    };
    let Some(mut input) = hub.attach_host(gen) else {
        return (StatusCode::GONE, Json(ApiError { error: lanusb_core::tr!("trasmissione superata", "stream superseded").into() })).into_response();
    };
    ws.on_upgrade(move |sock| async move {
        use axum::extract::ws::Message;
        use crate::remote::{HostMsg, HostOut};
        use futures_util::{SinkExt, StreamExt};
        let (mut tx, mut rx) = sock.split();
        loop {
            tokio::select! {
                m = input.recv() => match m {
                    Some(m) => {
                        if tx.send(Message::Text(serde_json::to_string(&m).unwrap_or_default().into())).await.is_err() {
                            break;
                        }
                    }
                    None => break, // nessuno guarda più
                },
                m = rx.next() => match m {
                    Some(Ok(Message::Binary(b))) => {
                        if !hub.host_out(gen, HostOut::Frame(b)) {
                            break;
                        }
                    }
                    Some(Ok(Message::Text(t))) => {
                        if let Ok(m) = serde_json::from_str::<HostMsg>(&t) {
                            hub.host_out(gen, HostOut::Msg(m));
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                },
            }
        }
        let _ = tx.close().await;
        hub.host_ended(gen, None);
    })
}

impl Server {
    /// Avvia la cattura della finestra: nell'agente della sessione utente
    /// (Windows), oppure qui (Debian, prove).
    fn start_remote_host(self: &Arc<Self>, hub: &Arc<crate::remote::RemoteHub>) {
        if !self.cfg.launch_via_agent {
            // Senza dati veri del sistema (prove, principale finto): finestra finta.
            crate::remote::start_in_process(hub.clone(), !self.cfg.gather_facts);
            return;
        }
        let gen = hub.host_starting();
        self.streams.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back(StreamRequest { hub: hub.id.clone(), gen, app: hub.app.clone() });
        self.stream_ready.notify_waiters();
        let hub = hub.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            if hub.host_unclaimed(gen) {
                hub.host_ended(gen, Some(lanusb_core::tr!("nessuno ha fatto l'accesso a Windows sul server: serve un utente collegato per mostrare i programmi", "nobody is signed in to Windows on the server: a signed-in user is needed to show programs").into()));
            }
        });
    }

    /// Input ricevuto dalla finestra finta (prove).
    pub fn remote_mock_input(&self, id: &str) -> Vec<crate::remote::ViewerMsg> {
        self.remote.get(id).map(|h| h.mock_log.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()).unwrap_or_default()
    }

    /// Programmi trasmessi ora e quante postazioni li guardano.
    pub fn remote_viewers(&self) -> Vec<(String, usize)> {
        self.remote.status().into_iter().map(|(a, v, _)| (a, v.len())).collect()
    }
}
