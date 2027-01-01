//! File e testi mandati da un PC a un altro.

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct PostQuery {
    client: Option<String>,
    #[serde(default)]
    wait: u64,
    #[serde(default)]
    offset: u64,
    /// Schede di rete di chi chiede, per poterlo accendere a distanza.
    macs: Option<String>,
}

fn sender(who: &Option<axum::Extension<AuthClient>>, declared: Option<&str>) -> Result<String, ApiErr> {
    requester(who, declared).ok_or_else(|| api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("nome client mancante", "client name missing")))
}

/// Appunti condivisi: dove collegarsi e chi li ha accesi.
pub(super) async fn clip_info(State(s): State<Arc<Server>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "port": s.tunnel_port(), "online": s.clip.online() }))
}

impl Server {
    /// I PC a cui si può scrivere: i client accettati e questo server.
    fn post_names(&self) -> Vec<String> {
        let here = crate::client::default_client_name();
        let mut names: Vec<String> = self.clients().into_iter().filter(|c| c.status == lanusb_core::identity::ClientStatus::Approved).map(|c| c.name).collect();
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&here)) {
            names.insert(0, here);
        }
        names
    }
}

/// Posta di chi chiede, e a chi può scrivere.
pub(super) async fn post_get(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<PostQuery>) -> ApiResult<serde_json::Value> {
    let me = sender(&who, q.client.as_deref())?;
    if let Some(m) = &q.macs {
        s.macs.learn(&me, &m.split(',').map(str::to_string).collect::<Vec<_>>());
    }
    let mail = tokio::select! {
        m = s.post.get(&me, Duration::from_secs(q.wait.min(60))) => m,
        _ = s.leaving() => s.post.get(&me, Duration::ZERO).await,
    };
    let here = crate::client::default_client_name();
    let names = s.post_names();
    let people: Vec<serde_json::Value> = names
        .into_iter()
        .filter(|n| !n.eq_ignore_ascii_case(&me))
        .map(|n| serde_json::json!({ "online": s.post.is_online(&n), "server": n.eq_ignore_ascii_case(&here), "wake": !s.macs.get(&n).is_empty(), "name": n }))
        // Telefoni autorizzati: lo trovano nella loro pagina.
        .chain(s.portal.mail_names().into_iter().map(|n| serde_json::json!({ "online": s.post.is_online(&n), "phone": true, "name": n })))
        .collect();
    Ok(Json(serde_json::json!({ "inbox": mail.inbox, "sent": mail.sent, "people": people })))
}

pub(super) async fn post_new(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Json(n): Json<crate::post::NewParcel>) -> ApiResult<crate::post::Parcel> {
    let me = sender(&who, Some(&n.client))?;
    // Un nome sbagliato non è una consegna: nessuno la ritirerebbe mai.
    let known: Vec<String> = s.post_names().into_iter().chain(s.portal.mail_names()).collect();
    if let Some(t) = n.to.iter().map(|t| t.trim()).find(|t| !t.is_empty() && !t.eq_ignore_ascii_case(&me) && !known.iter().any(|k| k.eq_ignore_ascii_case(t))) {
        return err(StatusCode::NOT_FOUND, lanusb_core::tr!(format!("«{t}» non c'è. Puoi mandare a: {}", known.join(", ")), format!("“{t}” does not exist. You can send to: {}", known.join(", "))));
    }
    s.post.create(&me, n).map(Json).map_err(|e| api_err(StatusCode::BAD_REQUEST, e))
}

pub(super) async fn post_put(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<PostQuery>, body: axum::body::Bytes) -> axum::response::Response {
    let me = match sender(&who, q.client.as_deref()) {
        Ok(m) => m,
        Err(e) => return e.into_response(),
    };
    let s2 = s.clone();
    match tokio::task::spawn_blocking(move || s2.post.put(&id, &me, q.offset, &body)).await {
        Ok(Ok(size)) => Json(serde_json::json!({ "size": size })).into_response(),
        Ok(Err(Ok(size))) => (StatusCode::CONFLICT, Json(serde_json::json!({ "error": "offset", "size": size }))).into_response(),
        Ok(Err(Err(e))) => api_err(StatusCode::BAD_REQUEST, e).into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub(super) async fn post_file(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<PostQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let file = sender(&who, q.client.as_deref()).ok().and_then(|me| s.post.open(&id, &me));
    match file {
        Some((path, name)) => crate::transfer::serve_file(&path, &name, None, &headers, true).await,
        None => api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("consegna non trovata", "delivery not found")).into_response(),
    }
}

pub(super) async fn post_done(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<PostQuery>) -> ApiResult<serde_json::Value> {
    let me = sender(&who, q.client.as_deref())?;
    Ok(Json(serde_json::json!({ "ok": s.post.received(&id, &me) })))
}

pub(super) async fn post_cancel(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(id): Path<String>, Query(q): Query<PostQuery>) -> ApiResult<serde_json::Value> {
    let me = sender(&who, q.client.as_deref())?;
    if s.post.cancel(&id, &me) {
        Ok(Json(serde_json::json!({ "ok": true })))
    } else {
        err(StatusCode::NOT_FOUND, lanusb_core::tr!("consegna non trovata", "delivery not found"))
    }
}
