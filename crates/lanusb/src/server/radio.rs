//! Bluetooth in AutoShare: ricerca, invio e ricezione dei file.

use super::*;

#[derive(serde::Deserialize)]
pub(super) struct BtQuery {
    pub(super) client: Option<String>,
    to: Option<String>,
    name: Option<String>,
}

impl Server {
    /// Adattatore Bluetooth `key` in AutoShare per la postazione `client`.
    fn bt_adapter(&self, key: &str, client: Option<&str>) -> Result<String, ApiErr> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        if e.kind != DeviceKind::Bluetooth {
            return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è un adattatore Bluetooth", e.info.description), format!("{} is not a Bluetooth adapter", e.info.description))));
        }
        if e.settings.mode == Mode::Disabled {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("l'adattatore non è condiviso dal server", "the adapter is not shared by the server")));
        }
        if !e.online {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("l'adattatore non è collegato al server", "the adapter is not plugged into the server")));
        }
        if let Some(h) = e.arbiter.holder_client() {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!(format!("l'adattatore è in USB fisico su {h}: torna disponibile quando lo rilascia"), format!("the adapter is in physical USB use on {h}: available again once released"))));
        }
        if let Some(c) = client {
            if !self.may_use(&e.settings, c) {
                return Err(api_err(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questo adattatore"), format!("client {c} is not allowed for this adapter"))).to_string()));
            }
        }
        Ok(e.settings.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| e.info.description.clone()))
    }

    /// Ricezione Bluetooth accesa finché un adattatore è condiviso e
    /// collegato; i file arrivati finiscono nel registro.
    pub fn spawn_bluetooth(self: &Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) {
        if !self.cfg.gather_facts {
            return;
        }
        let me = self.clone();
        let events = self.events.clone();
        self.bluetooth.set_on_done(Arc::new(move |j: &crate::bluetooth::SendJob| {
            use crate::events::EventKind;
            let title = format!("{} → {}", j.file, j.to_name);
            let kind = match &j.error {
                None => EventKind::JobDone { client: j.client.clone(), job: j.id.clone(), title, scan: false },
                Some(e) => EventKind::JobFailed { client: j.client.clone(), job: j.id.clone(), title, error: e.clone() },
            };
            events.push("bluetooth", "Bluetooth", kind);
        }));
        let _ = std::thread::Builder::new().name("lanusb-bluetooth".into()).spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let active = {
                    let g = me.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    g.devices.values().any(|e| e.kind == DeviceKind::Bluetooth && e.online && e.settings.mode != Mode::Disabled && e.arbiter.holder_client().is_none())
                };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    me.bluetooth.set_receiving(active);
                    for f in me.bluetooth.new_arrivals() {
                        tracing::info!("Bluetooth: nuovo file ricevuto «{f}»");
                    }
                }));
                if r.is_err() {
                    tracing::error!("Bluetooth: errore interno nel controllo della ricezione");
                }
                std::thread::sleep(Duration::from_secs(5));
            }
            me.bluetooth.set_receiving(false);
        });
    }
}

pub(super) async fn bt_status(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<BtQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    let name = s.bt_adapter(&key, client.as_deref())?;
    let bt = s.bluetooth.clone();
    // Prima volta: elenco dei dispositivi abbinati (veloce, senza ricerca).
    let known = if bt.known().is_empty() && s.cfg.gather_facts {
        let b = bt.clone();
        tokio::task::spawn_blocking(move || b.devices(false)).await.ok().and_then(|r| r.ok()).unwrap_or_default()
    } else {
        bt.known()
    };
    let radio = if s.cfg.gather_facts { tokio::task::spawn_blocking(crate::bluetooth::Bluetooth::radio).await.ok().flatten() } else { None };
    Ok(Json(serde_json::json!({
        "adapter": name,
        "radio": radio,
        "receiving": bt.receiving(),
        "receive_error": bt.receive_error(),
        "devices": known,
        "inbox": bt.inbox(),
        "jobs": bt.jobs(),
        "max_send": crate::bluetooth::MAX_SEND,
    })))
}

pub(super) async fn bt_scan(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<BtQuery>) -> Result<Json<Vec<crate::bluetooth::BtDevice>>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    s.bt_adapter(&key, client.as_deref())?;
    let bt = s.bluetooth.clone();
    let r = tokio::task::spawn_blocking(move || bt.devices(true)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    r.map(Json).map_err(|e| api_err(StatusCode::SERVICE_UNAVAILABLE, e))
}

pub(super) async fn bt_send(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<BtQuery>, body: axum::body::Bytes) -> Result<Json<crate::bluetooth::SendJob>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    s.bt_adapter(&key, client.as_deref())?;
    let to = q.to.as_deref().ok_or_else(|| api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("manca il destinatario", "recipient missing")))?;
    let name = q.name.as_deref().unwrap_or("file");
    s.bluetooth.enqueue(client.as_deref().unwrap_or("server"), to, name, Vec::from(body)).map(Json).map_err(|e| api_err(StatusCode::BAD_REQUEST, e))
}

pub(super) async fn bt_inbox_get(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, name)): Path<(String, String)>, Query(q): Query<BtQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    if let Err(e) = s.bt_adapter(&key, client.as_deref()) {
        return e.into_response();
    }
    let Some(p) = s.bluetooth.inbox_file(&name) else {
        return api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("file non trovato", "file not found")).into_response();
    };
    crate::transfer::serve_file(&p, &name, None, &headers, false).await
}

pub(super) async fn bt_inbox_delete(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, name)): Path<(String, String)>, Query(q): Query<BtQuery>) -> Result<StatusCode, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    s.bt_adapter(&key, client.as_deref())?;
    let p = s.bluetooth.inbox_file(&name).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("file non trovato", "file not found")))?;
    tokio::fs::remove_file(&p).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    tracing::info!("Bluetooth: «{name}» cancellato da {}", client.as_deref().unwrap_or("server"));
    Ok(StatusCode::NO_CONTENT)
}
