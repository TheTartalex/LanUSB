//! Porte seriali condivise: più PC vedono la stessa console.

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct SerialQuery {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    since: u64,
    #[serde(default)]
    wait: u64,
}

#[derive(serde::Deserialize)]
pub(super) struct SerialOpen {
    #[serde(flatten)]
    line: crate::serialmon::Line,
    /// Quale porta, se il dispositivo ne ha più d'una.
    #[serde(default)]
    port: String,
}

#[derive(serde::Deserialize)]
pub(super) struct SerialSend {
    /// In base64.
    #[serde(default)]
    data: String,
    /// Riavvia la scheda (impulso su DTR).
    #[serde(default)]
    reset: bool,
}

impl Server {
    /// Il dispositivo, se ha una seriale che questo client può usare adesso.
    fn serial_target(&self, key: &str, who: &Option<axum::Extension<AuthClient>>, client: Option<&str>) -> Result<(lanusb_core::model::UsbDeviceInfo, String), ApiErr> {
        let by = requester(who, client).unwrap_or_else(|| lanusb_core::tr!("server", "server").into());
        let now = self.now();
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.into())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        if !e.has_serial() || e.settings.mode != Mode::AutoShare {
            return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("non è una porta seriale condivisa", "not a shared serial port")));
        }
        if requester(who, client).is_some_and(|c| !self.may_use(&e.settings, &c)) {
            return Err(api_err(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!("questo client non può usare il dispositivo", "this client cannot use the device").to_string())));
        }
        if !e.online {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è collegato al server", "the device is not plugged into the server")));
        }
        if let Some(h) = e.arbiter.snapshot(now).holder {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!(format!("lo sta usando {} in USB fisico", h.client), format!("{} is using it as physical USB", h.client))));
        }
        Ok((e.info.clone(), by))
    }
}

pub(super) async fn serial_read(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<SerialQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    let (info, by) = s.serial_target(&key, &who, q.client.as_deref())?;
    let page = s.serial.page(&key, &by, q.since, Duration::from_secs(q.wait.min(30))).await;
    // L'elenco delle porte serve solo prima di aprire.
    let ports = if page.open {
        vec![page.path.clone()]
    } else if !s.cfg.gather_facts {
        vec!["demo".into()]
    } else {
        tokio::task::spawn_blocking(move || crate::serial::ports_here(info.vid.unwrap_or(0), info.pid.unwrap_or(0), &info.busid)).await.unwrap_or_default()
    };
    let mut v = serde_json::to_value(page).unwrap_or_default();
    v["ports"] = serde_json::json!(ports);
    Ok(Json(v))
}

pub(super) async fn serial_open(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<SerialQuery>, Json(o): Json<SerialOpen>) -> Result<StatusCode, ApiErr> {
    let (info, by) = s.serial_target(&key, &who, q.client.as_deref())?;
    o.line.check().map_err(|e| api_err(StatusCode::BAD_REQUEST, e))?;
    tokio::task::spawn_blocking(move || {
        if !s.cfg.gather_facts {
            return s.serial.open(&key, &info.busid, "demo", &o.line, &by, || Ok(Box::new(crate::serialmon::Fake::new())));
        }
        let ports = crate::serial::ports_here(info.vid.unwrap_or(0), info.pid.unwrap_or(0), &info.busid);
        let path = match (o.port.as_str(), ports.as_slice()) {
            (_, []) => return Err(lanusb_core::tr!("il server non vede la porta seriale: manca il driver della scheda, o è appena stata collegata", "the server does not see the serial port: the board driver is missing, or it was just plugged in").into()),
            ("", [one]) => one.clone(),
            ("", many) => return Err(lanusb_core::tr!(format!("scegli la porta: {}", many.join(", ")), format!("choose the port: {}", many.join(", ")))),
            (want, many) if many.iter().any(|p| p == want) => want.into(),
            _ => return Err(lanusb_core::tr!("porta sconosciuta", "unknown port").into()),
        };
        tracing::info!("seriale {path} a {} baud per {by}", o.line.baud);
        s.serial.open(&key, &info.busid, &path, &o.line, &by, || crate::serialmon::system(&path, &o.line))
    })
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map(|()| StatusCode::NO_CONTENT)
    .map_err(|e| api_err(StatusCode::CONFLICT, e))
}

pub(super) async fn serial_send(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<SerialQuery>, Json(b): Json<SerialSend>) -> Result<StatusCode, ApiErr> {
    use base64::Engine;
    let (_, by) = s.serial_target(&key, &who, q.client.as_deref())?;
    let data = base64::engine::general_purpose::STANDARD.decode(&b.data).ok().filter(|d| d.len() <= crate::serialmon::MAX_SEND).ok_or_else(|| api_err(StatusCode::BAD_REQUEST, "data"))?;
    let r = if b.reset { s.serial.reset(&key, &by) } else { s.serial.send(&key, &by, data) };
    r.map(|()| StatusCode::NO_CONTENT).map_err(|e| api_err(StatusCode::CONFLICT, e))
}

pub(super) async fn serial_close(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<SerialQuery>) -> Result<StatusCode, ApiErr> {
    s.serial_target(&key, &who, q.client.as_deref())?;
    let _ = tokio::task::spawn_blocking(move || s.serial.close(&key)).await;
    Ok(StatusCode::NO_CONTENT)
}
