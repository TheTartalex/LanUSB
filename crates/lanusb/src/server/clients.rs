//! Chi può entrare: abbinamento, approvazione, accesso e nomi dei client.

use super::*;

/// Percorsi aperti a tutti: servono per presentarsi.
const PUBLIC_PATHS: [&str; 5] = ["/api/v1/hello", "/api/v1/pair", "/api/v1/auth", "/api/v1/m/pair", "/api/v1/m/me"];

/// Richiesta fatta da un browser. Da 127.0.0.1 si fidano solo i programmi di
/// LanUSB (finestra, agente, comandi), che non mandano queste intestazioni:
/// una pagina web aperta sul server (CSRF, DNS rebinding) deve abbinarsi
/// come ogni altra postazione.
fn from_browser(h: &axum::http::HeaderMap) -> bool {
    h.contains_key(axum::http::header::ORIGIN) || h.contains_key("sec-fetch-mode") || h.contains_key("sec-fetch-site")
}

pub(super) async fn require_auth(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = req.uri().path();
    // Un tunnel o un proxy su questo PC fa sembrare vicino chi è lontano: da
    // lì niente fiducia, e la pagina dei clienti ha la sua porta.
    let relayed = addr.ip().is_loopback() && crate::portal::guests::forwarded(req.headers());
    if relayed && (crate::portal::guests::public_path(path) || crate::portal::tablets::public_path(path)) {
        return (StatusCode::FORBIDDEN, Json(ApiError { error: format!("http://127.0.0.1:{}", crate::portal::guests::OUTSIDE_PORT) })).into_response();
    }
    if PUBLIC_PATHS.contains(&path) || crate::portal::guests::public_path(path) || crate::portal::tablets::public_path(path) || (s.cfg.trust_loopback && addr.ip().is_loopback() && !relayed && !from_browser(req.headers())) {
        return next.run(req).await;
    }
    // Telefono o tablet della pagina web: solo i suoi percorsi.
    if s.settings.services.portal && crate::portal::cookie(req.headers()).is_some() && !req.headers().contains_key(axum::http::header::AUTHORIZATION) {
        let Some(who) = s.portal.check(req.headers(), addr.ip()) else {
            return (StatusCode::UNAUTHORIZED, Json(ApiError { error: lanusb_core::tr!("questo telefono non è (più) autorizzato dal server", "this phone is not (or no longer) authorised by the server").into() })).into_response();
        };
        if !crate::portal::phone_path(path) {
            return (StatusCode::FORBIDDEN, Json(ApiError { error: lanusb_core::tr!("non disponibile dalla pagina per telefoni", "not available from the phone page").into() })).into_response();
        }
        // Contro le pagine di altri siti: le modifiche portano un'intestazione
        // che un altro sito non può aggiungere senza permesso.
        let ws = req.headers().contains_key(axum::http::header::UPGRADE);
        if req.method() != axum::http::Method::GET && req.method() != axum::http::Method::HEAD && !ws && !req.headers().contains_key("x-lanusb") {
            return (StatusCode::FORBIDDEN, Json(ApiError { error: "x-lanusb".into() })).into_response();
        }
        req.extensions_mut().insert(who);
        return next.run(req).await;
    }
    let secure = req.extensions().get::<crate::secure::Secure>().is_some();
    let token = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);
    match token.and_then(|t| s.check_token(&t, addr.ip(), secure)) {
        Some(who) => {
            s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).client_ips.insert(who.name.clone(), addr.ip());
            req.extensions_mut().insert(who);
            next.run(req).await
        }
        None => (StatusCode::UNAUTHORIZED, Json(ApiError { error: lanusb_core::tr!("client non riconosciuto: serve l'abbinamento approvato dal server", "client not recognised: a pairing approved by the server is needed").into() })).into_response(),
    }
}

/// Scanner offerto con eSCL (vedi [`crate::escl`]).
pub(crate) struct EsclDevice {
    pub key: String,
    pub name: String,
    pub feeder: bool,
}

impl Server {
    pub fn name(&self) -> String {
        self.cfg.name.clone()
    }

    pub fn portal(&self) -> &Arc<crate::portal::Portal> {
        &self.portal
    }

    pub fn guests(&self) -> &crate::portal::guests::Guests {
        &self.guests
    }

    pub fn hotspot(&self) -> &crate::portal::hotspot::Hotspot {
        &self.hotspot
    }

    pub fn portal_enabled(&self) -> bool {
        self.settings.services.portal
    }

    pub fn portal_http_port(&self) -> u16 {
        self.settings.ports.control
    }

    pub fn portal_https_port(&self) -> u16 {
        self.settings.ports.portal
    }

    /// Tutti i dispositivi condivisi, con chi li sta usando: solo da vedere.
    pub fn portal_status(&self, client: Option<&str>) -> Vec<serde_json::Value> {
        let now = self.now();
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut v: Vec<DeviceView> = g.devices.iter().filter(|(_, e)| e.settings.mode != Mode::Disabled && client.is_none_or(|c| e.settings.is_allowed(c))).map(|(k, e)| self.device_view(k, e, now)).collect();
        v.sort_by_key(|d| (d.group.is_none(), d.group.clone(), g.store.rank(&d.key), d.name.to_lowercase()));
        v.into_iter()
            .map(|d| {
                serde_json::json!({ "name": d.name, "kind": d.kind, "online": d.online, "group": d.group, "note": d.note, "queue": d.state.queue.len(),
                    "holder": d.state.holder.map(|h| h.client), "closed": d.closed.then(|| d.hours.map(|h| h.text())).flatten() })
            })
            .collect()
    }

    /// Webcam e microfoni che un telefono può guardare e ascoltare: quelli
    /// condivisi dal server (ammessi per `client`) e quelli degli altri telefoni.
    pub fn portal_sources(&self, client: Option<&str>) -> serde_json::Value {
        let mut video = Vec::new();
        let mut audio = Vec::new();
        {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (k, e) in g.devices.iter() {
                if !e.online || e.settings.mode != Mode::AutoShare || client.is_some_and(|c| !self.may_use(&e.settings, c)) {
                    continue;
                }
                let name = e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
                let sv = services(e);
                if sv.iter().any(|x| x == "video") {
                    video.push(serde_json::json!({ "key": k.0, "name": name }));
                }
                if sv.iter().any(|x| x == "audio") {
                    audio.push(serde_json::json!({ "key": k.0, "name": name }));
                }
            }
        }
        for d in self.portal.device_views() {
            let item = serde_json::json!({ "key": d.key.0, "name": d.name, "phone": true });
            if d.kind == DeviceKind::Webcam {
                video.push(item);
            } else {
                audio.push(item);
            }
        }
        serde_json::json!({ "video": video, "audio": audio, "windows": self.cast.sources(), "server": self.cfg.name })
    }

    fn escl_entries(&self) -> Vec<EsclDevice> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices
            .iter()
            .filter(|_| self.settings.services.escl)
            .filter(|(_, e)| e.online && e.settings.escl && e.settings.mode == Mode::AutoShare && e.can_scan())
            .map(|(k, e)| {
                let name = e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
                let low = name.to_lowercase();
                // Alimentatore: multifunzione con fax o scanner documentali.
                let feeder = e.functions().contains(&lanusb_core::model::Function::Fax) || ["adf", "feeder", "scansnap", "fi-", "ds-", "ads-", "imageformula", "mfc-"].iter().any(|w| low.contains(w));
                EsclDevice { key: k.0.clone(), name, feeder }
            })
            .collect()
    }

    pub(crate) fn escl_device(&self, id: &str) -> Option<EsclDevice> {
        self.escl_entries().into_iter().find(|d| crate::escl::escl_id(&d.key) == id)
    }

    pub(crate) fn escl_announce(&self) -> Vec<crate::escl::Announce> {
        self.escl_entries().into_iter().map(|d| crate::escl::Announce { id: crate::escl::escl_id(&d.key), name: d.name, key: d.key, feeder: d.feeder }).collect()
    }

    pub(crate) fn escl_submit(&self, key: &str, client: &str, settings: lanusb_core::autoshare::scan::ScanSettings) -> Result<JobId, String> {
        let (dev, prio) = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let k = DeviceKey(key.to_string());
            let e = g.devices.get(&k).ok_or_else(|| lanusb_core::tr!("dispositivo sconosciuto", "unknown device").to_string())?;
            (Self::job_device(&k, e), e.settings.priority_of(client))
        };
        self.jobs.scan(&dev, client, prio, settings, self.now()).map(|v| v.id).map_err(|e| e.to_string())
    }

    /// Capacità vere dello scanner, per dichiararle in rete (bloccante la
    /// prima volta).
    pub(crate) fn escl_caps(&self, key: &str) -> lanusb_core::autoshare::scan::ScanCaps {
        let dev = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let k = DeviceKey(key.to_string());
            g.devices.get(&k).map(|e| Self::job_device(&k, e))
        };
        dev.map(|d| self.jobs.scan_caps(&d)).unwrap_or_default()
    }

    pub(crate) fn escl_job(&self, id: JobId) -> Option<JobView> {
        self.jobs.get(id)
    }

    pub(crate) fn escl_confirm(&self, id: JobId, client: &str) -> bool {
        self.jobs.confirm(id, Some(client)).is_ok()
    }

    pub(crate) fn escl_cancel(&self, id: JobId, client: &str) {
        let _ = self.jobs.cancel(id, Some(client), self.now());
    }

    /// La pagina `n` (da 0) di una scansione.
    pub(crate) fn escl_result(&self, id: JobId, client: &str, n: usize) -> Option<(PathBuf, &'static str)> {
        self.jobs.results(id, Some(client)).ok()?.into_iter().nth(n).filter(|(p, _)| p.is_file())
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    fn check_token(&self, token: &str, ip: IpAddr, secure: bool) -> Option<AuthClient> {
        let now = std::time::Instant::now();
        let mut a = self.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let a = &mut *a;
        let t = a.tokens.get_mut(token)?;
        if t.secure && !secure {
            return None;
        }
        if t.expires < now || t.ip != ip {
            a.tokens.remove(token);
            return None;
        }
        // Approvazione tolta nel frattempo: l'accesso finisce subito.
        let Some(rec) = a.registry.get(&t.client_id).filter(|r| r.status == ClientStatus::Approved).cloned() else {
            a.tokens.remove(token);
            return None;
        };
        t.expires = now + TOKEN_TTL;
        a.registry.touch(&rec.id, &ip.to_string(), &lanusb_core::time::now_rfc3339());
        let who = AuthClient { id: rec.id, name: rec.name };
        if self.watch.place(&who, ip, &t.own) {
            self.tell_security();
        }
        Some(who)
    }

    pub(super) fn hello(&self, nonce: &str) -> Hello {
        let challenge = identity::random_nonce();
        let now = std::time::Instant::now();
        {
            let mut a = self.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            a.challenges.retain(|_, t| now.duration_since(*t) < CHALLENGE_TTL);
            // Pieno (qualcuno chiede /hello di continuo): via la sfida più vecchia, non tutte,
            // così gli abbinamenti in corso non falliscono.
            if a.challenges.len() >= 10_000 {
                if let Some(old) = a.challenges.iter().min_by_key(|(_, t)| **t).map(|(k, _)| k.clone()) {
                    a.challenges.remove(&old);
                }
            }
            a.challenges.insert(challenge.clone(), now);
        }
        let id = self.identity.id();
        Hello {
            signature: self.identity.sign(&identity::hello_message(&id, nonce, &challenge)),
            id,
            name: self.cfg.name.clone(),
            public_key: self.identity.public_hex(),
            version: env!("CARGO_PKG_VERSION").into(),
            challenge,
        }
    }

    /// Risposta alla ricerca in rete.
    pub fn discovery_reply(&self, nonce: &str, port: u16) -> DiscoveryReply {
        let id = self.identity.id();
        DiscoveryReply {
            signature: self.identity.sign(&identity::discover_message(&id, nonce, &self.cfg.name, port)),
            id,
            name: self.cfg.name.clone(),
            public_key: self.identity.public_hex(),
            port,
            version: env!("CARGO_PKG_VERSION").into(),
        }
    }

    /// Postazioni conosciute (per l'agente e la riga di comando del principale).
    pub fn clients(&self) -> Vec<ClientRecord> {
        self.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner).registry.list()
    }

    /// Approva una postazione (identificativo, inizio o nome); restituisce
    /// quelle sostituite perché con lo stesso nome.
    pub fn approve_client(&self, q: &str) -> Option<Vec<ClientRecord>> {
        let mut a = self.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let id = a.registry.find(q)?.id.clone();
        let removed = a.registry.approve(&id).unwrap_or_default();
        for r in &removed {
            Self::revoke_tokens(&mut a, &r.id);
        }
        if let Some(c) = a.registry.get(&id) {
            tracing::info!("client «{}» ({}) approvato", c.name, c.id);
        }
        Some(removed)
    }

    /// Rifiuta: gli accessi in corso finiscono subito.
    pub fn reject_client(&self, q: &str) -> bool {
        let mut a = self.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(id) = a.registry.find(q).map(|c| c.id.clone()) else { return false };
        a.registry.reject(&id);
        Self::revoke_tokens(&mut a, &id);
        tracing::info!("client {id} rifiutato");
        true
    }

    fn revoke_tokens(a: &mut AuthState, id: &str) {
        a.tokens.retain(|_, t| t.client_id != id);
    }
}

#[derive(serde::Deserialize)]
pub(super) struct HelloQuery {
    nonce: String,
}

pub(super) async fn hello(State(s): State<Arc<Server>>, Query(q): Query<HelloQuery>) -> ApiResult<Hello> {
    if q.nonce.is_empty() || q.nonce.len() > 128 {
        return err(StatusCode::BAD_REQUEST, lanusb_core::tr!("sfida non valida", "invalid challenge"));
    }
    Ok(Json(s.hello(&q.nonce)))
}

pub(super) async fn pair(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Json(r): Json<PairRequest>) -> ApiResult<PairResponse> {
    s.calm(addr.ip())?;
    let now = lanusb_core::time::now_rfc3339();
    let out = s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner).registry.pair(&s.identity, &r.client_id, &r.public_key, &r.name, &r.signature, &addr.ip().to_string(), &now, identity::Proof { commit: r.commit.as_deref(), nonce: r.nonce.as_deref() });
    let reply = |c: ClientRecord| PairResponse { status: c.status, nonce: Some(c.nonce).filter(|n| !n.is_empty()), code: c.code, name: c.name };
    match out {
        Ok(PairOutcome::New(c)) => {
            tracing::info!("nuovo client «{}» ({}, {}) chiede di collegarsi · codice {}", c.name, c.id, c.last_ip, c.code);
            s.asking.notify_waiters();
            Ok(Json(reply(c)))
        }
        Ok(PairOutcome::Known(c)) => Ok(Json(reply(c))),
        Err(e) => {
            s.wrong(addr.ip());
            err(StatusCode::BAD_REQUEST, e.to_string())
        }
    }
}

pub(super) async fn auth(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, tls: Option<axum::Extension<crate::secure::Secure>>, Json(r): Json<AuthRequest>) -> ApiResult<AuthResponse> {
    s.calm(addr.ip())?;
    let now = std::time::Instant::now();
    let mut a = s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // La sfida vale una volta sola.
    match a.challenges.remove(&r.challenge) {
        Some(t) if now.duration_since(t) < CHALLENGE_TTL => {}
        _ => return err(StatusCode::UNAUTHORIZED, lanusb_core::tr!("sfida scaduta: riprovare", "challenge expired: try again")),
    }
    let Some(rec) = a.registry.get(&r.client_id).cloned() else {
        return err(StatusCode::UNAUTHORIZED, lanusb_core::tr!("client sconosciuto: va prima abbinato al server", "unknown client: it must first be paired with the server"));
    };
    let ok = identity::public_from_hex(&rec.public_key).is_some_and(|pk| identity::verify(&pk, &identity::auth_message(&s.identity.id(), &rec.id, &r.challenge), &r.signature));
    if !ok {
        tracing::warn!("firma non valida per il client {} da {}", rec.id, addr.ip());
        s.wrong(addr.ip());
        return err(StatusCode::UNAUTHORIZED, lanusb_core::tr!("firma non valida", "invalid signature"));
    }
    match rec.status {
        ClientStatus::Approved => {
            let token = format!("{}{}", identity::random_nonce(), identity::random_nonce());
            a.tokens.retain(|_, t| t.expires > now);
            a.tokens.insert(token.clone(), TokenInfo { client_id: rec.id.clone(), ip: addr.ip(), expires: now + TOKEN_TTL, secure: tls.is_some(), own: r.addrs.iter().copied().take(32).collect() });
            a.registry.touch(&rec.id, &addr.ip().to_string(), &lanusb_core::time::now_rfc3339());
            Ok(Json(AuthResponse { token, expires_in_secs: TOKEN_TTL.as_secs(), name: rec.name }))
        }
        ClientStatus::Pending => err(StatusCode::FORBIDDEN, lanusb_core::tr!(format!("in attesa di approvazione sul server (codice {})", rec.code), format!("waiting for approval on the server (code {})", rec.code))),
        ClientStatus::Rejected => err(StatusCode::FORBIDDEN, lanusb_core::tr!("questo client è stato rifiutato dal server", "this client was refused by the server")),
    }
}

/// Nomi dei client approvati, per le regole di un dispositivo.
pub(super) async fn client_names(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> ApiResult<Vec<String>> {
    may_manage(&s, &addr, &who)?;
    Ok(Json(s.clients().into_iter().filter(|c| c.status == lanusb_core::identity::ClientStatus::Approved).map(|c| c.name).collect()))
}

pub(super) async fn list_clients(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> ApiResult<Vec<ClientRecord>> {
    loopback_only(&addr)?;
    Ok(Json(s.clients()))
}

fn find_client(s: &Server, q: &str) -> Result<String, (StatusCode, Json<ApiError>)> {
    s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner).registry.find(q).map(|c| c.id.clone()).ok_or((StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!(format!("nessun client «{q}»"), format!("no client “{q}”")) })))
}

pub(super) async fn approve_client(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Path(q): Path<String>) -> ApiResult<Vec<ClientRecord>> {
    loopback_only(&addr)?;
    match s.approve_client(&q) {
        Some(removed) => Ok(Json(removed)),
        None => err(StatusCode::NOT_FOUND, lanusb_core::tr!(format!("nessun client «{q}»"), format!("no client “{q}”"))),
    }
}

pub(super) async fn reject_client(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Path(q): Path<String>) -> StatusCode {
    if loopback_only(&addr).is_err() {
        return StatusCode::FORBIDDEN;
    }
    if s.reject_client(&q) {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

pub(super) async fn remove_client(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Path(q): Path<String>) -> StatusCode {
    if loopback_only(&addr).is_err() {
        return StatusCode::FORBIDDEN;
    }
    let Ok(id) = find_client(&s, &q) else { return StatusCode::NOT_FOUND };
    let mut a = s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let gone = a.registry.remove(&id);
    Server::revoke_tokens(&mut a, &id);
    drop(a);
    // Quello che lo aspettava non deve andare a un altro con lo stesso nome.
    if let Some(c) = gone {
        s.post.drop_person(&c.name);
    }
    s.clip.kick(&id);
    s.desk.kick(&id);
    s.cast.kick(&id);
    tracing::info!("client {id} dimenticato");
    StatusCode::NO_CONTENT
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct RenameRequest {
    pub name: String,
}

pub(super) async fn rename_client(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Path(q): Path<String>, Json(r): Json<RenameRequest>) -> StatusCode {
    if loopback_only(&addr).is_err() {
        return StatusCode::FORBIDDEN;
    }
    if r.name.trim().is_empty() {
        return StatusCode::BAD_REQUEST;
    }
    let Ok(id) = find_client(&s, &q) else { return StatusCode::NOT_FOUND };
    s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner).registry.rename(&id, &r.name);
    // Si ricollega con il nome nuovo.
    s.clip.kick(&id);
    s.desk.kick(&id);
    s.cast.kick(&id);
    StatusCode::NO_CONTENT
}
