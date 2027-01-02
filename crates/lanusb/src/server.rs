//! Servizio server: tiene lo stato dei dispositivi, applica le regole di
//! passaggio, esegue i comandi USB/IP e risponde alle postazioni via HTTP.
//!
//! Struttura:
//! * un thread "riconciliatore" (comandi di sistema bloccanti: usbipd,
//!   usbip, spooler) che ogni 500 ms valuta le regole e ogni 2 s rilegge i
//!   dispositivi;
//! * le API HTTP (axum) che leggono/modificano lo stato in memoria, un file
//!   per argomento in `server/`.
//!
//! Nessun comando di sistema viene eseguito tenendo il lucchetto dello stato.

use axum::extract::{ConnectInfo, Path, Query, State};
use axum::response::IntoResponse;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use lanusb_core::api::*;
use lanusb_core::arbiter::{Action, Arbiter, PollStatus, RequestId, RequestOutcome, SessionId};
use lanusb_core::backend::HostBackend;
use lanusb_core::classify::{classify, kind_of};
use lanusb_core::special::{detect as detect_special, effective_policy, effective_usage, Special, Usage};
use lanusb_core::model::{DeviceKey, DeviceKind, Mode, UsbDeviceInfo};
use lanusb_core::recognize::{self, DeviceProfile, HostFacts};
use lanusb_core::software::{self, CatalogMatch};
use lanusb_core::settings::{DeviceSettings, SettingsStore};
use lanusb_core::shortcuts::{self, RemoteAppOffer};
use lanusb_core::apphost::{self, LaunchOutcome};
use lanusb_core::autoshare::remoteapp::RemoteAppConfig;
use lanusb_core::spooler::PrintSpooler;
use lanusb_core::time::{Clock, Dur, Millis};
use lanusb_core::USBIP_PORT;
use lanusb_core::identity::{self, ClientRecord, ClientRegistry, ClientStatus, Identity, PairOutcome};
use lanusb_core::autoshare::jobs::JobId;
use crate::discovery::proto::*;
use crate::jobs::JobView;
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct ServerConfig {
    pub name: String,
    pub data_dir: PathBuf,
    pub backend: Arc<dyn HostBackend>,
    pub spooler: Arc<dyn PrintSpooler>,
    /// Il backend lascia il dispositivo usabile sul server finché nessuno
    /// si collega (usbipd-win sì, Linux no: il driver usbip-host lo prende).
    pub share_keeps_local_access: bool,
    pub tick: Duration,
    pub refresh: Duration,
    /// Legge dal sistema driver, code di stampa, scanner e programmi
    /// installati per il riconoscimento (falso nei test e con il mock).
    pub gather_facts: bool,
    /// Controlla e installa gli aggiornamenti da GitHub (falso nei test).
    pub updates: bool,
    /// Le App remote si aprono tramite l'agente nella sessione dell'utente
    /// (Windows: il servizio gira come SYSTEM, senza schermo).
    pub launch_via_agent: bool,
    /// Le richieste dallo stesso PC (agente, riga di comando locale) non
    /// devono presentarsi: chi è davanti al principale è già fidato.
    pub trust_loopback: bool,
    /// Porta UDP su cui rispondere alla ricerca in rete (None = spenta).
    pub discovery_port: Option<u16>,
    /// AutoShare: scanner (WIA/SANE) e stampa (spooler/CUPS).
    pub scanner: Arc<dyn lanusb_core::autoshare::scan::ScanBackend>,
    pub print_sink: Arc<dyn lanusb_core::autoshare::print::PrintSink>,
}

/// Dati del sistema per il riconoscimento, aggiornati ogni pochi minuti.
#[derive(Default)]
struct Facts {
    host: HostFacts,
    installed: Vec<CatalogMatch>,
    at: Option<std::time::Instant>,
    /// Quando è finita l'ultima ricerca (anche di un avvio precedente).
    searched_at: Option<std::time::SystemTime>,
    /// Ricerca dei programmi in corso (in un thread a parte).
    searching: bool,
    /// Ricerca chiesta dall'utente («Cerca di nuovo»).
    rescan: bool,
    /// Ultimo profilo visto con il dispositivo in mano al PC (quando è
    /// condiviso i driver locali non si vedono).
    last_local: HashMap<DeviceKey, DeviceProfile>,
}

struct DeviceEntry {
    info: UsbDeviceInfo,
    kind: DeviceKind,
    kind_reason: String,
    settings: DeviceSettings,
    arbiter: Arbiter,
    online: bool,
    /// Da quando è scollegato.
    gone: Millis,
    /// Gaming o maker (vedi [`lanusb_core::special`]).
    special: Option<Special>,
    /// Questo server sa darlo in USB fisico (non su Mac).
    physical: bool,
}

impl DeviceEntry {
    fn functions(&self) -> Vec<lanusb_core::model::Function> {
        lanusb_core::classify::functions(&self.info, self.kind)
    }
    /// Scanner o multifunzione con lo scanner.
    fn can_scan(&self) -> bool {
        self.kind == DeviceKind::Scanner || self.functions().contains(&lanusb_core::model::Function::Scan)
    }
    /// Porta seriale da aprire sul server e vedere da più PC.
    fn has_serial(&self) -> bool {
        self.functions().contains(&lanusb_core::model::Function::Serial) && self.special != Some(lanusb_core::special::Special::LicenseKey)
    }
    /// Ha un ingresso audio da offrire in rete: microfoni e schede audio,
    /// webcam con microfono e schede di acquisizione (non i controller).
    fn has_audio(&self) -> bool {
        self.special.is_none() && (self.kind == DeviceKind::Audio || (matches!(self.kind, DeviceKind::Webcam | DeviceKind::Other) && lanusb_core::audio::has_usb_audio(&self.info)))
    }
    fn usage(&self) -> Usage {
        effective_usage(self.settings.usage, self.special)
    }
    fn policy(&self) -> lanusb_core::policy::HandoffPolicy {
        let mut p = effective_policy(&self.settings.policy, self.usage());
        p.allow_exclusive_borrow &= self.physical;
        p
    }
}

struct Inner {
    devices: BTreeMap<DeviceKey, DeviceEntry>,
    store: SettingsStore,
    requests: HashMap<RequestId, DeviceKey>,
    sessions: HashMap<SessionId, DeviceKey>,
    /// Ultimo indirizzo visto per ogni postazione.
    client_ips: HashMap<String, IpAddr>,
    /// Tunnel USB/IP cifrati aperti, per bus id.
    tunnels: HashMap<String, Vec<TunnelEntry>>,
    next_tunnel: u64,
    /// Dispositivi (bus id e chiave) con la sospensione USB già spenta.
    awake: std::collections::HashSet<(String, DeviceKey)>,
}

struct TunnelEntry {
    id: u64,
    client: String,
    session: SessionId,
    stop: tokio_util::sync::CancellationToken,
}

pub struct Server {
    cfg: ServerConfig,
    clock: Clock,
    inner: Mutex<Inner>,
    facts: Mutex<Facts>,
    /// Effetti sui dispositivi applicati uno alla volta.
    apply_turn: Mutex<()>,
    /// AutoShare Bluetooth: invii in coda e file ricevuti.
    bluetooth: Arc<crate::bluetooth::Bluetooth>,
    /// AutoShare Wi‑Fi: connessione del server condivisa con le postazioni.
    internet: Arc<crate::internet::Sharing>,
    updater: Option<Arc<crate::updater::Updater>>,
    launches: Mutex<Launches>,
    launch_ready: tokio::sync::Notify,
    /// Un client o un telefono nuovo chiede di entrare.
    asking: tokio::sync::Notify,
    /// Il server si sta chiudendo: le attese lunghe rispondono subito.
    closing: tokio::sync::watch::Sender<bool>,
    identity: Identity,
    auth: Mutex<AuthState>,
    jobs: crate::jobs::JobsService,
    /// Stampe che stanno arrivando: (client, numero) → il suo turno.
    sending: Mutex<HashMap<(String, String), printing::Turn>>,
    video: Arc<crate::video::VideoHubs>,
    audio: Arc<crate::audio::AudioHubs>,
    images: Arc<crate::device_image::DeviceImages>,
    remote: crate::remote::RemoteHubs,
    /// Programmi aperti per una sola volta («Stampa immagini» di una foto),
    /// per numero, con il client che li ha chiesti.
    adhoc_apps: Mutex<HashMap<String, RemoteAppConfig>>,
    /// Programmi senza icona (programma e quando si è cercata): i client la
    /// chiedono ogni minuto e cercarla costa mezzo secondo di processore.
    no_icon: Mutex<HashMap<String, std::time::Instant>>,
    /// Trasmissioni da avviare nell'agente della sessione utente.
    streams: Mutex<std::collections::VecDeque<StreamRequest>>,
    stream_ready: tokio::sync::Notify,
    /// Avvenimenti per la cronologia e le notifiche delle postazioni.
    pub events: Arc<crate::events::EventLog>,
    /// Il guardiano (dalla 0.5).
    watch: watch::Watch,
    /// Reti VPN indicate all'installazione.
    vpn: Vec<String>,
    /// Volumi dei dischi in AutoShare (trovarli costa: si ricordano un po').
    volumes: Mutex<HashMap<String, (std::time::Instant, Vec<crate::storage::Volume>)>>,
    /// Porta del tunnel USB/IP cifrato, se attivo (0 = spento).
    tunnel_port: std::sync::atomic::AtomicU16,
    /// Appunti condivisi tra i PC.
    clip: Arc<crate::clip::hub::Hub>,
    desk: Arc<crate::desk::hub::Hub>,
    /// Programmi dei PC da guardare dai telefoni.
    cast: Arc<crate::cast::Hub>,
    /// Porte seriali aperte in AutoShare.
    serial: crate::serialmon::Ports,
    tether: crate::tether::Tether,
    disktest: crate::disktest::Tests,
    /// Stampanti senza coda: ultimo tentativo di trovarla da soli.
    queue_probe: Mutex<HashMap<DeviceKey, std::time::Instant>>,
    /// Consumabili delle stampanti in USB fisico, letti dal PC che le ha.
    lent_supplies: Mutex<HashMap<DeviceKey, (std::time::Instant, serde_json::Value)>>,
    /// Ultimo stato letto di ogni coda: chi guarda la pagina e il controllo
    /// periodico usano la stessa risposta.
    printer_states: Mutex<HashMap<String, (std::time::Instant, Option<crate::supplies::PrinterStatus>)>>,
    /// C'è qualcuno ai PC?
    presence: crate::presence::Presence,
    /// Code di stampa del sistema: lavori fermi, ripartenze, «Stampa immagini».
    print_watch: Mutex<crate::printq::Watch>,
    /// Code messe in pausa da noi per un prestito USB (anche su disco).
    paused: Mutex<crate::printq::PausedQueues>,
    /// Client che girano su questo stesso PC (chiedono da 127.0.0.1): per
    /// loro «Usa su questo PC» ridà il dispositivo a Windows, senza USB/IP.
    local_clients: Mutex<std::collections::HashSet<String>>,
    /// Impostazioni della pagina «Server» lette all'avvio.
    logs: Arc<crate::logpack::LogPacks>,
    nettests: crate::nettest::NetTests,
    post: Arc<crate::post::PostOffice>,
    macs: crate::lan::MacBook,
    settings: crate::server_admin::ServerSettings,
    started: std::time::Instant,
    /// Prima lettura dei dispositivi fatta: da qui in poi si annuncia chi
    /// arriva e chi va via.
    scanned: std::sync::atomic::AtomicBool,
    /// Pagina per telefoni e tablet (dalla 0.4).
    portal: Arc<crate::portal::Portal>,
    guests: crate::portal::guests::Guests,
    /// La rete Wi‑Fi dei clienti.
    hotspot: crate::portal::hotspot::Hotspot,
    /// Registrazioni delle webcam sul disco del server.
    recordings: Arc<crate::record::Recordings>,
    /// Regolazioni delle webcam scelte (luminosità, contrasto...).
    cam_controls: crate::camctl::Saved,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct StreamRequest {
    pub hub: String,
    pub gen: u64,
    pub app: RemoteAppConfig,
}

/// Sfide, postazioni conosciute e accessi in corso.
struct AuthState {
    registry: ClientRegistry,
    /// Sfida → quando è stata data (valida 2 minuti, usabile una volta).
    challenges: HashMap<String, std::time::Instant>,
    tokens: HashMap<String, TokenInfo>,
}

struct TokenInfo {
    client_id: String,
    /// Il token vale solo dall'indirizzo che l'ha ottenuto.
    ip: IpAddr,
    expires: std::time::Instant,
    /// Dato su un collegamento cifrato: in chiaro non vale, chi lo leggesse
    /// non saprebbe che farsene.
    secure: bool,
    /// Indirizzi che il PC dice di avere (dalla 0.5).
    own: Vec<IpAddr>,
}

/// Postazione riconosciuta per la richiesta in corso.
#[derive(Clone, Debug)]
pub struct AuthClient {
    pub id: String,
    pub name: String,
}

const CHALLENGE_TTL: Duration = Duration::from_secs(120);
/// Ogni richiesta lo rinnova: scade solo dopo 12 ore senza contatti.
const TOKEN_TTL: Duration = Duration::from_secs(12 * 3600);

/// Richieste di apertura per l'agente della sessione utente.
#[derive(Default)]
struct Launches {
    next_id: u64,
    pending: std::collections::VecDeque<(u64, RemoteAppConfig)>,
    waiting: HashMap<u64, tokio::sync::oneshot::Sender<Result<LaunchOutcome, String>>>,
}

/// Comando di sistema da eseguire fuori dal lucchetto.
#[derive(Debug)]
enum Effect {
    Share(String),
    Unshare(String),
    Disconnect(String),
    PauseQueue(String),
    ResumeQueue(String),
}

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ApiError>)>;

fn err<T>(code: StatusCode, msg: impl Into<String>) -> ApiResult<T> {
    Err((code, Json(ApiError { error: msg.into() })))
}

impl Server {
    pub fn new(cfg: ServerConfig) -> anyhow::Result<Arc<Self>> {
        let store = SettingsStore::open(&cfg.data_dir)?;
        let identity = Identity::load_or_create(&cfg.data_dir).map_err(|e| anyhow::anyhow!("{}", lanusb_core::tr!(format!("identità del PC non leggibile: {e}"), format!("PC identity unreadable: {e}"))))?;
        let registry = ClientRegistry::load(&cfg.data_dir);
        let jobs = crate::jobs::JobsService::new(&cfg.data_dir, cfg.scanner.clone(), cfg.print_sink.clone())?;
        Ok(Arc::new(Self {
            jobs,
            sending: Default::default(),
            tether: crate::tether::Tether::new(&cfg.data_dir),
            disktest: Default::default(),
            video: {
                let v = crate::video::VideoHubs::default();
                v.keep_notes(cfg.data_dir.join("webcam.json"));
                Arc::new(v)
            },
            audio: Arc::new(crate::audio::AudioHubs::default()),
            images: Arc::new(crate::device_image::DeviceImages::new(&cfg.data_dir)),
            remote: crate::remote::RemoteHubs::default(),
            adhoc_apps: Mutex::new(HashMap::new()),
            no_icon: Mutex::new(HashMap::new()),
            streams: Mutex::new(Default::default()),
            stream_ready: tokio::sync::Notify::new(),
            watch: Default::default(),
            vpn: crate::config::InstallConfig::load().vpn_networks,
            events: Arc::new(crate::events::EventLog::with_usage(cfg.data_dir.join("uso.json"))),
            identity,
            auth: Mutex::new(AuthState { registry, challenges: HashMap::new(), tokens: HashMap::new() }),
            clock: Clock::default(),
            inner: Mutex::new(Inner {
                devices: BTreeMap::new(),
                store,
                requests: HashMap::new(),
                sessions: HashMap::new(),
                client_ips: HashMap::new(),
                tunnels: HashMap::new(),
                next_tunnel: 0,
                awake: Default::default(),
            }),
            facts: Mutex::new(Facts::default()),
            apply_turn: Mutex::new(()),
            bluetooth: crate::bluetooth::Bluetooth::new(&cfg.data_dir),
            internet: crate::internet::Sharing::new(&cfg.data_dir),
            updater: if cfg.updates { Some(crate::updater::Updater::new(&cfg.data_dir, None)?) } else { None },
            launches: Mutex::new(Launches::default()),
            volumes: Mutex::new(HashMap::new()),
            tunnel_port: std::sync::atomic::AtomicU16::new(0),
            clip: Arc::default(),
            desk: Arc::default(),
            cast: Arc::default(),
            serial: Default::default(),
            queue_probe: Mutex::new(HashMap::new()),
            lent_supplies: Mutex::new(HashMap::new()),
            printer_states: Mutex::default(),
            presence: Default::default(),
            print_watch: Mutex::new(Default::default()),
            paused: Mutex::new(crate::printq::PausedQueues::open(&cfg.data_dir)),
            local_clients: Mutex::new(Default::default()),
            launch_ready: tokio::sync::Notify::new(),
            asking: tokio::sync::Notify::new(),
            closing: tokio::sync::watch::Sender::new(false),
            settings: {
                let st = crate::server_admin::ServerSettings::load(&cfg.data_dir);
                crate::internet::set_port(st.ports.internet);
                st
            },
            started: std::time::Instant::now(),
            scanned: Default::default(),
            portal: crate::portal::Portal::new(&cfg.data_dir),
            guests: crate::portal::guests::Guests::new(&cfg.data_dir),
            hotspot: crate::portal::hotspot::Hotspot::new(&cfg.data_dir),
            logs: crate::logpack::LogPacks::new(&cfg.data_dir),
            nettests: Default::default(),
            post: Arc::new(crate::post::PostOffice::new(&cfg.data_dir)),
            macs: crate::lan::MacBook::open(&cfg.data_dir.join("schede.json")),
            recordings: Arc::new(crate::record::Recordings::new(cfg.data_dir.join("registrazioni"))),
            cam_controls: crate::camctl::Saved::new(&cfg.data_dir),
            cfg,
        }))
    }

    pub fn router(self: &Arc<Self>) -> Router {
        let r = Router::new()
            .route("/api/v1/info", get(info))
            .route("/api/v1/events", get(list_events))
            .route("/api/v1/presence", get(presence_get).put(presence_put))
            .route("/api/v1/devices", get(devices))
            .route("/api/v1/devices/order", axum::routing::put(put_order))
            .route("/api/v1/devices/{key}/settings", get(get_settings).put(put_settings))
            .route("/api/v1/devices/{key}/image", get(device_image).put(put_device_image).delete(delete_device_image).layer(axum::extract::DefaultBodyLimit::max(crate::device_image::MAX_UPLOAD + 1024)))
            .route("/api/v1/devices/{key}/use", post(use_device))
            .route("/api/v1/devices/{key}", axum::routing::delete(forget_device))
            .route("/api/v1/devices/{key}/profile", get(device_profile))
            .route("/api/v1/programs", get(programs_status))
            .route("/api/v1/programs/rescan", post(programs_rescan))
            .route("/api/v1/programs/list", get(programs_list))
            .route("/api/v1/requests/{id}", get(poll).delete(cancel))
            .route("/api/v1/sessions/{id}/heartbeat", post(heartbeat))
            .route("/api/v1/sessions/{id}/extend", post(extend))
            .route("/api/v1/sessions/{id}/release", post(release))
            .route("/api/v1/print-queues", get(print_queues))
            .route("/api/v1/apps", get(list_apps))
            .route("/api/v1/apps/{id}/icon", get(app_icon))
            .route("/api/v1/apps/{id}/open", post(open_app))
            .route("/api/v1/apps/{id}/view", get(view_app))
            .route("/api/v1/apps/live", get(live_apps))
            .route("/api/v1/agent/streams", get(agent_next_stream))
            .route("/api/v1/agent/stream/{hub}/{gen}", get(agent_stream))
            .route("/api/v1/agent/pending", get(agent_pending))
            .route("/api/v1/agent/launches", get(agent_next_launch))
            .route("/api/v1/agent/launches/{id}", post(agent_launch_result))
            .route("/api/v1/update/status", get(update_status))
            .route("/api/v1/update/wait", get(update_wait))
            .route("/api/v1/update/package/{target}", get(update_package))
            .route("/api/v1/update/check", post(update_check))
            .route("/api/v1/update/install", post(update_install))
            .route("/api/v1/update/back", post(update_back))
            .route("/api/v1/security", get(security_get))
            .route("/api/v1/security/allow", post(security_allow))
            .route("/api/v1/update/settings", axum::routing::put(update_settings))
            .route("/api/v1/devices/{key}/scan", post(submit_scan))
            .route("/api/v1/devices/{key}/print", post(submit_print).layer(axum::extract::DefaultBodyLimit::max(crate::jobs::MAX_PRINT_BYTES)))
            .route("/api/v1/devices/{key}/jobs", get(list_jobs))
            .route("/api/v1/devices/{key}/supplies", get(printer_supplies).put(lent_supplies))
            .route("/api/v1/devices/{key}/print-paper", get(print_paper))
            .route("/api/v1/colors", get(colors_get))
            .route("/api/v1/devices/{key}/colors", axum::routing::put(colors_put))
            .route("/api/v1/devices/{key}/print-queue", get(print_queue))
            .route("/api/v1/devices/{key}/print-queue/unblock", post(print_queue_unblock))
            .route("/api/v1/devices/{key}/print-queue/{id}", axum::routing::delete(print_queue_delete))
            .route("/api/v1/devices/{key}/camera", get(camera_info))
            .route("/api/v1/devices/{key}/camera/studio", get(studio_page).post(studio_start).delete(studio_stop))
            .route("/api/v1/devices/{key}/camera/studio/{name}", get(studio_file).put(studio_pick).delete(studio_remove))
            .route("/api/v1/devices/{key}/camera/file", get(camera_file))
            .route("/api/v1/devices/{key}/camera/capture", post(camera_capture))
            .route("/api/v1/devices/{key}/camera/preview", get(camera_preview))
            .route("/api/v1/devices/{key}/camera/live", get(camera_live))
            .route("/api/v1/devices/{key}/camera/settings", get(camera_settings).put(camera_set_settings))
            .route("/api/v1/devices/{key}/video", get(video_stream))
            .route("/api/v1/devices/{key}/video/feedback", post(video_feedback))
            .route("/api/v1/devices/{key}/video/modes", get(video_modes))
            .route("/api/v1/devices/{key}/video/controls", get(video_controls).post(video_set_control))
            .route("/api/v1/devices/{key}/video/mode", post(video_set_mode))
            .route("/api/v1/recordings/folder", get(rec_folder_get).put(rec_folder_put))
            .route("/api/v1/devices/{key}/recordings", get(recordings_list).post(recording_start))
            .route("/api/v1/devices/{key}/recordings/{id}/stop", post(recording_stop))
            .route("/api/v1/devices/{key}/recordings/{id}/file", get(recording_file))
            .route("/api/v1/devices/{key}/recordings/{id}", axum::routing::delete(recording_delete))
            .route("/api/v1/devices/{key}/audio", get(audio_stream))
            .route("/api/v1/devices/{key}/audio/info", get(audio_info))
            .route("/api/v1/devices/{key}/restart", post(restart_device))
            .route("/api/v1/devices/{key}/serial", get(serial_read).post(serial_open).delete(serial_close))
            .route("/api/v1/devices/{key}/serial/send", post(serial_send))
            .route("/api/v1/devices/{key}/storage", get(storage_info))
            .route("/api/v1/devices/{key}/storage/test", get(disktest_get).post(disktest_start).delete(disktest_stop))
            .route("/api/v1/devices/{key}/files", get(storage_list))
            .route("/api/v1/devices/{key}/file", get(storage_get).put(storage_put).delete(storage_delete).layer(axum::extract::DefaultBodyLimit::disable()))
            .route("/api/v1/devices/{key}/thumb", get(storage_thumb))
            .route("/api/v1/devices/{key}/zip", get(storage_zip))
            .route("/api/v1/devices/{key}/file/part", get(storage_part))
            .route("/api/v1/devices/{key}/mkdir", post(storage_mkdir))
            .route("/api/v1/devices/{key}/rename", post(storage_rename))
            .route("/api/v1/devices/{key}/eject", post(storage_eject))
            .route("/api/v1/devices/{key}/dav/{vol}", axum::routing::any(storage_dav).layer(axum::extract::DefaultBodyLimit::disable()))
            .route("/api/v1/devices/{key}/dav/{vol}/", axum::routing::any(storage_dav).layer(axum::extract::DefaultBodyLimit::disable()))
            .route("/api/v1/devices/{key}/dav/{vol}/{*rest}", axum::routing::any(storage_dav).layer(axum::extract::DefaultBodyLimit::disable()))
            .route("/api/v1/devices/{key}/snapshot", get(video_snapshot))
            .route("/api/v1/network", get(net_status))
            .route("/api/v1/network/scan", post(net_scan))
            .route("/api/v1/network/connect", post(net_connect))
            .route("/api/v1/network/disconnect", post(net_disconnect))
            .route("/api/v1/network/settings", axum::routing::put(net_settings))
            .route("/api/v1/devices/{key}/bluetooth", get(bt_status))
            .route("/api/v1/devices/{key}/bluetooth/scan", post(bt_scan))
            .route("/api/v1/devices/{key}/bluetooth/send", post(bt_send).layer(axum::extract::DefaultBodyLimit::max(crate::bluetooth::MAX_SEND)))
            .route("/api/v1/devices/{key}/bluetooth/inbox/{name}", get(bt_inbox_get).delete(bt_inbox_delete))
            .route("/api/v1/exchange", get(exchange_list))
            .route("/api/v1/print-wizard", post(print_wizard))
            .route(
                "/api/v1/exchange/{name}",
                get(exchange_get).put(exchange_put).delete(exchange_delete).layer(axum::extract::DefaultBodyLimit::max(crate::exchange::MAX_UPLOAD)),
            )
            .route("/api/v1/prints", get(prints_list).put(prints_conf))
            .route("/api/v1/prints/{id}", post(prints_again).delete(prints_remove))
            .route("/api/v1/prints/{id}/file", get(prints_file))
            .route("/api/v1/prints/{id}/thumb", get(prints_thumb))
            .route("/api/v1/jobs/{id}", get(get_job).delete(cancel_job))
            .route("/api/v1/jobs/{id}/confirm", post(confirm_job))
            .route("/api/v1/jobs/{id}/result", get(job_result))
            .route("/api/v1/jobs/{id}/result/{n}", get(job_result_one))
            .route("/api/v1/devices/{key}/scan-caps", get(scan_caps))
            .route("/api/v1/devices/{key}/print-caps", get(print_caps))
            .route("/api/v1/hello", get(hello))
            .route("/api/v1/pair", post(pair))
            .route("/api/v1/auth", post(auth))
            .route("/api/v1/clients", get(list_clients))
            .route("/api/v1/clients/{id}", axum::routing::delete(remove_client))
            .route("/api/v1/clients/{id}/approve", post(approve_client))
            .route("/api/v1/clients/{id}/reject", post(reject_client))
            .route("/api/v1/clients/{id}/rename", post(rename_client))
            // Impostazioni del server: solo da questo PC.
            .route("/api/v1/admin", get(admin_get).put(admin_put))
            .route("/api/v1/admin/backup", post(admin_backup))
            .route("/api/v1/admin/restore", post(admin_restore).layer(axum::extract::DefaultBodyLimit::max(crate::server_admin::MAX_BACKUP)))
            .route("/api/v1/admin/hook-test", post(admin_hook_test))
            .route("/api/v1/admin/restart", post(admin_restart))
            .route("/api/v1/admin/stop", post(admin_stop))
            .route("/api/v1/admin/logs", get(log_dest_get).put(log_dest_put))
            // Pacchetto dei log di tutti i PC.
            .route("/api/v1/logs", get(log_status).post(log_start))
            .route("/api/v1/logs/{id}", post(log_put).layer(axum::extract::DefaultBodyLimit::max(crate::logpack::MAX_UPLOAD)))
            .route("/api/v1/logs/{id}/file", get(log_file))
            .route("/api/v1/clients/names", get(client_names))
            .route("/api/v1/post", get(post_get).post(post_new))
            .route("/api/v1/clip", get(clip_info))
            .route("/api/v1/post/{id}", axum::routing::put(post_put).delete(post_cancel).layer(axum::extract::DefaultBodyLimit::max(crate::post::MAX_CHUNK)))
            .route("/api/v1/post/{id}/file", get(post_file))
            .route("/api/v1/post/{id}/done", post(post_done))
            .route("/api/v1/usage", get(usage_rows))
            .route("/api/v1/wake", get(wake_info).post(wake_pc))
            .route("/api/v1/nettest", get(nettest_clients).post(nettest_start))
            .route("/api/v1/nettest/{id}", get(nettest_get).post(nettest_put))
            .route("/api/v1/probe/ping", get(|| async { StatusCode::NO_CONTENT }))
            .route("/api/v1/probe/down", get(probe_down))
            .route("/api/v1/probe/up", post(probe_up).layer(axum::extract::DefaultBodyLimit::disable()))
            .merge(crate::portal::api_routes())
            .layer(axum::middleware::from_fn_with_state(self.clone(), require_auth))
            // Pagina per telefoni e tablet: aperta, chiede poi l'accesso.
            .merge(crate::portal::static_routes(self.settings.services.portal))
            // Scanner di rete senza driver (eSCL): senza abbinamento, solo
            // dalla rete locale e solo per gli scanner con l'opzione attiva.
            .merge(crate::escl::routes());
        // Testi compressi in uscita (spegnibile dalle impostazioni);
        // caricamenti compressi (zstd o gzip) accettati in entrata (dalla 0.3.9).
        let r = if self.settings.services.compression { r.layer(crate::transfer::compression_layer()) } else { r };
        r.layer(tower_http::decompression::RequestDecompressionLayer::new())
            .layer(axum::middleware::from_fn_with_state(self.clone(), crate::portal::hotspot::fence))
            .layer(axum::middleware::from_fn(crate::guard::layer))
            .layer(axum::middleware::from_fn(crate::language::layer))
            .with_state(self.clone())
    }

    /// Avvia il thread riconciliatore. Si ferma quando `stop` diventa vero.
    pub fn spawn_reconciler(self: &Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) -> std::thread::JoinHandle<()> {
        // Codificatori video del chip video: si provano una volta, dietro
        // (LANUSB_VIDEO_PROBE=1 anche con dispositivi finti, per le prove).
        if self.cfg.gather_facts || std::env::var_os("LANUSB_VIDEO_PROBE").is_some() {
            self.video.start_probe();
        }
        let me = self.clone();
        std::thread::Builder::new()
            .name("lanusb-reconciler".into())
            .spawn(move || {
                let mut last_refresh: Option<std::time::Instant> = None;
                let mut list = ListPace::default();
                let mut sleep_guard = lanusb_core::power::SleepGuard::default();
                let mut usb_power = lanusb_core::power::UsbAutosuspend::default();
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if last_refresh.is_none_or(|t| t.elapsed() >= me.cfg.refresh) {
                        if list.due(me.cfg.refresh, crate::usbwatch::changes(), me.anyone_holding(), std::time::Instant::now()) {
                            me.refresh_devices();
                        }
                        if me.cfg.gather_facts {
                            me.detect_print_queues();
                        }
                        me.resume_leftover_queues();
                        me.refresh_shared_status();
                        // Dispositivi condivisi: niente sospensione del PC né
                        // spegnimento dei dispositivi USB (solo con dispositivi veri).
                        if me.cfg.gather_facts {
                            let shared = me.shared_busids();
                            // Un Debian con il desktop si sospende da solo anche alla corrente:
                            // da server deve restare raggiungibile, dispositivi o no. Su
                            // Windows lo decide la scelta fatta nell'installer.
                            #[cfg(target_os = "linux")]
                            let always = lanusb_core::power::on_mains();
                            #[cfg(not(target_os = "linux"))]
                            let always = false;
                            sleep_guard.update(always || !shared.is_empty());
                            usb_power.update(&shared);
                        }
                        last_refresh = Some(std::time::Instant::now());
                    }
                    me.tick();
                    std::thread::sleep(me.cfg.tick);
                }
            })
            .expect("avvio thread riconciliatore")
    }

    /// Porte USB dei dispositivi collegati e condivisi (non disattivati).
    pub fn shared_busids(&self) -> Vec<String> {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.devices.values().filter(|e| e.online && e.settings.mode != Mode::Disabled).map(|e| e.info.busid.clone()).collect()
    }

    fn now(&self) -> Millis {
        self.clock.now()
    }

    pub fn events(&self) -> &crate::events::EventLog {
        &self.events
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.cfg.data_dir
    }

    pub fn spooler(&self) -> Arc<dyn PrintSpooler> {
        self.cfg.spooler.clone()
    }

    pub fn print_sink(&self) -> &dyn lanusb_core::autoshare::print::PrintSink {
        &*self.cfg.print_sink
    }
}

async fn info(State(s): State<Arc<Server>>) -> Json<ServerInfo> {
    Json(ServerInfo {
        name: s.cfg.name.clone(),
        version: env!("CARGO_PKG_VERSION").into(),
        backend: s.cfg.backend.name().into(),
        os: std::env::consts::OS.into(),
        features: FEATURES.iter().copied().chain(clients_manage(&s).then_some("manage")).chain((cfg!(windows) || !s.cfg.gather_facts).then_some("print-wizard-many")).map(str::to_string).collect(),
    })
}

/// Vedi [`ServerInfo::features`]. Con `manage` i client abbinati aprono le
/// impostazioni dei dispositivi e creano il pacchetto dei log.
pub const FEATURES: &[&str] = &["zstd", "range", "chunks", "zip", "patches", "video-adaptive", "scan-split", "print-caps", "feeder-all", "post", "probe", "wake", "usage", "exchange-chunks", "timelapse", "hooks", "clip", "thumb", "restart", "desk", "cast", "motion", "guests", "serial", "reprint", "tether", "disktest", "groups", "tablets", "shop", "choice", "choice-report", "forget", "alerts", "print-paper", "lent-supplies", "color-fix", "pool", "once", "order"];

/// Il server lascia ai client le impostazioni dei dispositivi? (Riletto ogni
/// volta: vale subito.)
fn clients_manage(s: &Server) -> bool {
    crate::server_admin::ServerSettings::load(&s.cfg.data_dir).clients_manage
}

/// Chi può gestire i dispositivi: chi è davanti al server (`None`) e, se il
/// server lo permette, i client abbinati (`Some(nome)`). I telefoni non
/// arrivano a questi percorsi.
fn may_manage(s: &Server, addr: &SocketAddr, who: &Option<axum::Extension<AuthClient>>) -> Result<Option<String>, ApiErr> {
    match who {
        None if addr.ip().is_loopback() => Ok(None),
        Some(w) if clients_manage(s) => Ok(Some(w.0.name.clone())),
        _ => Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("il server permette queste modifiche solo dal suo PC", "the server only allows these changes from its own PC"))),
    }
}

fn loopback_only(addr: &SocketAddr) -> Result<(), (StatusCode, Json<ApiError>)> {
    if addr.ip().is_loopback() {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, Json(ApiError { error: lanusb_core::tr!("disponibile solo sul server", "only available on the server").into() })))
    }
}

// Ogni parte del server ha il suo file; qui restano lo stato comune,
// l'elenco degli indirizzi e l'avvio.
mod admin;
mod apps;
mod clients;
mod devices;
mod disks;
mod folders;
mod internet;
mod lan_tools;
mod logs;
mod media;
mod parcels;
mod printing;
mod radio;
mod serial_ports;
mod sessions;
mod updates;
mod usb_tunnel;
mod watch;

use admin::*;
use apps::*;
use clients::*;
use devices::*;
use disks::*;
use folders::*;
use internet::*;
use lan_tools::*;
use logs::*;
use media::*;
use parcels::*;
use printing::*;
use radio::*;
use serial_ports::*;
use sessions::*;
use updates::*;
use watch::*;
pub use clients::RenameRequest;
pub use printing::PrintQuery;
pub use usb_tunnel::serve_tunnel;

type ApiErr = (StatusCode, Json<ApiError>);

fn api_err(code: StatusCode, msg: impl Into<String>) -> ApiErr {
    (code, Json(ApiError { error: msg.into() }))
}

/// Avvia server HTTP e riconciliatore sull'indirizzo indicato.
pub async fn serve(server: Arc<Server>, listener: tokio::net::TcpListener, shutdown: impl std::future::Future<Output = ()> + Send + 'static) -> anyhow::Result<()> {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker = server.spawn_reconciler(stop.clone());
    server.spawn_facts(stop.clone());
    server.spawn_bluetooth(stop.clone());
    tokio::spawn(server.clone().keep_internet(stop.clone()));
    let (g, end) = (server.clone(), stop.clone());
    tokio::spawn(async move {
        // Le foto dei clienti scadute si cancellano anche se nessuno guarda.
        while !end.load(std::sync::atomic::Ordering::Relaxed) {
            let g = g.clone();
            let _ = tokio::task::spawn_blocking(move || {
                g.guests().sweep();
                g.jobs.reprints.sweep();
                g.tether.sweep();
            })
            .await;
            tokio::time::sleep(Duration::from_secs(900)).await;
        }
    });
    let update_task = server.updater.as_ref().map(|u| {
        let s2 = server.clone();
        u.spawn(move || s2.is_idle())
    });
    let job_worker = server.spawn_job_worker();
    let pool_worker = server.spawn_pool_worker();
    let job_watcher = server.spawn_job_watcher();
    let printer_watch = server.spawn_printer_watch();
    let print_queue_watch = server.spawn_print_queue_watch();
    let discovery_task = match server.cfg.discovery_port {
        Some(port) => {
            let http_port = listener.local_addr()?.port();
            match crate::discovery::responder(server.clone(), port, http_port).await {
                Ok(t) => Some(t),
                Err(e) => {
                    tracing::warn!("ricerca in rete non attiva (porta UDP {port}): {e}");
                    None
                }
            }
        }
        None => None,
    };
    let hooks_task = crate::hooks::spawn(server.clone(), stop.clone());
    let guests_task = crate::portal::guests::outside(server.clone());
    let hotspot_task = crate::portal::hotspot::spawn(server.clone());
    let rec_cleaner = server.recordings.spawn_cleaner(stop.clone());
    let escl_task = tokio::spawn(crate::escl::announce(server.clone(), listener.local_addr()?.port(), stop.clone()));
    if server.cfg.gather_facts {
        server.spawn_auto_backup(stop.clone());
        server.spawn_auto_logs(stop.clone());
    }
    // Pagina per telefoni e tablet in HTTPS (fotocamera e microfono del
    // browser). Con i dispositivi finti solo se chiesta (prove).
    let portal_task = if server.settings.services.portal && (server.cfg.gather_facts || std::env::var_os("LANUSB_PORTAL_HTTPS").is_some()) {
        // Parte se c'è un telefono collegato, o quando qualcuno apre la pagina.
        server.portal.https_can();
        let (s, ip) = (server.clone(), listener.local_addr()?.ip());
        Some(tokio::spawn(async move {
            s.portal.https_wanted().await;
            s.serve_portal_https(ip).await;
        }))
    } else {
        None
    };
    let app = server.router().layer(axum::middleware::map_request(crate::secure::label)).into_make_service_with_connect_info::<crate::secure::Peer>();
    // Chi sta aspettando un avvenimento viene liberato: altrimenti la
    // chiusura durerebbe quanto l'attesa più lunga.
    let closing = server.closing.clone();
    let shutdown = async move {
        shutdown.await;
        closing.send_replace(true);
    };
    let res = axum::serve(crate::secure::Door::new(listener, &server.identity, {
        let s = server.clone();
        move |ip| s.near(ip)
    })?, app).with_graceful_shutdown(shutdown).await;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    escl_task.abort();
    guests_task.abort();
    hotspot_task.abort();
    if let Some(t) = portal_task {
        t.abort();
    }
    if let Some(t) = update_task {
        t.abort();
    }
    if let Some(t) = discovery_task {
        t.abort();
    }
    job_worker.abort();
    pool_worker.abort();
    job_watcher.abort();
    printer_watch.abort();
    print_queue_watch.abort();
    rec_cleaner.abort();
    hooks_task.abort();
    server.recordings.stop_all().await;
    let _ = tokio::task::spawn_blocking(move || worker.join()).await;
    res.map_err(Into::into)
}

impl Server {
    /// HTTPS della pagina per telefoni sulla porta delle impostazioni.
    async fn serve_portal_https(self: Arc<Self>, ip: IpAddr) {
        use axum::serve::ListenerExt;
        let (dir, name) = (self.cfg.data_dir.clone(), self.cfg.name.clone());
        let tls = match tokio::task::spawn_blocking(move || crate::portal::tls::Tls::load_or_create(&dir, &name)).await {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => {
                tracing::warn!("pagina telefoni: HTTPS non attivo: {e}");
                return self.portal.https_failed();
            }
            Err(_) => return self.portal.https_failed(),
        };
        let addr = SocketAddr::new(ip, self.settings.ports.portal);
        let first = tokio::net::TcpListener::bind(addr).await;
        self.portal.set_tls(tls.clone());
        let app = self.router().into_make_service_with_connect_info::<SocketAddr>();
        let tcp = match first {
            // Un server che si sta ancora chiudendo: tra poco la lascia.
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                tracing::warn!("pagina telefoni: porta {addr} occupata, si riprova");
                crate::net::bind_when_free(addr).await
            }
            r => r,
        };
        let l = match tcp.map_err(anyhow::Error::from).and_then(|t| crate::portal::tls::TlsListener::new(t, tls, {
                let s = self.clone();
                move |ip| s.near(ip)
            })) {
            Ok(l) => l,
            Err(e) => return tracing::warn!("pagina telefoni: HTTPS non attivo (porta {addr}): {e}"),
        };
        tracing::info!("pagina telefoni e tablet: https://{addr}/m/");
        if let Err(e) = axum::serve(l.tap_io(|_| {}), app).await {
            tracing::warn!("pagina telefoni: HTTPS fermo: {e}");
        }
    }
}
