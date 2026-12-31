//! Webcam, fotocamere e microfoni: dal vivo, comandi, scatti e registrazioni.

use super::*;

#[derive(serde::Deserialize, Default)]
pub(super) struct VideoQuery {
    #[serde(default)]
    client: Option<String>,
    /// Immagini al secondo massime per questa postazione (rete lenta).
    #[serde(default)]
    fps: Option<u32>,
    /// Codec che la postazione sa decodificare («hevc,h264»; vuoto = MJPEG).
    #[serde(default)]
    accept: Option<String>,
    /// Altezza massima utile (es. la webcam virtuale arriva a 2160).
    #[serde(default)]
    max_h: Option<u32>,
    /// Identifica questa visione per il riscontro.
    #[serde(default)]
    sid: Option<String>,
    /// adaptive=0: sempre il flusso originale.
    #[serde(default)]
    adaptive: Option<String>,
}

#[derive(serde::Deserialize)]
pub(super) struct FeedbackBody {
    sid: String,
    #[serde(flatten)]
    feedback: crate::video::Feedback,
}

impl Server {
    /// Si aggancia al flusso della webcam `key` (AutoShare, postazione ammessa).
    fn watch_camera(&self, key: &str, client: Option<&str>) -> Result<crate::video::Viewer, (StatusCode, Json<ApiError>)> {
        let fail = |c: StatusCode, m: String| (c, Json(ApiError { error: m }));
        // Finestra di un programma (chi chiede l'ha controllato `watch_blocking`).
        if crate::cast::is_key(key) {
            let feed = self.cast.feed(key).map_err(|e| fail(StatusCode::NOT_FOUND, e))?;
            return self.video.watch(&format!("cam:{key}"), || Ok(crate::video::Source::External(feed))).map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e));
        }
        // Fotocamera di un telefono (pagina web).
        if crate::portal::Portal::is_live_key(key) {
            let feed = self.portal.video_feed(key).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("il telefono non sta mandando la fotocamera", "the phone is not sending its camera").into()))?;
            return self.video.watch(&format!("cam:{key}"), || Ok(crate::video::Source::External(feed))).map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e));
        }
        // Fotocamera: il mirino dal vivo (gphoto2) fa da webcam, nello stesso
        // flusso della finestra «Foto e scatto».
        let still = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get(&DeviceKey(key.to_string())).is_some_and(|e| e.kind == DeviceKind::StillCamera);
        if still {
            let t = self.camera_target(key, client)?;
            return self.video.watch(&format!("ptp:{key}"), || Ok(crate::camera::live_source(&t))).map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e));
        }
        let (desc, busid, camera_id, video_mode) = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device").into()))?;
            if e.kind != DeviceKind::Webcam {
                return Err(fail(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è una webcam", e.info.description), format!("{} is not a webcam", e.info.description))));
            }
            if e.settings.mode != Mode::AutoShare {
                return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("la webcam non è condivisa dal server", "the webcam is not shared by the server").into()));
            }
            if !e.online {
                return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("la webcam non è collegata al server", "the webcam is not plugged into the server").into()));
            }
            if let Some(c) = client {
                if !self.may_use(&e.settings, c) {
                    return Err(fail(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questa webcam"), format!("client {c} is not allowed for this webcam"))).to_string()));
                }
            }
            (e.info.description.clone(), e.info.busid.clone(), e.settings.camera_id.clone(), e.settings.video_mode.clone())
        };
        let mock = !self.cfg.gather_facts;
        let hubs = self.video.clone();
        self.video
            .watch(&format!("cam:{key}"), || {
                // Luminosità, contrasto... scelti dalla finestra: la webcam li
                // dimentica quando si scollega.
                if !mock {
                    if let Some(node) = crate::video::camera_node(&busid, camera_id.as_deref()) {
                        crate::camctl::apply(&node, &self.cam_controls.get(key));
                    }
                }
                crate::video::camera_source(&desc, &busid, camera_id.as_deref(), mock, video_mode.as_deref(), hubs.note(&format!("cam:{key}"))).map(|c| {
                    hubs.set_tries(&format!("cam:{key}"), c.tries);
                    hubs.set_modes(&format!("cam:{key}"), c.modes, c.chosen);
                    c.source
                })
            })
            .map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e))
    }

    /// Si aggancia all'ingresso audio del dispositivo `key` (AutoShare,
    /// postazione ammessa).
    fn listen_audio(&self, key: &str, client: Option<&str>, format: lanusb_core::audio::AudioFormat) -> Result<crate::audio::Listener, (StatusCode, Json<ApiError>)> {
        let fail = |c: StatusCode, m: String| (c, Json(ApiError { error: m }));
        // Microfono di un telefono (pagina web).
        if crate::portal::Portal::is_live_key(key) {
            let (feed, rate) = self.portal.audio_feed(key).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("il telefono non sta mandando il microfono", "the phone is not sending its microphone").into()))?;
            return self.audio.listen(key, format, || Ok(crate::audio::Source::External { feed, rate })).map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e));
        }
        let (desc, busid, audio_id) = {
            let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device").into()))?;
            if !e.has_audio() {
                return Err(fail(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non ha un ingresso audio", e.info.description), format!("{} has no audio input", e.info.description))));
            }
            if e.settings.mode != Mode::AutoShare {
                return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è condiviso dal server (AutoShare)", "the device is not shared by the server (AutoShare)").into()));
            }
            if !e.online {
                return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("il dispositivo non è collegato al server", "the device is not plugged into the server").into()));
            }
            if let Some(c) = client {
                if !self.may_use(&e.settings, c) {
                    return Err(fail(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questo dispositivo"), format!("client {c} is not allowed for this device"))).to_string()));
                }
            }
            (e.info.description.clone(), e.info.busid.clone(), e.settings.audio_id.clone())
        };
        let mock = !self.cfg.gather_facts;
        self.audio.listen(key, format, || crate::audio::audio_source(&desc, &busid, audio_id.as_deref(), mock, &format)).map_err(|e| fail(StatusCode::SERVICE_UNAVAILABLE, e))
    }

    /// Ingressi audio attivi e quante postazioni ascoltano.
    pub fn audio_listeners(&self) -> Vec<(String, usize)> {
        self.audio.listeners()
    }

    /// Codec scelto nelle impostazioni della webcam.
    fn video_codec_setting(&self, key: &str) -> Option<lanusb_core::abr::VideoCodec> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices.get(&DeviceKey(key.to_string())).and_then(|e| e.settings.video_codec.as_deref().and_then(lanusb_core::abr::VideoCodec::parse))
    }

    /// Flussi video attivi e quante postazioni guardano.
    pub fn video_viewers(&self) -> Vec<(String, usize)> {
        self.video.viewers()
    }
}

impl Server {
    /// Fotocamera in AutoShare, con i controlli d'accesso.
    pub(super) fn camera_target(&self, key: &str, client: Option<&str>) -> Result<crate::camera::Target, (StatusCode, Json<ApiError>)> {
        let fail = |c: StatusCode, m: String| (c, Json(ApiError { error: m }));
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| fail(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device").into()))?;
        if e.kind != DeviceKind::StillCamera {
            return Err(fail(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è una fotocamera", e.info.description), format!("{} is not a camera", e.info.description))));
        }
        if e.settings.mode != Mode::AutoShare {
            return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("la fotocamera non è condivisa in AutoShare", "the camera is not shared with AutoShare").into()));
        }
        if !e.online {
            return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!("la fotocamera non è collegata al server", "the camera is not plugged into the server").into()));
        }
        if let Some(c) = client {
            if !self.may_use(&e.settings, c) {
                return Err(fail(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questa fotocamera"), format!("client {c} is not allowed for this camera"))).to_string()));
            }
        }
        // In USB fisico la fotocamera è sulla postazione, non sul server.
        if let Some(h) = e.arbiter.snapshot(self.now()).holder {
            return Err(fail(StatusCode::CONFLICT, lanusb_core::tr!(format!("la fotocamera è in USB fisico su {}", h.client), format!("the camera is in physical USB on {}", h.client))));
        }
        Ok(crate::camera::target(&e.info.busid))
    }
}

#[derive(serde::Deserialize, Default)]
pub(super) struct CameraQuery {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    path: String,
}

/// Prima di usare la fotocamera con gphoto2 la visione dal vivo deve
/// lasciarla: si ferma se nessuno guarda, altrimenti si spiega.
async fn camera_free(s: &Arc<Server>, key: &str) -> Result<(), (StatusCode, Json<ApiError>)> {
    s.video.free(&format!("ptp:{key}")).await.map_err(|n| {
        (StatusCode::CONFLICT, Json(ApiError { error: lanusb_core::tr!(format!("visione dal vivo aperta su {n} postazioni: chiudila e riprova"), format!("live view open on {n} workstations: close it and try again")) }))
    })
}

#[derive(serde::Deserialize, Default)]
pub(super) struct LiveQuery {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    fps: Option<u32>,
    /// Una sola immagine (o l'errore spiegato), per controllare.
    #[serde(default, deserialize_with = "flag")]
    once: bool,
}

pub(super) async fn camera_live(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<LiveQuery>) -> axum::response::Response {
    let t = match s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if !crate::camera::installed().await {
        return camera_fail(crate::camera::missing());
    }
    if s.tether.is_on(&key) {
        return camera_fail(lanusb_core::tr!("la fotocamera è in uso per lo scatto in studio", "the camera is in use for studio shooting").into());
    }
    let mut viewer = match s.video.watch(&format!("ptp:{key}"), || Ok(crate::camera::live_source(&t))) {
        Ok(v) => v,
        Err(e) => return camera_fail(e),
    };
    if !q.once {
        return mjpeg_response(viewer, q.fps);
    }
    match tokio::time::timeout(Duration::from_secs(18), viewer.next()).await {
        Ok(Some(f)) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg")], f.data).into_response(),
        _ => camera_fail(viewer.error().unwrap_or_else(|| lanusb_core::tr!("la fotocamera non manda la visione dal vivo", "the camera sends no live view").into())),
    }
}

pub(super) async fn camera_info(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>) -> ApiResult<crate::camera::CameraInfo> {
    let t = s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    if let Some(i) = s.tether.as_camera(&key) {
        return Ok(Json(i));
    }
    camera_free(&s, &key).await?;
    Ok(Json(crate::camera::info(&t).await))
}

/// Impostazioni di scatto (ISO, tempo, diaframma...).
pub(super) async fn camera_settings(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>) -> axum::response::Response {
    let t = match s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if let Err(e) = camera_free(&s, &key).await {
        return e.into_response();
    }
    match crate::camera::settings(&t).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => camera_fail(e),
    }
}

/// Cambia le impostazioni di scatto: `{"iso": "400", "shutterspeed": "1/250"}`.
pub(super) async fn camera_set_settings(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>, Json(changes): Json<std::collections::BTreeMap<String, String>>) -> axum::response::Response {
    let t = match s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if let Some(bad) = changes.keys().find(|k| !crate::camera::SETTINGS.contains(&k.as_str())) {
        return (StatusCode::BAD_REQUEST, Json(ApiError { error: format!("{}: {bad}", lanusb_core::tr!("impostazione sconosciuta", "unknown setting")) })).into_response();
    }
    if let Err(e) = camera_free(&s, &key).await {
        return e.into_response();
    }
    match crate::camera::set_settings(&t, &changes).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => camera_fail(e),
    }
}

fn camera_fail(e: String) -> axum::response::Response {
    (StatusCode::SERVICE_UNAVAILABLE, Json(ApiError { error: e })).into_response()
}

pub(super) fn attachment(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect();
    format!("attachment; filename=\"{safe}\"")
}

pub(super) async fn camera_file(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let t = match s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if let Some(p) = s.tether.here(&key, &q.path) {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return crate::transfer::serve_file(&p, &name, None, &headers, false).await;
    }
    if let Err(e) = camera_free(&s, &key).await {
        return e.into_response();
    }
    match crate::camera::file(&t, &q.path).await {
        Ok((body, name)) => ([(axum::http::header::CONTENT_TYPE, crate::camera::mime_for(&name).to_string()), (axum::http::header::CONTENT_DISPOSITION, attachment(&name))], body).into_response(),
        Err(e) => camera_fail(e),
    }
}

pub(super) async fn camera_capture(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let t = match s.camera_target(&key, client.as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if let Err(e) = camera_free(&s, &key).await {
        return e.into_response();
    }
    match crate::camera::capture(&t).await {
        Ok((bytes, name)) => {
            s.tether.push(&key, &name, &bytes);
            tracing::info!("fotocamera {key}: scatto per {} ({name}, {} byte)", client.as_deref().unwrap_or("?"), bytes.len());
            ([(axum::http::header::CONTENT_TYPE, crate::camera::mime_for(&name).to_string()), (axum::http::header::CONTENT_DISPOSITION, attachment(&name))], bytes).into_response()
        }
        Err(e) => camera_fail(e),
    }
}

#[derive(serde::Deserialize, Default)]
pub(super) struct StudioQuery {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    wait: u64,
    /// Sessione nuova, senza le foto di prima.
    #[serde(default, deserialize_with = "flag")]
    fresh: bool,
    /// Miniatura (1) o foto intera anche dai negativi digitali (2).
    thumb: Option<u8>,
}

/// Scatto in studio (dalla 0.4.4): comincia, segue, smette.
pub(super) async fn studio_start(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<StudioQuery>) -> ApiResult<crate::tether::Page> {
    let client = requester(&who, q.client.as_deref());
    let t = s.camera_target(&key, client.as_deref())?;
    if !crate::camera::installed().await {
        return err(StatusCode::SERVICE_UNAVAILABLE, crate::camera::missing());
    }
    camera_free(&s, &key).await?;
    let was = s.tether.is_on(&key);
    let busid = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get(&DeviceKey(key.clone())).map(|e| e.info.busid.clone()).unwrap_or_default();
    s.tether.start(&key, &busid, t, q.fresh).map_err(|e| api_err(StatusCode::CONFLICT, e))?;
    if !was {
        tracing::info!("fotocamera {key}: scatto in studio aperto da {}", client.as_deref().unwrap_or("?"));
    }
    Ok(Json(s.tether.page(&key, 0, Duration::ZERO).await))
}

pub(super) async fn studio_page(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<StudioQuery>) -> ApiResult<crate::tether::Page> {
    s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    Ok(Json(s.tether.page(&key, q.rev, Duration::from_secs(q.wait.min(25))).await))
}

pub(super) async fn studio_stop(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<StudioQuery>) -> ApiResult<bool> {
    s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    s.tether.stop(&key);
    Ok(Json(true))
}

pub(super) async fn studio_file(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, name)): Path<(String, String)>, Query(q): Query<StudioQuery>, headers: axum::http::HeaderMap) -> Result<axum::response::Response, ApiErr> {
    s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    let p = s.tether.file(&key, &name).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("foto non trovata", "photo not found")))?;
    Ok(match q.thumb {
        Some(l) => crate::thumb::serve(p, l).await,
        None => crate::transfer::serve_file(&p, &name, None, &headers, true).await,
    })
}

/// Sceglie una foto, o toglie la scelta (`true`/`false`).
pub(super) async fn studio_pick(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, name)): Path<(String, String)>, Query(q): Query<StudioQuery>, Json(on): Json<bool>) -> ApiResult<bool> {
    s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    Ok(Json(s.tether.pick(&key, &name, on)))
}

pub(super) async fn studio_remove(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, name)): Path<(String, String)>, Query(q): Query<StudioQuery>) -> ApiResult<bool> {
    s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref())?;
    Ok(Json(s.tether.remove(&key, &name)))
}

pub(super) async fn camera_preview(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<CameraQuery>) -> axum::response::Response {
    let t = match s.camera_target(&key, requester(&who, q.client.as_deref()).as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if let Err(e) = camera_free(&s, &key).await {
        return e.into_response();
    }
    match crate::camera::preview(&t).await {
        Ok(jpeg) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg"), (axum::http::header::CACHE_CONTROL, "no-store")], jpeg).into_response(),
        Err(e) => camera_fail(e),
    }
}

/// La ricerca della videocamera lancia ffmpeg: fuori dal thread delle richieste.
async fn watch_blocking(s: &Arc<Server>, key: &str, who: &Option<axum::Extension<AuthClient>>, client: Option<String>) -> Result<crate::video::Viewer, (StatusCode, Json<ApiError>)> {
    // Le finestre dei programmi sono solo per i telefoni autorizzati.
    if crate::cast::is_key(key) && !who.as_ref().is_some_and(|w| s.portal.is_phone(&w.0.id)) {
        return Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("i programmi si guardano solo dai telefoni autorizzati", "programs can only be watched from authorised phones")));
    }
    let (s, key) = (s.clone(), key.to_string());
    tokio::task::spawn_blocking(move || s.watch_camera(&key, client.as_deref()))
        .await
        .unwrap_or_else(|e| Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: lanusb_core::tr!(format!("errore interno: {e}"), format!("internal error: {e}")) }))))
}

pub(super) async fn video_stream(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<VideoQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    // Dallo stesso PC (127.0.0.1 col nome del server): niente rete da
    // risparmiare, si manda l'originale senza ricodificare. La finestra (che
    // ha un `sid`) può comunque scegliere una qualità più bassa.
    let same_pc = addr.ip().is_loopback() && client.as_deref().is_none_or(|c| c.eq_ignore_ascii_case(&s.cfg.name));
    let viewer = match watch_blocking(&s, &key, &who, client.clone()).await {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    let adaptive = !matches!(q.adaptive.as_deref(), Some("0" | "false" | "no"));
    // La fotocamera (mirino dal vivo) resta com'è.
    let still = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get(&DeviceKey(key.clone())).is_some_and(|e| e.kind == DeviceKind::StillCamera);
    if still || !adaptive || (same_pc && q.sid.is_none()) {
        return mjpeg_response(viewer, q.fps);
    }
    let (accept, accept_sw) = q.accept.as_deref().map(lanusb_core::abr::VideoCodec::parse_accept).unwrap_or_default();
    let opts = crate::video::SendOpts {
        accept: if same_pc { Vec::new() } else { accept },
        accept_sw: if same_pc { Vec::new() } else { accept_sw },
        wanted: if same_pc { None } else { s.video_codec_setting(&key) },
        home: same_pc,
        max_height: q.max_h.filter(|h| *h > 0),
        max_fps: q.fps.filter(|f| *f > 0),
        sid: q.sid.map(|sid| format!("{}|{sid}", client.as_deref().unwrap_or(""))),
        adaptive,
        client: client.unwrap_or_else(|| "?".into()),
    };
    let rx = crate::video::adaptive_stream(s.video.clone(), format!("cam:{key}"), viewer, opts);
    let stream = futures_util::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|b| (Ok::<_, std::convert::Infallible>(b), rx)) });
    (
        [
            (axum::http::header::CONTENT_TYPE, format!("multipart/x-mixed-replace; boundary={}", crate::video::BOUNDARY)),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

#[derive(serde::Deserialize, Default)]
pub(super) struct AudioQuery {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    rate: Option<u32>,
    #[serde(default)]
    channels: Option<u16>,
    #[serde(default)]
    bits: Option<u16>,
    /// «pcm»: solo i campioni, senza intestazione WAV.
    #[serde(default)]
    format: Option<String>,
}

/// L'ingresso audio come WAV senza fine (lo aprono OBS, VLC, ffmpeg e i
/// browser); con `format=pcm` solo i campioni (microfono virtuale).
pub(super) async fn audio_stream(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<AudioQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let format = lanusb_core::audio::AudioFormat::from_query(q.rate, q.channels, q.bits);
    let listener = {
        let (s, key) = (s.clone(), key.clone());
        match tokio::task::spawn_blocking(move || s.listen_audio(&key, client.as_deref(), format)).await {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => return e.into_response(),
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(ApiError { error: lanusb_core::tr!(format!("errore interno: {e}"), format!("internal error: {e}")) })).into_response(),
        }
    };
    let raw = q.format.as_deref() == Some("pcm");
    let header = (!raw).then(|| bytes::Bytes::copy_from_slice(&format.wav_header()));
    let stream = futures_util::stream::unfold((listener, header), |(mut l, header)| async move {
        if let Some(h) = header {
            return Some((Ok::<_, std::convert::Infallible>(h), (l, None)));
        }
        l.next().await.map(|b| (Ok(b), (l, None)))
    });
    (
        [
            (axum::http::header::CONTENT_TYPE, if raw { format!("audio/L{};rate={};channels={}", format.bits, format.rate, format.channels) } else { "audio/wav".to_string() }),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
            (axum::http::HeaderName::from_static("x-lanusb-audio"), format!("rate={};channels={};bits={}", format.rate, format.channels, format.bits)),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

/// Ingresso scelto, ingressi del server e chi ascolta (per le impostazioni).
pub(super) async fn audio_info(State(s): State<Arc<Server>>, Path(key): Path<String>) -> Json<serde_json::Value> {
    let listeners = s.audio.listeners().into_iter().find(|(k, _)| *k == key).map(|x| x.1).unwrap_or(0);
    let error = s.audio.error(&key);
    let (audio_id, pro) = {
        let g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices.get(&DeviceKey(key.clone())).map(|e| (e.settings.audio_id.clone(), lanusb_core::audio::is_pro_interface(&e.info))).unwrap_or_default()
    };
    let inputs = tokio::task::spawn_blocking(crate::audio::system_inputs).await.unwrap_or_default();
    Json(serde_json::json!({
        "audio_id": audio_id,
        "inputs": inputs,
        "listeners": listeners,
        "error": error,
        "pro_interface": pro,
        "format": lanusb_core::audio::AudioFormat::default(),
        "ffmpeg": crate::video::find_ffmpeg().is_some(),
    }))
}

/// Riscontro della postazione: quante immagini riesce a mostrare.
pub(super) async fn video_feedback(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Query(q): Query<VideoQuery>, Json(b): Json<FeedbackBody>) -> StatusCode {
    let client = requester(&who, q.client.as_deref());
    s.video.feedback(&format!("{}|{}", client.as_deref().unwrap_or(""), b.sid), b.feedback);
    StatusCode::NO_CONTENT
}

/// Modalità della webcam e codificatori del server (per le impostazioni).
pub(super) async fn video_modes(State(s): State<Arc<Server>>, Path(key): Path<String>) -> Json<serde_json::Value> {
    let (modes, chosen) = s.video.modes(&format!("cam:{key}")).unwrap_or_default();
    Json(serde_json::json!({
        "modes": modes,
        "chosen": chosen,
        "encoders": s.video.encoders(),
        "ffmpeg": crate::video::find_ffmpeg().is_some(),
    }))
}

impl Server {
    /// Webcam del server per regolazioni e registrazioni: deve esserci, in
    /// AutoShare, collegata e ammessa per `client`. Restituisce nome, porta
    /// e videocamera scelta.
    fn webcam_target(&self, key: &str, client: Option<&str>) -> Result<(String, String, Option<String>), ApiErr> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = g.devices.get(&DeviceKey(key.to_string())).ok_or_else(|| api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")))?;
        if !matches!(e.kind, DeviceKind::Webcam | DeviceKind::StillCamera) {
            return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!(format!("{} non è una webcam", e.info.description), format!("{} is not a webcam", e.info.description))));
        }
        if e.settings.mode != Mode::AutoShare || !e.online {
            return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("la webcam non è condivisa dal server o non è collegata", "the webcam is not shared by the server or not plugged in")));
        }
        if let Some(c) = client {
            if !self.may_use(&e.settings, c) {
                return Err(api_err(StatusCode::FORBIDDEN, self.closed_text(&e.settings).unwrap_or_else(|| lanusb_core::tr!(format!("il client {c} non è ammesso per questa webcam"), format!("client {c} is not allowed for this webcam"))).to_string()));
            }
        }
        let name = e.settings.display_name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| e.info.description.clone());
        Ok((name, e.info.busid.clone(), e.settings.camera_id.clone()))
    }

    fn controls_view(&self, key: &str, client: Option<&str>) -> Result<serde_json::Value, ApiErr> {
        let (_, busid, camera_id) = self.webcam_target(key, client)?;
        let (modes, chosen) = self.video.modes(&format!("cam:{key}")).unwrap_or_default();
        let video_mode = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.get(&DeviceKey(key.to_string())).and_then(|e| e.settings.video_mode.clone());
        let node = if self.cfg.gather_facts { crate::video::camera_node(&busid, camera_id.as_deref()) } else { None };
        let (controls, error) = match node.as_deref().map(crate::camctl::list) {
            Some(Ok(c)) => (c, None),
            Some(Err(e)) => (Vec::new(), Some(e)),
            None => (Vec::new(), None),
        };
        Ok(serde_json::json!({
            "supported": !controls.is_empty(),
            "controls": controls,
            "error": error,
            "modes": modes,
            "chosen": chosen,
            "video_mode": video_mode,
        }))
    }
}

/// Regolazioni della webcam (luminosità, contrasto...) e modalità.
pub(super) async fn video_controls(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<VideoQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    match tokio::task::spawn_blocking(move || s.controls_view(&key, client.as_deref())).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => e.into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct ControlBody {
    #[serde(default)]
    id: Option<u32>,
    #[serde(default)]
    value: Option<i32>,
    /// Tutte ai valori della webcam.
    #[serde(default)]
    reset: bool,
}

pub(super) async fn video_set_control(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<VideoQuery>, Json(b): Json<ControlBody>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let r = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, ApiErr> {
        let (name, busid, camera_id) = s.webcam_target(&key, client.as_deref())?;
        let node = crate::video::camera_node(&busid, camera_id.as_deref()).ok_or_else(|| api_err(StatusCode::CONFLICT, lanusb_core::tr!("la webcam non si trova sul server", "the webcam is not found on the server")))?;
        if b.reset {
            for c in crate::camctl::list(&node).map_err(|e| api_err(StatusCode::SERVICE_UNAVAILABLE, e))? {
                let _ = crate::camctl::set(&node, c.id, c.default);
            }
            s.cam_controls.clear(&key);
            tracing::info!("webcam {name}: regolazioni ai valori della webcam ({})", client.as_deref().unwrap_or("server"));
        } else if let (Some(id), Some(value)) = (b.id, b.value) {
            crate::camctl::set(&node, id, value).map_err(|e| api_err(StatusCode::BAD_REQUEST, e))?;
            s.cam_controls.put(&key, id, value);
        }
        s.controls_view(&key, client.as_deref())
    })
    .await;
    match r {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => e.into_response(),
        Err(e) => api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct ModeBody {
    /// «1920x1080», «3840x2160@30», «max_fps» o vuoto (automatica).
    #[serde(default)]
    mode: Option<String>,
}

/// Modalità della webcam scelta dalla finestra «Guarda live»: si salva e la
/// cattura riparte (chi guarda si ricollega da solo).
pub(super) async fn video_set_mode(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<VideoQuery>, Json(b): Json<ModeBody>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let (name, _, _) = match s.webcam_target(&key, client.as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    if s.recordings.list(&key, None).iter().any(|r| r.recording) {
        return api_err(StatusCode::CONFLICT, lanusb_core::tr!("c'è una registrazione in corso: fermala prima di cambiare modalità", "a recording is running: stop it before changing mode")).into_response();
    }
    let mode = b.mode.map(|m| m.trim().to_string()).filter(|m| !m.is_empty());
    {
        let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let inner = &mut *g;
        let Some(e) = inner.devices.get_mut(&DeviceKey(key.clone())) else {
            return api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("dispositivo sconosciuto", "unknown device")).into_response();
        };
        let new = DeviceSettings { video_mode: mode.clone(), ..e.settings.clone() };
        if let Err(io) = inner.store.set(DeviceKey(key.clone()), new.clone()) {
            return api_err(StatusCode::INTERNAL_SERVER_ERROR, lanusb_core::tr!(format!("salvataggio non riuscito: {io}"), format!("saving failed: {io}"))).into_response();
        }
        e.settings = new;
    }
    tracing::info!("webcam {name}: modalità {} scelta da {}", mode.as_deref().unwrap_or("automatica"), client.as_deref().unwrap_or("server"));
    s.video.restart(&format!("cam:{key}"));
    StatusCode::NO_CONTENT.into_response()
}

#[derive(serde::Deserialize, Default)]
pub(super) struct RecQuery {
    #[serde(default)]
    client: Option<String>,
    /// Time-lapse: un'immagine ogni tot secondi.
    #[serde(default)]
    every: Option<f32>,
    /// Si ferma da sola dopo tanti minuti.
    #[serde(default)]
    minutes: Option<u32>,
    /// Solo quando qualcosa si muove: sensibilità da 1 a 3.
    #[serde(default)]
    motion: Option<u8>,
}

pub(super) async fn recordings_list(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<RecQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let dir = s.recordings.target();
    let free = tokio::task::spawn_blocking(move || crate::storage::space(&dir).or_else(|| dir.parent().and_then(crate::storage::space))).await.ok().flatten();
    let home = admin_only(&addr, &who).is_ok();
    let list: Vec<_> = s.recordings.list(&key, client.as_deref()).into_iter().map(|r| r.shown(home)).collect();
    Json(serde_json::json!({ "recordings": list, "free": free.map(|f| f.1), "max_days": if s.recordings.list(&key, None).iter().all(|r| r.folder.is_some()) { 0 } else { crate::record::MAX_AGE_DAYS }, "max_used": crate::record::MAX_USED_PERCENT })).into_response()
}

/// Cartella delle registrazioni: la sceglie solo il PC server.
pub(super) async fn rec_folder_get(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    Ok(Json(serde_json::json!({ "folder": s.recordings.chosen(), "default": s.recordings.dir() })))
}

#[derive(serde::Deserialize)]
pub(super) struct RecFolder {
    #[serde(default)]
    folder: String,
}

pub(super) async fn rec_folder_put(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(b): Json<RecFolder>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    let r = s.recordings.clone();
    tokio::task::spawn_blocking(move || r.choose(&b.folder)).await.map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?.map_err(|e| api_err(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(serde_json::json!({ "folder": s.recordings.chosen(), "default": s.recordings.dir() })))
}

pub(super) async fn recording_start(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<RecQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let (name, _, _) = match s.webcam_target(&key, client.as_deref()) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    let Some(exe) = crate::video::find_ffmpeg() else {
        return api_err(StatusCode::SERVICE_UNAVAILABLE, lanusb_core::tr!("ffmpeg manca sul server", "ffmpeg is missing on the server")).into_response();
    };
    let viewer = match watch_blocking(&s, &key, &who, client.clone()).await {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    // Un avviso al minuto basta, anche se il movimento va e viene.
    let (s2, k2, n2, c2, last) = (s.clone(), key.clone(), name.clone(), client.clone().unwrap_or_default(), Mutex::new(None::<std::time::Instant>));
    let on_move = move || {
        let mut l = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if l.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            *l = Some(std::time::Instant::now());
            s2.events.push(&k2, &n2, crate::events::EventKind::Motion { client: c2.clone() });
        }
    };
    match s.recordings.start((&key, &name, client.as_deref().unwrap_or("")), viewer, &exe, crate::record::Plan::new(q.every, q.minutes).with_motion(q.motion), on_move) {
        Ok(v) => Json(v.shown(admin_only(&addr, &who).is_ok())).into_response(),
        Err(e) => api_err(StatusCode::CONFLICT, e).into_response(),
    }
}

pub(super) async fn recording_stop(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Path((key, id)): Path<(String, String)>, Query(q): Query<RecQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    match s.recordings.stop(&key, &id, client.as_deref()).await {
        Some(v) => Json(v.shown(admin_only(&addr, &who).is_ok())).into_response(),
        None => api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("registrazione sconosciuta", "unknown recording")).into_response(),
    }
}

pub(super) async fn recording_file(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, id)): Path<(String, String)>, Query(q): Query<RecQuery>, headers: axum::http::HeaderMap) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    match s.recordings.file(&key, &id, client.as_deref()) {
        Some((path, name)) => crate::transfer::serve_file(&path, &name, Some("video/x-matroska"), &headers, false).await,
        None => api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("registrazione sconosciuta o ancora in corso", "unknown recording or still running")).into_response(),
    }
}

pub(super) async fn recording_delete(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path((key, id)): Path<(String, String)>, Query(q): Query<RecQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    if s.recordings.delete(&key, &id, client.as_deref()).await {
        StatusCode::NO_CONTENT.into_response()
    } else {
        api_err(StatusCode::NOT_FOUND, lanusb_core::tr!("registrazione sconosciuta", "unknown recording")).into_response()
    }
}

/// Le immagini di chi guarda, come flusso MJPEG (anche nel browser).
fn mjpeg_response(viewer: crate::video::Viewer, fps: Option<u32>) -> axum::response::Response {
    let min_gap = fps.filter(|f| *f > 0).map(|f| Duration::from_millis(1000 / f.min(120) as u64));
    let stream = futures_util::stream::unfold((viewer, None::<std::time::Instant>), move |(mut v, mut last)| async move {
        loop {
            let frame = v.next().await?;
            if let (Some(gap), Some(t)) = (min_gap, last) {
                if t.elapsed() < gap {
                    continue;
                }
            }
            last = Some(std::time::Instant::now());
            return Some((Ok::<_, std::convert::Infallible>(crate::video::multipart_part(&frame.data)), (v, last)));
        }
    });
    (
        [
            (axum::http::header::CONTENT_TYPE, format!("multipart/x-mixed-replace; boundary={}", crate::video::BOUNDARY)),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

pub(super) async fn video_snapshot(State(s): State<Arc<Server>>, who: Option<axum::Extension<AuthClient>>, Path(key): Path<String>, Query(q): Query<VideoQuery>) -> axum::response::Response {
    let client = requester(&who, q.client.as_deref());
    let mut viewer = match watch_blocking(&s, &key, &who, client.clone()).await {
        Ok(v) => v,
        Err(e) => return e.into_response(),
    };
    match tokio::time::timeout(Duration::from_secs(18), viewer.next()).await {
        Ok(Some(f)) => ([(axum::http::header::CONTENT_TYPE, "image/jpeg")], f.data).into_response(),
        _ => {
            let msg = viewer.error().unwrap_or_else(|| lanusb_core::tr!("nessuna immagine dalla webcam", "no image from the webcam").into());
            (StatusCode::SERVICE_UNAVAILABLE, Json(ApiError { error: msg })).into_response()
        }
    }
}
