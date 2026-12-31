//! Aggiornamenti: stato, pacchetti per i client, controllo e installazione.

use super::*;

impl Server {
    /// Nessuna postazione sta usando un dispositivo (per aggiornare).
    pub fn is_idle(&self) -> bool {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.values().all(|e| e.arbiter.holder_client().is_none()) && !self.jobs.busy() && self.remote.status().is_empty()
    }
}

fn no_updater<T>() -> ApiResult<T> {
    err(StatusCode::NOT_FOUND, lanusb_core::tr!("aggiornamenti non attivi su questo PC", "updates not active on this PC"))
}

pub(super) async fn update_status(State(s): State<Arc<Server>>) -> ApiResult<lanusb_core::update::UpdateStatus> {
    match &s.updater {
        Some(u) => Ok(Json(u.status())),
        None => no_updater(),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct WaitQuery {
    #[serde(default)]
    pub(super) wait: u64,
}

/// Un client allineato resta in linea: si risponde quando il server sta per
/// riavviarsi, o a tempo scaduto. Al posto di una domanda al minuto.
pub(super) async fn update_wait(State(s): State<Arc<Server>>, Query(q): Query<WaitQuery>) -> Json<serde_json::Value> {
    let leaving = tokio::time::timeout(Duration::from_secs(q.wait.min(crate::follow::HOLD.as_secs())), s.leaving()).await.is_ok();
    let plain = leaving && s.updater.as_ref().is_some_and(|u| u.leaves_plain());
    Json(serde_json::json!({ "version": lanusb_core::update::Version::current().to_string(), "leaving": leaving, "plain": plain }))
}

/// Pacchetto per le postazioni: trasmesso a pezzi dal disco (non resta in
/// memoria, anche con più postazioni che si aggiornano insieme) e riprendibile.
pub(super) async fn update_package(State(s): State<Arc<Server>>, Path(target): Path<String>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let t: Option<lanusb_core::update::PackageTarget> = serde_json::from_value(serde_json::Value::String(target)).ok();
    match t.and_then(|t| s.updater.as_ref()?.package(t)) {
        Some((p, _)) => {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            crate::transfer::serve_file(&p, &name, Some("application/octet-stream"), &headers, false).await
        }
        None => (StatusCode::NOT_FOUND, Json(ApiError { error: lanusb_core::tr!("pacchetto non disponibile", "package not available").into() })).into_response(),
    }
}

pub(super) async fn update_check(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> ApiResult<lanusb_core::update::UpdateStatus> {
    loopback_only(&addr)?;
    let Some(u) = s.updater.clone() else { return no_updater() };
    // Si risponde appena si sa che cosa c'è e comunque entro 3 secondi: la
    // finestra segue il resto dallo stato. Con le richieste tenute aperte
    // restava senza collegamenti e non apriva più le altre pagine.
    let st = u.status();
    if st.checking || st.downloading {
        return Ok(Json(st));
    }
    let u2 = u.clone();
    let mut work = tokio::spawn(async move { u2.check().await.map(|_| ()) });
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_secs(3) {
        match tokio::time::timeout(Duration::from_millis(100), &mut work).await {
            Ok(Ok(Err(e))) => return err(StatusCode::BAD_GATEWAY, format!("{e:#}")),
            Ok(_) => break,
            Err(_) if u.status().downloading => break,
            Err(_) => {}
        }
    }
    Ok(Json(u.status()))
}

pub(super) async fn update_install(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> ApiResult<lanusb_core::update::UpdateStatus> {
    loopback_only(&addr)?;
    let Some(u) = s.updater.clone() else { return no_updater() };
    match u.install_now() {
        Ok(()) => Ok(Json(u.status())),
        Err(e) => err(StatusCode::CONFLICT, format!("{e:#}")),
    }
}

/// Da una versione di prova all'ultima ufficiale, dopo un backup completo.
pub(super) async fn update_back(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> ApiResult<serde_json::Value> {
    loopback_only(&addr)?;
    let Some(u) = s.updater.clone() else { return no_updater() };
    let parts: Vec<String> = crate::server_admin::PARTS.iter().map(|(p, _)| p.to_string()).collect();
    let (dir, manifest) = (s.cfg.data_dir.clone(), s.backup_manifest(&parts));
    let saved = tokio::task::spawn_blocking(move || crate::server_admin::save_backup(&dir, manifest)).await.ok().flatten();
    let Some(saved) = saved else {
        return err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!("il backup delle impostazioni non è riuscito: non cambio versione", "the settings backup failed: not changing version"));
    };
    match u.go_back() {
        Ok(v) => Ok(Json(serde_json::json!({ "version": v, "backup": saved }))),
        Err(e) => err(StatusCode::CONFLICT, format!("{e:#}")),
    }
}

pub(super) async fn update_settings(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(new): Json<lanusb_core::update::UpdateSettings>,
) -> ApiResult<lanusb_core::update::UpdateStatus> {
    loopback_only(&addr)?;
    let Some(u) = s.updater.clone() else { return no_updater() };
    // Quello che arriva da lì gira da amministratore: chi raggiunge questa
    // porta (anche un virus di un utente qualunque) non può scegliere da dove.
    if u.status().settings.is_some_and(|c| c.repo != new.repo) {
        return err(StatusCode::FORBIDDEN, lanusb_core::tr!(
            "da dove arrivano gli aggiornamenti si cambia solo da amministratore, nel file update.json della cartella dei dati",
            "where updates come from can only be changed by an administrator, in the file update.json in the data folder"
        ));
    }
    match u.set_settings(new) {
        Ok(()) => Ok(Json(u.status())),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}
