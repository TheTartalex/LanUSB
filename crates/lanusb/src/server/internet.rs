//! Internet e Wi‑Fi del server condivisi con i client.

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct NetRequest {
    #[serde(default)]
    ssid: String,
    password: Option<String>,
    interface: Option<String>,
    share_internal: Option<bool>,
    client: Option<String>,
}

impl Server {
    /// Schede Wi‑Fi USB in AutoShare (collegate e non prestate) e se la
    /// postazione `client` può usarle.
    fn net_adapters(&self, client: Option<&str>) -> (bool, bool) {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shared: Vec<&DeviceEntry> = g.devices.values().filter(|e| e.kind == DeviceKind::Network && e.online && e.settings.mode != Mode::Disabled && e.arbiter.holder_client().is_none()).collect();
        let allowed = client.is_none_or(|c| shared.iter().any(|e| self.may_use(&e.settings, c)));
        (!shared.is_empty(), allowed)
    }

    /// Condivisione attiva (scheda USB in AutoShare o connessione interna
    /// condivisa) e permessa a `client`.
    fn net_access(&self, client: Option<&str>) -> Result<(), ApiErr> {
        let (usb, allowed) = self.net_adapters(client);
        if self.internet.share_internal() || (usb && allowed) {
            return Ok(());
        }
        if usb {
            return Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("questa postazione non è ammessa per la scheda Wi‑Fi del server", "this workstation is not allowed for the server's Wi‑Fi adapter")));
        }
        Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il server non condivide la sua connessione: metti la scheda Wi‑Fi in condivisione o attiva «Condividi internet con i client» sul server, in Strumenti → Internet", "the server does not share its connection: share the Wi‑Fi adapter or turn on “Share internet with clients” on the server, in Tools → Internet")))
    }

    fn known_client_ip(&self, ip: IpAddr) -> bool {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.client_ips.values().any(|x| *x == ip || x.to_canonical() == ip.to_canonical())
    }

    /// Proxy acceso finché c'è qualcosa da condividere.
    pub(super) async fn keep_internet(self: Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) {
        if !self.cfg.gather_facts {
            return;
        }
        let me = self.clone();
        let allowed: crate::internet::proxy::Allowed = Arc::new(move |ip: IpAddr| ip.is_loopback() || me.known_client_ip(ip));
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let on = self.internet.share_internal() || self.net_adapters(None).0;
            self.internet.set_active(on, allowed.clone()).await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        self.internet.set_active(false, allowed).await;
    }
}

pub(super) async fn net_status(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<BtQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    let local = who.is_none();
    let (usb, allowed) = s.net_adapters(client.as_deref());
    let access = s.net_access(client.as_deref());
    let net = s.internet.clone();
    let (interfaces, networks, online) = if s.cfg.gather_facts {
        let n = net.clone();
        tokio::task::spawn_blocking(move || (crate::internet::wifi::interfaces(), n.networks(false), n.online())).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    } else {
        (Ok(vec![]), Ok(vec![]), false)
    };
    Ok(Json(serde_json::json!({
        "sharing": s.internet.running(),
        "share_internal": s.internet.share_internal(),
        "usb_adapter": usb,
        "allowed": access.is_ok() || (local && !usb) || allowed,
        "access_error": access.err().map(|e| e.1.0.error),
        "port": crate::internet::port(),
        "proxy_error": s.internet.error(),
        "online": online,
        "connections": s.internet.stats.open.load(std::sync::atomic::Ordering::Relaxed),
        "interfaces": interfaces.as_ref().ok(),
        "networks": networks.as_ref().ok(),
        "wifi_error": interfaces.err().or(networks.err()),
        "local": local,
    })))
}

pub(super) async fn net_scan(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<BtQuery>) -> Result<Json<Vec<crate::internet::wifi::Network>>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    if who.is_some() {
        s.net_access(client.as_deref())?;
    }
    let n = s.internet.clone();
    let r = tokio::task::spawn_blocking(move || n.networks(true)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    r.map(Json).map_err(|e| api_err(StatusCode::SERVICE_UNAVAILABLE, e))
}

pub(super) async fn net_connect(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<NetRequest>) -> Result<StatusCode, ApiErr> {
    let client = requester(&who, r.client.as_deref());
    if who.is_some() {
        s.net_access(client.as_deref())?;
    }
    tracing::info!("Wi‑Fi: {} chiede la rete «{}»", client.as_deref().unwrap_or("server"), r.ssid);
    let n = s.internet.clone();
    let res = tokio::task::spawn_blocking(move || {
        let x = crate::internet::wifi::connect(&r.ssid, r.password.as_deref(), r.interface.as_deref());
        n.forget_networks();
        x
    })
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    res.map(|_| StatusCode::NO_CONTENT).map_err(|e| api_err(StatusCode::BAD_GATEWAY, e))
}

pub(super) async fn net_disconnect(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<NetRequest>) -> Result<StatusCode, ApiErr> {
    let client = requester(&who, r.client.as_deref());
    if who.is_some() {
        s.net_access(client.as_deref())?;
    }
    tracing::info!("Wi‑Fi: {} scollega il Wi‑Fi del server", client.as_deref().unwrap_or("server"));
    let n = s.internet.clone();
    let res = tokio::task::spawn_blocking(move || {
        let x = crate::internet::wifi::disconnect(r.interface.as_deref());
        n.forget_networks();
        x
    })
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    res.map(|_| StatusCode::NO_CONTENT).map_err(|e| api_err(StatusCode::BAD_GATEWAY, e))
}

/// Solo dal server stesso: condividere la connessione interna.
pub(super) async fn net_settings(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<NetRequest>) -> Result<StatusCode, ApiErr> {
    if who.is_some() || !addr.ip().is_loopback() {
        return Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("si cambia solo dal server", "can only be changed on the server")));
    }
    if let Some(on) = r.share_internal {
        s.internet.set_share_internal(on).map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        tracing::info!("internet condiviso: connessione del server condivisa {}", if on { "sì" } else { "no" });
    }
    Ok(StatusCode::NO_CONTENT)
}
