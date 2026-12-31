//! Chiavette e dischi in AutoShare: file, miniature, ZIP, WebDAV, prova del
//! disco e rimozione sicura.

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct FilesQuery {
    #[serde(default)]
    client: Option<String>,
    /// Volume (partizione) del disco: 0 = il primo.
    #[serde(default)]
    vol: usize,
    /// Percorso nel volume, con `/`.
    #[serde(default)]
    path: String,
    /// Rinomina / sposta: nuovo percorso nel volume.
    #[serde(default)]
    to: Option<String>,
    /// Elimina anche una cartella piena.
    #[serde(default)]
    recursive: bool,
    /// Caricamento a blocchi: posizione del blocco nel file (dalla 0.3.9).
    #[serde(default)]
    offset: Option<u64>,
    /// Ultimo blocco: il file è completo.
    #[serde(default)]
    done: bool,
    /// Dimensione finale del file (per controllare subito lo spazio).
    #[serde(default)]
    size: Option<u64>,
    /// Data del file sul PC da cui arriva (secondi dal 1970).
    #[serde(default)]
    mtime: Option<u64>,
    /// Da aprire nel browser invece di scaricare (anteprima).
    #[serde(default)]
    inline: bool,
    /// Miniatura: 0 = subito, 1 = nitida, 2 = anteprima intera (negativi).
    #[serde(default)]
    level: u8,
    /// ZIP: più percorsi, uno per riga.
    #[serde(default)]
    paths: Option<String>,
}

impl Server {
    /// Prima di passare un disco a una postazione in USB fisico: dati in
    /// sospeso scritti e volumi smontati sul principale.
    pub(super) fn release_disk(&self, busid: &str) {
        if !self.cfg.gather_facts {
            return;
        }
        let info = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            g.devices.values().find(|e| e.info.busid == busid && e.kind == DeviceKind::Storage).map(|e| e.info.clone())
        };
        if let Some(info) = info {
            match crate::storage::eject(&crate::storage::Ident::host(&info), false) {
                Ok(done) => tracing::info!("{}: smontato prima del passaggio ({done})", info.description),
                Err(e) => tracing::warn!("{}: smontaggio prima del passaggio non riuscito: {e}", info.description),
            }
            self.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
        }
    }

    /// Disco `key` in AutoShare per la postazione `client`; `write`: per
    /// modificare (non in sola lettura). Restituisce dispositivo e sola lettura.
    /// Nome del dispositivo come lo vedono i client.
    pub(super) fn device_name(&self, key: &str) -> Option<String> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.to_string()))?;
        let n = e.settings.display_name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
        Some(crate::bluetooth::safe_name(&n)).filter(|n| !n.is_empty())
    }

    pub(super) fn disk(&self, key: &str, client: Option<&str>, write: bool) -> Result<(UsbDeviceInfo, bool), ApiErr> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        if e.kind != DeviceKind::Storage {
            return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è una chiavetta o un disco", e.info.description), format!("{} is not a USB drive or disk", e.info.description))));
        }
        if e.settings.mode != Mode::AutoShare {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il disco non è condiviso dal server", "the disk is not shared by the server")));
        }
        if !e.online {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il disco non è collegato al server", "the disk is not plugged into the server")));
        }
        if let Some(c) = client {
            if !self.may_use(&e.settings, c) {
                return Err(api_err(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questo disco"), format!("client {c} is not allowed for this disk"))).to_string()));
            }
        }
        if write && e.settings.read_only {
            return Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("disco in sola lettura (impostazione del server)", "read-only disk (setting of the server)")));
        }
        Ok((e.info.clone(), e.settings.read_only))
    }

    /// Volumi montati del disco (sul principale si montano se serve).
    fn disk_volumes(&self, key: &str, info: &UsbDeviceInfo) -> Vec<crate::storage::Volume> {
        if !self.cfg.gather_facts {
            return vec![crate::storage::mock_volume(&self.cfg.data_dir, &info.busid)];
        }
        if let Some((t, v)) = self.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key) {
            if t.elapsed() < Duration::from_secs(15) && v.iter().all(|v| v.mount.exists()) && !v.is_empty() {
                return v
                    .iter()
                    .cloned()
                    .map(|mut v| {
                        if let Some((total, free)) = crate::storage::space(&v.mount) {
                            (v.total, v.free) = (total, free);
                        }
                        v
                    })
                    .collect();
            }
        }
        let v = crate::storage::volumes(&crate::storage::Ident::host(info), true);
        self.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.to_string(), (std::time::Instant::now(), v.clone()));
        v
    }

    /// Percorso sul principale per `q.path` (o `rel`) nel volume `q.vol`.
    async fn disk_path(self: &Arc<Self>, key: &str, who: &Option<axum::Extension<AuthClient>>, q: &FilesQuery, write: bool, rel: Option<&str>, must_exist: bool) -> Result<(PathBuf, PathBuf), ApiErr> {
        let client = requester(who, q.client.as_deref());
        if write {
            self.may_write(client.as_deref())?;
        }
        let (info, _) = self.disk(key, client.as_deref(), write)?;
        let (me, key2) = (self.clone(), key.to_string());
        let vols = tokio::task::spawn_blocking(move || me.disk_volumes(&key2, &info)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let vol = vols.get(q.vol).ok_or_else(|| {
            api_err(
                StatusCode::SERVICE_UNAVAILABLE,
                lanusb_core::tr!("nessun volume leggibile sul disco (formato non riconosciuto dal server?)", "no readable volume on the disk (format not recognised by the server?)"),
            )
        })?;
        let p = crate::storage::resolve(&vol.mount, rel.unwrap_or(&q.path), must_exist).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("percorso non trovato", "path not found")))?;
        Ok((vol.mount.clone(), p))
    }
}

/// Come staccare e riattaccare il cavo (vedi [`crate::restart`]). Solo se
/// nessuno lo tiene in USB fisico: chi lo usa perderebbe il lavoro.
pub(super) async fn restart_device(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let by = requester(&who, q.client.as_deref());
    let _turn = ONE.try_lock().map_err(|_| api_err(StatusCode::CONFLICT, lanusb_core::tr!("un altro riavvio è già in corso", "another restart is already running")))?;
    let (info, kind, name) = {
        let now = s.now();
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.clone())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        if !e.online {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è collegato al server", "the device is not plugged into the server")));
        }
        if let Some(c) = by.as_deref() {
            if e.settings.mode == Mode::Disabled || !s.may_use(&e.settings, c) {
                return Err(api_err(StatusCode::FORBIDDEN, s.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!("questo client non può usare il dispositivo", "this client cannot use the device").to_string())));
            }
        }
        if let Some(h) = e.arbiter.snapshot(now).holder {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!(format!("lo sta usando {}: va prima rilasciato", h.client), format!("{} is using it: release it first", h.client))));
        }
        (e.info.clone(), e.kind, e.settings.display_name.clone().unwrap_or_else(|| e.info.description.clone()))
    };
    let (me, busid) = (s.clone(), info.busid.clone());
    let _ = tokio::task::spawn_blocking(move || me.disktest.free(&busid)).await;
    if !s.cfg.gather_facts {
        return Ok(Json(serde_json::json!({ "done": "mock" })));
    }
    let me = s.clone();
    let done = tokio::task::spawn_blocking(move || {
        let id = crate::storage::Ident::host(&info);
        if kind == DeviceKind::Storage {
            // Prima si scrivono i dati in sospeso: con file aperti ci si ferma.
            crate::storage::eject(&id, false)?;
        }
        // Non insieme ai comandi che condividono i dispositivi.
        let _turn = me.apply_turn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::restart::restart(&id)
    })
    .await
    .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    s.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    let by = by.unwrap_or_else(|| lanusb_core::tr!("operatore del server", "server operator").into());
    match done {
        Ok(d) => {
            tracing::info!("{name}: riavviato da {by}: {d}");
            Ok(Json(serde_json::json!({ "done": d })))
        }
        Err(e) => {
            tracing::warn!("{name}: riavvio chiesto da {by} non riuscito: {e}");
            Err(api_err(StatusCode::CONFLICT, e))
        }
    }
}

pub(super) async fn storage_info(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> ApiResult<crate::storage::StorageInfo> {
    let client = requester(&who, q.client.as_deref());
    let (info, read_only) = s.disk(&key, client.as_deref(), false)?;
    let me = s.clone();
    let volumes = tokio::task::spawn_blocking(move || me.disk_volumes(&key, &info)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(crate::storage::StorageInfo { volumes, read_only }))
}

#[derive(serde::Deserialize)]
pub(super) struct DiskTest {
    /// MB da provare; niente = tutto lo spazio libero.
    #[serde(default)]
    mb: Option<u64>,
}

pub(super) async fn disktest_get(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> ApiResult<crate::disktest::Status> {
    s.disk(&key, requester(&who, q.client.as_deref()).as_deref(), false)?;
    Ok(Json(s.disktest.status(&key)))
}

pub(super) async fn disktest_start(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>, Json(b): Json<DiskTest>) -> ApiResult<crate::disktest::Status> {
    let (info, _) = s.disk(&key, requester(&who, q.client.as_deref()).as_deref(), true)?;
    let (mount, _) = s.disk_path(&key, &who, &q, true, Some(""), true).await?;
    // Il server avviato da una chiavetta: riempirla lo fermerebbe.
    let system = std::fs::canonicalize(&s.cfg.data_dir).is_ok_and(|d| std::fs::canonicalize(&mount).is_ok_and(|m| d.starts_with(m)));
    if system {
        return err(StatusCode::CONFLICT, lanusb_core::tr!("su questo disco c'è il server stesso: non si può provare da qui", "the server itself runs from this disk: it cannot be tested from here"));
    }
    let mut plan = crate::disktest::Plan { mount, mb: b.mb, full: b.mb.is_none(), fake: None };
    if !s.cfg.gather_facts {
        plan.mb = Some(b.mb.unwrap_or(192).min(192));
        plan.fake = std::env::var("LANUSB_MOCK_DISK").ok().and_then(|v| v.parse().ok());
    }
    let me = s.clone();
    let key2 = key.clone();
    let r = tokio::task::spawn_blocking(move || me.disktest.start(&key2, &info.busid, plan)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    tracing::info!("prova del disco {key}: {}", r.as_ref().map_or_else(Clone::clone, |x| format!("{} MB", x.total)));
    r.map(Json).map_err(|e| api_err(StatusCode::CONFLICT, e))
}

pub(super) async fn disktest_stop(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> ApiResult<bool> {
    s.disk(&key, requester(&who, q.client.as_deref()).as_deref(), true)?;
    s.disktest.stop(&key);
    Ok(Json(true))
}

pub(super) async fn storage_list(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> ApiResult<crate::storage::Listing> {
    let (_, p) = s.disk_path(&key, &who, &q, false, None, true).await?;
    let entries = tokio::task::spawn_blocking(move || crate::storage::list(&p)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let entries = entries.map_err(|e| api_err(StatusCode::BAD_REQUEST, e.to_string()))?;
    let path = crate::storage::clean_rel(&q.path).unwrap_or_default().join("/");
    Ok(Json(crate::storage::Listing { path, entries }))
}

pub(super) async fn storage_get(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let p = match s.disk_path(&key, &who, &q, false, None, true).await {
        Ok((_, p)) => p,
        Err(e) => return e.into_response(),
    };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::transfer::serve_file(&p, &name, None, &headers, q.inline).await
}

/// Miniatura di una foto del disco (vedi [`crate::thumb`]).
pub(super) async fn storage_thumb(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> axum::response::Response {
    match s.disk_path(&key, &who, &q, false, None, true).await {
        Ok((_, p)) => crate::thumb::serve(p, q.level).await,
        Err(e) => e.into_response(),
    }
}

/// Più file o cartelle del disco in un unico ZIP, creato mentre si scarica.
pub(super) async fn storage_zip(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> axum::response::Response {
    let list: Vec<String> = q.paths.as_deref().unwrap_or(&q.path).lines().map(str::to_string).filter(|l| !l.trim().is_empty()).collect();
    let mut targets = Vec::new();
    for rel in list.iter().map(String::as_str).chain(list.is_empty().then_some("")) {
        match s.disk_path(&key, &who, &q, false, Some(rel), true).await {
            Ok(x) => targets.push(x),
            Err(e) => return e.into_response(),
        }
    }
    let name = match targets.as_slice() {
        [(root, p)] if p != root => format!("{}.zip", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into())),
        _ => format!("{}.zip", s.device_name(&key).unwrap_or_else(|| "disco".into())),
    };
    let r = tokio::task::spawn_blocking(move || {
        let mut entries = Vec::new();
        for (root, p) in &targets {
            // Ogni elemento entra con il suo nome (la cartella con quello che contiene).
            let base = p.parent().filter(|_| p != root).unwrap_or(root);
            crate::transfer::collect(base, p, &mut entries, 200_000)?;
        }
        Ok::<_, std::io::Error>(entries)
    })
    .await;
    match r {
        Ok(Ok(entries)) => {
            tracing::info!("ZIP di {} elementi dal disco {key}", entries.len());
            crate::transfer::zip_response(entries, &name)
        }
        Ok(Err(e)) => api_err(StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Quanto di un caricamento a blocchi è già arrivato (per riprenderlo).
pub(super) async fn storage_part(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    let (_, path) = s.disk_path(&key, &who, &q, true, None, false).await?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let have = tokio::fs::metadata(path.with_file_name(format!("{name}.lanusb-part"))).await.map(|m| m.len()).unwrap_or(0);
    Ok(Json(serde_json::json!({ "have": have })))
}

pub(super) async fn storage_put(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path(key): Path<String>,
    Query(q): Query<FilesQuery>,
    headers: axum::http::HeaderMap,
    body: axum::body::Body,
) -> ApiResult<crate::storage::Entry> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let (_, path) = s.disk_path(&key, &who, &q, true, None, false).await?;
    if path.is_dir() {
        return err(StatusCode::CONFLICT, lanusb_core::tr!("esiste già una cartella con questo nome", "a folder with this name already exists"));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Spazio: si controlla subito, se la dimensione è nota.
    let len: Option<u64> = q.size.or_else(|| headers.get(axum::http::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok())).map(|n| n.saturating_sub(q.offset.unwrap_or(0)));
    if let (Some(len), Some((_, free))) = (len, path.parent().and_then(crate::storage::space)) {
        if len > free {
            return err(StatusCode::INSUFFICIENT_STORAGE, lanusb_core::tr!(format!("spazio insufficiente sul disco: liberi {} MB", free >> 20), format!("not enough space on the disk: {} MB free", free >> 20)));
        }
    }
    let io = |e: std::io::Error| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    // Si scrive a parte e si rinomina alla fine: nessuno vede un file a metà.
    let part = path.with_file_name(format!("{name}.lanusb-part"));
    // A blocchi (dalla 0.3.9): il blocco va in coda a quello che c'è già,
    // che deve essere lungo esattamente `offset` (altrimenti si dice al
    // client da dove ripartire).
    let mut size = 0u64;
    let mut f = match q.offset {
        None | Some(0) => tokio::fs::File::create(&part).await.map_err(io)?,
        Some(off) => {
            let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
            if have != off {
                return Err((StatusCode::CONFLICT, Json(ApiError { error: lanusb_core::tr!(format!("il caricamento va ripreso da {have} byte"), format!("the upload must resume from byte {have}")) })));
            }
            size = have;
            tokio::fs::OpenOptions::new().append(true).open(&part).await.map_err(io)?
        }
    };
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let r = match chunk {
            Ok(c) => {
                size += c.len() as u64;
                f.write_all(&c).await.map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        };
        if let Err(e) = r {
            drop(f);
            let _ = tokio::fs::remove_file(&part).await;
            return err(StatusCode::BAD_REQUEST, e);
        }
    }
    if q.offset.is_some() && !q.done {
        // Blocco intermedio: il file resta a parte.
        f.flush().await.map_err(io)?;
        return Ok(Json(crate::storage::Entry { name, dir: false, size, modified: 0 }));
    }
    f.sync_all().await.map_err(io)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let modified = q.mtime.filter(|t| *t <= now + 86_400).unwrap_or(now);
    if q.mtime.is_some() {
        // Se il disco non lo permette pazienza: il file c'è.
        let _ = f.into_std().await.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(modified));
    } else {
        drop(f);
    }
    let was_good = super::watch::good(&path).await;
    let _ = tokio::fs::remove_file(&path).await;
    tokio::fs::rename(&part, &path).await.map_err(io)?;
    s.after_write(requester(&who, q.client.as_deref()).as_deref(), &path, was_good).await;
    Ok(Json(crate::storage::Entry { name, dir: false, size, modified }))
}

pub(super) async fn storage_delete(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<StatusCode, ApiErr> {
    let (root, p) = s.disk_path(&key, &who, &q, true, None, true).await?;
    if std::fs::canonicalize(&p).ok() == std::fs::canonicalize(&root).ok() {
        return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("non si può eliminare tutto il disco", "the whole disk cannot be deleted")));
    }
    let r = if p.is_dir() {
        if q.recursive {
            tokio::fs::remove_dir_all(&p).await
        } else {
            tokio::fs::remove_dir(&p).await.map_err(|e| {
                if p.read_dir().is_ok_and(|mut d| d.next().is_some()) {
                    std::io::Error::other(lanusb_core::tr!("la cartella non è vuota", "the folder is not empty"))
                } else {
                    e
                }
            })
        }
    } else {
        tokio::fs::remove_file(&p).await
    };
    r.map_err(|e| api_err(StatusCode::CONFLICT, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn storage_mkdir(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<StatusCode, ApiErr> {
    let (_, p) = s.disk_path(&key, &who, &q, true, None, false).await?;
    tokio::fs::create_dir(&p).await.map_err(|e| api_err(StatusCode::CONFLICT, e.to_string()))?;
    Ok(StatusCode::CREATED)
}

pub(super) async fn storage_rename(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<StatusCode, ApiErr> {
    let to = q.to.clone().ok_or_else(|| api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("nuovo nome mancante", "new name missing")))?;
    let (_, from) = s.disk_path(&key, &who, &q, true, None, true).await?;
    let (_, dest) = s.disk_path(&key, &who, &q, true, Some(&to), false).await?;
    if dest.exists() {
        return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("esiste già un elemento con questo nome", "an item with this name already exists")));
    }
    tokio::fs::rename(&from, &dest).await.map_err(|e| api_err(StatusCode::CONFLICT, e.to_string()))?;
    s.after_rename(requester(&who, q.client.as_deref()).as_deref(), &from.to_string_lossy(), &dest.to_string_lossy());
    Ok(StatusCode::NO_CONTENT)
}

/// Il percorso senza le `%XX` dell'indirizzo.
fn unescape(p: &str) -> String {
    let (b, mut out) = (p.as_bytes(), Vec::with_capacity(p.len()));
    let mut i = 0;
    while i < b.len() {
        match (b[i], p.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Divide `/api/v1/devices/K/dav/V/resto` in prefisso e `/resto`.
fn dav_split(path: &str) -> Option<(&str, &str)> {
    let i = path.find("/dav/")? + 5;
    let end = path[i..].find('/').map_or(path.len(), |j| i + j);
    Some((&path[..end], if end == path.len() { "/" } else { &path[end..] }))
}

/// AutoShare: il disco come cartella WebDAV, per collegarlo sulla
/// postazione come unità di rete. La postazione ci arriva dal proprio
/// LanUSB (`lanusb drive`), che aggiunge l'accesso: il volume si vede a
/// partire da `/`.
pub(super) async fn storage_dav(
    State(s): State<Arc<Server>>,
    who: Option<axum::Extension<AuthClient>>,
    Path(params): Path<HashMap<String, String>>,
    Query(q): Query<HashMap<String, String>>,
    mut req: axum::extract::Request,
) -> axum::response::Response {
    if !s.settings.services.webdav {
        return api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("unità di rete spente nelle impostazioni del server", "network drives are off in the server settings")).into_response();
    }
    let key = params.get("key").cloned().unwrap_or_default();
    let vol: usize = match params.get("vol").and_then(|v| v.parse().ok()) {
        Some(v) => v,
        None => return api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("volume sconosciuto", "unknown volume")).into_response(),
    };
    let client = requester(&who, q.get("client").map(String::as_str));
    let (info, read_only) = match s.disk(&key, client.as_deref(), false) {
        Ok(d) => d,
        Err(e) => return e.into_response(),
    };
    let (me, key2) = (s.clone(), key.clone());
    let vols = tokio::task::spawn_blocking(move || me.disk_volumes(&key2, &info)).await.unwrap_or_default();
    let Some(mount) = vols.get(vol).map(|v| v.mount.clone()) else {
        return api_err(StatusCode::SERVICE_UNAVAILABLE, lanusb_core::tr!("nessun volume leggibile sul disco", "no readable volume on the disk")).into_response();
    };
    // Il volume parte da `/`: così i percorsi delle risposte sono quelli
    // che vede la postazione.
    let Some(rest) = dav_split(req.uri().path()).map(|(_, r)| r.to_string()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    *req.uri_mut() = match rest.parse() {
        Ok(u) => u,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    if let Some(d) = req.headers().get("destination").and_then(|v| v.to_str().ok()) {
        let path = d.split_once("://").map_or(d, |(_, r)| r.find('/').map_or("/", |i| &r[i..]));
        let dest = dav_split(path).map_or(path, |(_, r)| r).to_string();
        if let Ok(v) = axum::http::HeaderValue::from_str(&dest) {
            req.headers_mut().insert("destination", v);
        }
    }
    let methods = if read_only { dav_server::DavMethodSet::WEBDAV_RO } else { dav_server::DavMethodSet::WEBDAV_RW };
    let dav = dav_server::DavHandler::builder()
        .filesystem(dav_server::localfs::LocalFs::new(&mount, true, false, cfg!(target_os = "macos")))
        .locksystem(dav_server::fakels::FakeLs::new())
        .methods(methods)
        .hide_symlinks(true)
        .build_handler();
    let write = !matches!(req.method().as_str(), "GET" | "HEAD" | "OPTIONS" | "PROPFIND" | "LOCK" | "UNLOCK");
    if write {
        if let Err(e) = s.may_write(client.as_deref()) {
            return e.into_response();
        }
    }
    let (method, moved) = (req.method().as_str().to_string(), req.headers().get("destination").and_then(|v| v.to_str().ok()).map(String::from));
    let here = req.uri().path().to_string();
    let plain = |p: &str| unescape(p).trim_start_matches('/').to_string();
    let was_good = method == "PUT" && super::watch::good(&mount.join(plain(&here))).await;
    let resp = dav.handle(req).await;
    if write && resp.status().is_success() {
        match (method.as_str(), moved) {
            ("PUT", _) => s.after_write(client.as_deref(), &mount.join(plain(&here)), was_good).await,
            ("MOVE", Some(to)) => s.after_rename(client.as_deref(), &plain(&here), &plain(&to)),
            _ => {}
        }
        s.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    }
    resp.map(axum::body::Body::new)
}

/// Rimozione sicura dal principale: dopo si può staccare il disco.
pub(super) async fn storage_eject(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<FilesQuery>) -> Result<Json<serde_json::Value>, ApiErr> {
    let client = requester(&who, q.client.as_deref());
    let (info, _) = s.disk(&key, client.as_deref(), false)?;
    s.volumes.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&key);
    let (me, busid) = (s.clone(), info.busid.clone());
    let _ = tokio::task::spawn_blocking(move || me.disktest.free(&busid)).await;
    if !s.cfg.gather_facts {
        return Ok(Json(serde_json::json!({ "done": "mock" })));
    }
    let done = tokio::task::spawn_blocking(move || crate::storage::eject(&crate::storage::Ident::host(&info), true))
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| api_err(StatusCode::CONFLICT, e))?;
    tracing::info!("rimozione sicura di {key} chiesta da {}: {done}", client.unwrap_or_default());
    Ok(Json(serde_json::json!({ "done": done })))
}

#[cfg(test)]
mod dav_tests {
    #[test]
    fn dav_paths_start_at_the_volume() {
        assert_eq!(super::dav_split("/api/v1/devices/1-6/dav/0"), Some(("/api/v1/devices/1-6/dav/0", "/")));
        assert_eq!(super::dav_split("/api/v1/devices/1-6/dav/0/Foto/a%20b.jpg"), Some(("/api/v1/devices/1-6/dav/0", "/Foto/a%20b.jpg")));
        assert_eq!(super::dav_split("/x"), None);
    }
}
