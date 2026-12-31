//! Statistiche d'uso, accensione a distanza e prova della rete.

use super::*;

#[derive(serde::Deserialize)]
pub(super) struct UsageQuery {
    #[serde(default)]
    days: Option<u32>,
}

/// Statistiche d'uso degli ultimi giorni (di serie 30).
pub(super) async fn usage_rows(State(s): State<Arc<Server>>, Query(q): Query<UsageQuery>) -> Json<serde_json::Value> {
    let today = crate::usage::today();
    let from = crate::usage::days_before(&today, q.days.unwrap_or(30).clamp(1, 400) - 1);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let rows = s.events.usage.rows(&from, &today, now);
    Json(serde_json::json!({ "from": from, "to": today, "rows": rows }))
}

/// Schede di rete del server: i client le ricordano per accenderlo.
pub(super) async fn wake_info() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "macs": tokio::task::spawn_blocking(crate::lan::macs).await.unwrap_or_default() }))
}

#[derive(serde::Deserialize)]
pub(super) struct WakeReq {
    name: String,
}

/// Accende un PC abbinato (che deve averlo acceso nel BIOS).
pub(super) async fn wake_pc(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<WakeReq>) -> ApiResult<serde_json::Value> {
    let macs = s.macs.get(&r.name);
    tracing::info!("accensione a distanza di {} chiesta da {}", r.name, requester(&who, None).unwrap_or_else(|| "questo PC".into()));
    match tokio::task::spawn_blocking(move || crate::lan::wake(&macs)).await {
        Ok(Ok(n)) => Ok(Json(serde_json::json!({ "sent": n }))),
        Ok(Err(e)) => err(StatusCode::CONFLICT, e.to_string()),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Dati a perdere per misurare la rete, al massimo per 20 secondi.
pub(super) async fn probe_down() -> axum::response::Response {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    let s = futures_util::stream::unfold(crate::lan::Noise::default(), move |mut n| async move { (std::time::Instant::now() < end).then(|| (Ok::<_, std::io::Error>(n.chunk(256 << 10)), n)) });
    // Già «compresso»: nessuno strato lo ricomprime.
    ([(axum::http::header::CONTENT_TYPE, "image/jpeg"), (axum::http::header::CACHE_CONTROL, "no-store, no-transform")], axum::body::Body::from_stream(s)).into_response()
}

pub(super) async fn probe_up(body: axum::body::Body) -> StatusCode {
    use futures_util::StreamExt;
    let mut s = body.into_data_stream();
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while let Some(Ok(_)) = s.next().await {
        if std::time::Instant::now() > end {
            break;
        }
    }
    StatusCode::NO_CONTENT
}

/// I client a cui si può chiedere la prova della rete, e quelli accesi ma da
/// aggiornare.
pub(super) async fn nettest_clients(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> ApiResult<serde_json::Value> {
    may_manage(&s, &addr, &who)?;
    let ready = s.nettests.ready();
    let mut old: Vec<String> = s.logs.agents_on().into_iter().filter(|n| !ready.contains(n) && !n.eq_ignore_ascii_case(&s.cfg.name)).collect();
    old.sort();
    Ok(Json(serde_json::json!({ "ready": ready, "old": old })))
}

#[derive(serde::Deserialize)]
pub(super) struct NetTestStart {
    client: String,
}

pub(super) async fn nettest_start(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<NetTestStart>) -> ApiResult<serde_json::Value> {
    may_manage(&s, &addr, &who)?;
    if !s.nettests.ready().contains(&r.client) {
        return err(StatusCode::CONFLICT, lanusb_core::tr!(format!("{} non è acceso", r.client), format!("{} is not on", r.client)));
    }
    let id = crate::logpack::new_id();
    s.nettests.start(&id, &r.client);
    s.events.push("", "", crate::events::EventKind::NetTest { client: r.client, run: id.clone() });
    Ok(Json(serde_json::json!({ "id": id })))
}

pub(super) async fn nettest_get(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>) -> ApiResult<crate::nettest::Run> {
    may_manage(&s, &addr, &who)?;
    s.nettests.get(&id).map_or_else(|| err(StatusCode::NOT_FOUND, "id"), |r| Ok(Json(r)))
}

pub(super) async fn nettest_put(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<LogFrom>, Json(step): Json<crate::nettest::Step>) -> ApiResult<serde_json::Value> {
    let from = requester(&who, q.client.as_deref()).unwrap_or_default();
    if s.nettests.put(&id, &from, step) {
        Ok(Json(serde_json::json!({ "ok": true })))
    } else {
        err(StatusCode::NOT_FOUND, "id")
    }
}
