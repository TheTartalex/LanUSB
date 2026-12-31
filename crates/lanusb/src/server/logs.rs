//! Pacchetto dei log chiesto ai client e il suo invio.

use super::*;

#[derive(serde::Deserialize)]
pub(super) struct LogStart {
    #[serde(default)]
    client: String,
    /// Chi lo chiede manda anche i log della sua finestra.
    #[serde(default)]
    uploads: bool,
    #[serde(default)]
    send: bool,
}

pub(super) async fn log_start(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<LogStart>) -> ApiResult<serde_json::Value> {
    may_manage(&s, &addr, &who)?;
    let by = requester(&who, Some(&r.client)).unwrap_or_else(|| s.cfg.name.clone());
    match s.start_log_pack(&by, r.uploads, r.send) {
        Ok(id) => Ok(Json(serde_json::json!({ "id": id }))),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub(super) async fn log_status(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> ApiResult<serde_json::Value> {
    may_manage(&s, &addr, &who)?;
    let d = s.logs.dest();
    Ok(Json(serde_json::json!({ "pack": s.logs.current(), "dest": d.ready().then_some(&d.repo), "last_sent": d.last_sent })))
}

#[derive(serde::Deserialize)]
pub(super) struct LogFrom {
    pub(super) client: Option<String>,
}

/// Log di un PC: li manda chiunque sia abbinato, se il server li ha chiesti.
pub(super) async fn log_put(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<LogFrom>, Json(logs): Json<crate::logpack::PcLogs>) -> ApiResult<serde_json::Value> {
    let from = requester(&who, q.client.as_deref()).unwrap_or_else(|| s.cfg.name.clone());
    let s2 = s.clone();
    match tokio::task::spawn_blocking(move || s2.logs.put(&id, &from, &logs)).await.unwrap_or_else(|e| Err(e.to_string())) {
        Ok(true) => Ok(Json(serde_json::json!({ "ok": true }))),
        Ok(false) => err(StatusCode::GONE, lanusb_core::tr!("raccolta dei log già finita", "log collection already finished")),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub(super) async fn log_file(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, headers: axum::http::HeaderMap) -> axum::response::Response {
    if let Err(e) = may_manage(&s, &addr, &who) {
        return e.into_response();
    }
    let Some(p) = s.logs.file(&id) else {
        return api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("pacchetto non più disponibile", "package no longer available")).into_response();
    };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::transfer::serve_file(&p, &name, Some("application/zip"), &headers, false).await
}

fn log_dest_json(s: &Server) -> serde_json::Value {
    let d = s.logs.dest();
    serde_json::json!({ "repo": d.repo, "token_set": !d.token.is_empty(), "auto": d.auto, "last_sent": d.last_sent })
}

pub(super) async fn log_dest_get(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    Ok(Json(log_dest_json(&s)))
}

#[derive(serde::Deserialize)]
pub(super) struct LogDestPut {
    repo: String,
    /// Vuoto: resta quello salvato.
    #[serde(default)]
    token: String,
    #[serde(default)]
    auto: crate::logpack::Auto,
}

pub(super) async fn log_dest_put(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<LogDestPut>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    s.logs.set_dest(&r.repo, &r.token, r.auto).await.map_err(|e| api_err(StatusCode::BAD_REQUEST, e))?;
    tracing::info!("invio dei log: {}", if r.repo.trim().is_empty() { "spento" } else { "impostato" });
    Ok(Json(log_dest_json(&s)))
}
