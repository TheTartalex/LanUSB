//! Cartelle di scambio con i programmi remoti e «Stampa immagini».

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct ExchangeQuery {
    client: Option<String>,
    /// Foto di una stampa: in una cartella a parte, così non coprono i file
    /// del client con lo stesso nome (dalla 0.4.4).
    #[serde(default)]
    batch: Option<String>,
    /// Caricamento a blocchi: posizione del blocco e misura del file intero.
    #[serde(default)]
    offset: Option<u64>,
    #[serde(default)]
    total: Option<u64>,
}

impl Server {
    fn exchange_dir(&self, who: &Option<axum::Extension<AuthClient>>, q: &ExchangeQuery) -> Result<PathBuf, (StatusCode, Json<ApiError>)> {
        let client = requester(who, q.client.as_deref())
            .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(ApiError { error: lanusb_core::tr!("nome client mancante", "client name missing").into() })))?;
        let fail = |e: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() }));
        let dir = crate::exchange::dir_for(&crate::exchange::root(&self.cfg.data_dir), &client).map_err(fail)?;
        match q.batch.as_deref() {
            None => Ok(dir),
            Some(b) if (8..=40).contains(&b.len()) && b.bytes().all(|c| c.is_ascii_alphanumeric()) => crate::exchange::batch_dir(&dir, b).map_err(fail),
            Some(_) => Err((StatusCode::BAD_REQUEST, Json(ApiError { error: "batch".into() }))),
        }
    }
}

#[derive(serde::Deserialize)]
pub(super) struct PrintWizardReq {
    /// File già caricato nella cartella di scambio del client.
    #[serde(default)]
    name: String,
    /// Più foto insieme (dalla 0.4.4).
    #[serde(default)]
    names: Vec<String>,
}

/// «Stampa con LanUSB»: la finestra «Stampa immagini» di Windows per una
/// foto della cartella di scambio, come programma remoto per quel client.
pub(super) async fn print_wizard(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<ExchangeQuery>, Json(r): Json<PrintWizardReq>) -> ApiResult<serde_json::Value> {
    if !cfg!(windows) && s.cfg.gather_facts {
        return err(StatusCode::NOT_IMPLEMENTED, lanusb_core::tr!("«Stampa immagini» è di Windows: il server non è un PC Windows", "\"Print Pictures\" is a Windows feature: the server is not a Windows PC"));
    }
    let client = requester(&who, q.client.as_deref()).unwrap_or_default();
    let dir = s.exchange_dir(&who, &q)?;
    let names = if r.names.is_empty() { vec![r.name] } else { r.names };
    let mut files = Vec::new();
    for n in &names {
        let f = exchange_file(&dir, n)?;
        if !f.is_file() {
            return err(StatusCode::NOT_FOUND, lanusb_core::tr!("file non trovato nella cartella di scambio", "file not found in the exchange folder"));
        }
        files.push(f.to_string_lossy().into_owned());
    }
    if q.batch.is_some() && files.iter().map(|f| f.len() + 3).sum::<usize>() > 20_000 {
        files = vec![dir.to_string_lossy().into_owned()];
    }
    let me = std::env::current_exe().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() })))?;
    // Senza console: lanusbw.exe accanto a lanusb.exe.
    let exe = Some(me.with_file_name("lanusbw.exe")).filter(|p| p.is_file()).unwrap_or(me);
    let app = RemoteAppConfig {
        name: lanusb_core::tr!("Stampa immagini", "Print Pictures").into(),
        exe: exe.to_string_lossy().into_owned(),
        args: std::iter::once("print-wizard".into()).chain(q.batch.is_some().then(|| "--clean".into())).chain(files).collect(),
        mode: lanusb_core::autoshare::remoteapp::RemoteAppMode::Hidden,
        allowed_clients: vec![client.clone()],
        ..RemoteAppConfig::default()
    };
    let id = format!("print-{}", &lanusb_core::identity::random_nonce()[..12]);
    tracing::info!("Stampa immagini di {} per {client}", if names.len() == 1 { names[0].clone() } else { format!("{} foto", names.len()) });
    {
        let mut w = s.print_watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        names.iter().for_each(|n| w.wizard_opened(n, &client));
    }
    s.adhoc_apps.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id.clone(), app);
    Ok(Json(serde_json::json!({ "id": id })))
}

fn exchange_file(dir: &std::path::Path, name: &str) -> Result<PathBuf, (StatusCode, Json<ApiError>)> {
    crate::exchange::safe_file_name(name)
        .map(|n| dir.join(n))
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(ApiError { error: lanusb_core::tr!("nome di file non valido", "invalid file name").into() })))
}

pub(super) async fn exchange_list(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<ExchangeQuery>) -> ApiResult<crate::exchange::Listing> {
    let dir = s.exchange_dir(&who, &q)?;
    let files = crate::exchange::list(&dir).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() })))?;
    Ok(Json(crate::exchange::Listing { path: dir.display().to_string(), files }))
}

pub(super) async fn exchange_get(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(name): Path<String>, Query(q): Query<ExchangeQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    match s.exchange_dir(&who, &q).and_then(|d| exchange_file(&d, &name)) {
        Ok(p) => crate::transfer::serve_file(&p, &name, Some("application/octet-stream"), &headers, false).await,
        Err(e) => e.into_response(),
    }
}

pub(super) async fn exchange_put(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path(name): Path<String>,
    Query(q): Query<ExchangeQuery>,
    body: axum::body::Body,
) -> ApiResult<crate::exchange::FileEntry> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let dir = s.exchange_dir(&who, &q)?;
    let path = exchange_file(&dir, &name)?;
    let io = |e: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() }));
    // Si scrive a parte e si rinomina alla fine: il programma non vede mai
    // un file a metà.
    let part = dir.join(format!(".{name}.part"));
    // A blocchi (dalla 0.4.4): i file grossi riprendono da dove erano.
    if let (Some(offset), Some(total)) = (q.offset, q.total) {
        return exchange_chunk(&part, &path, name, offset, total, body).await;
    }
    let written = async {
        let mut f = tokio::fs::File::create(&part).await.map_err(io)?;
        let mut stream = body.into_data_stream();
        let mut size = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| (StatusCode::BAD_REQUEST, Json(ApiError { error: e.to_string() })))?;
            size += chunk.len() as u64;
            if size > crate::exchange::MAX_UPLOAD as u64 {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, Json(ApiError { error: lanusb_core::tr!("file troppo grande (massimo 1 GB)", "file too large (1 GB at most)").into() })));
            }
            f.write_all(&chunk).await.map_err(io)?;
        }
        f.flush().await.map_err(io)?;
        drop(f);
        tokio::fs::rename(&part, &path).await.map_err(io)?;
        Ok(size)
    }
    .await;
    // Interrotto, troppo grande o disco pieno: niente file a metà.
    let size = written.inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })?;
    let modified = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    Ok(Json(crate::exchange::FileEntry { name, size, modified }))
}

/// Un blocco di un file: risponde con quanto è arrivato finora (409 e la
/// misura giusta se il blocco non è quello atteso).
async fn exchange_chunk(part: &std::path::Path, path: &std::path::Path, name: String, offset: u64, total: u64, body: axum::body::Body) -> ApiResult<crate::exchange::FileEntry> {
    use tokio::io::AsyncWriteExt;
    let io = |e: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: e.to_string() }));
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if total > crate::exchange::MAX_CHUNKED {
        return err(StatusCode::PAYLOAD_TOO_LARGE, lanusb_core::tr!("file troppo grande (massimo 8 GB)", "file too large (8 GB at most)"));
    }
    if crate::portal::free_space(part.parent().unwrap_or(part)).is_some_and(|f| f < total.saturating_sub(offset) + (256 << 20)) {
        return err(StatusCode::INSUFFICIENT_STORAGE, lanusb_core::tr!("spazio finito sul server", "server disk is full"));
    }
    let data = axum::body::to_bytes(body, crate::post::MAX_CHUNK).await.map_err(|e| (StatusCode::BAD_REQUEST, Json(ApiError { error: e.to_string() })))?;
    let have = if offset == 0 { 0 } else { tokio::fs::metadata(part).await.map(|m| m.len()).unwrap_or(0) };
    if have == offset && offset + data.len() as u64 <= total {
        let mut f = if offset == 0 { tokio::fs::File::create(part).await } else { tokio::fs::OpenOptions::new().append(true).open(part).await }.map_err(io)?;
        f.write_all(&data).await.map_err(io)?;
        f.flush().await.map_err(io)?;
        drop(f);
        let size = offset + data.len() as u64;
        if size == total {
            tokio::fs::rename(part, path).await.map_err(io)?;
        }
        return Ok(Json(crate::exchange::FileEntry { name, size, modified: now() }));
    }
    // Non è il blocco atteso: chi manda riparte da qui.
    Ok(Json(crate::exchange::FileEntry { name, size: have, modified: now() }))
}

pub(super) async fn exchange_delete(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(name): Path<String>, Query(q): Query<ExchangeQuery>) -> Result<StatusCode, (StatusCode, Json<ApiError>)> {
    let dir = s.exchange_dir(&who, &q)?;
    let path = exchange_file(&dir, &name)?;
    tokio::fs::remove_file(&path).await.map_err(|e| (StatusCode::NOT_FOUND, Json(ApiError { error: e.to_string() })))?;
    Ok(StatusCode::NO_CONTENT)
}
