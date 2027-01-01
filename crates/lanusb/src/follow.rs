//! Un client segue la versione del suo server, senza chiederla di continuo.
//!
//! Si controlla quando LanUSB parte, quando si apre e si chiude la finestra,
//! con «Allinea adesso» e quando il server torna dopo un aggiornamento. Tra
//! una volta e l'altra il servizio tiene aperta una sola richiesta: il server
//! risponde quando sta per riavviarsi, e se il collegamento cade ce ne si
//! accorge comunque.

use crate::client::ApiClient;
use crate::updater::{install_noted, offer_from_github, official_sha, package_from_github};
use lanusb_core::attempts;
use lanusb_core::update::{self, PackageTarget, Version};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Quanto dura la richiesta tenuta aperta.
pub const HOLD: Duration = Duration::from_secs(600);
/// Dopo tanto un'installazione avviata e mai arrivata in fondo è fallita.
pub(crate) const INSTALL_LIMIT: Duration = Duration::from_secs(900);
/// Dopo tanto si richiede un pacchetto che non c'era.
const AFTER_FAILURE: Duration = Duration::from_secs(3600);
const DOOR: &str = "client-door.json";
/// Una pagina web non può metterla senza il permesso di chi risponde.
const HEADER: &str = "x-lanusb-door";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Checking,
    Aligned,
    Downloading,
    /// Scaricato: qualcuno sta preparando una stampa, si aspetta che finisca.
    Waiting,
    Installing,
    /// Il server non risponde (o non ce n'è uno abbinato).
    Offline,
    Failed,
    /// Il pacchetto della versione del server non si trova: c'è `offer`.
    Offer,
}

/// Quello che la finestra mostra in «Versione».
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub own: String,
    pub server: Option<String>,
    pub server_name: Option<String>,
    pub phase: Phase,
    pub error: Option<String>,
    /// Versione ufficiale più nuova di questa, da proporre al posto di quella
    /// del server quando il suo pacchetto non si trova.
    pub offer: Option<String>,
    /// Server di cui un amministratore deve dire se si fida.
    pub trust: Option<String>,
    /// Ultimo controllo riuscito (secondi dal 1970).
    pub at: u64,
}

/// Cosa fare con la versione appena letta dal server.
#[derive(Debug, PartialEq, Eq)]
enum Todo {
    Nothing,
    Install,
    /// Installazione in corso, o fallita da poco: si riguarda tra tanto.
    Later(Duration),
}

/// Installazioni avviate e fallite, con l'ora.
#[derive(Default)]
struct Tries {
    started: Option<(Version, Instant)>,
    /// Versione non riuscita, e da quando si può riprovare da soli.
    failed: Option<(Version, Instant)>,
    /// Quante volte si è provata, e che cosa dire.
    times: u32,
    why: Option<String>,
    /// Pacchetto del server introvabile (né lì né su GitHub), con quello che
    /// si propone: GitHub non si richiede prima di un'ora.
    missing: Option<(Version, Instant, Option<Version>)>,
    /// Scaricamenti non riusciti di fila.
    broken: u32,
}

/// Dopo un controllo: aspettare un po', o restare in linea con il server
/// (al massimo per il tempo indicato).
enum Next {
    Rest(Duration),
    Hold(Option<Duration>),
}

impl Tries {
    /// Quello che è rimasto scritto prima che il servizio ripartisse.
    fn recall(data_dir: &Path, own: Version) -> Self {
        let mut me = Self::default();
        if let Some(a) = attempts::settle(data_dir, own) {
            me.note(&a);
        }
        me
    }

    fn note(&mut self, a: &attempts::Attempt) {
        self.times = a.times;
        self.why = Some(a.message());
        self.failed = a.wait(lanusb_core::time::now_secs()).map(|w| (a.version, Instant::now() + w));
    }

    fn decide(&mut self, own: Version, server: Version, forced: bool, now: Instant) -> Todo {
        if own == server {
            *self = Self::default();
            return Todo::Nothing;
        }
        if forced {
            self.failed = None;
        }
        if let Some((v, t)) = self.started.filter(|(v, _)| *v == server) {
            let gone = now.saturating_duration_since(t);
            if gone < INSTALL_LIMIT {
                return Todo::Later(INSTALL_LIMIT - gone);
            }
            self.started = None;
            if !forced {
                self.failed = Some((v, now + attempts::pause(self.times)));
            }
        }
        if let Some((_, t)) = self.failed.filter(|(v, _)| *v == server) {
            let left = t.saturating_duration_since(now);
            if !left.is_zero() {
                return Todo::Later(left);
            }
            self.failed = None;
        }
        Todo::Install
    }
}

/// Attesa prima di ricercare un server che non risponde: subito fitta (si
/// sta riavviando), poi rada (PC spento).
fn retry_after(misses: u32) -> Duration {
    Duration::from_secs(match misses {
        0 | 1 => 2,
        2..=12 => 5,
        13..=20 => 15,
        21..=26 => 60,
        _ => 300,
    })
}

/// Attesa dopo uno scaricamento non riuscito: 5 minuti, 15, poi un'ora.
fn after_broken(times: u32) -> Duration {
    Duration::from_secs(match times {
        0 | 1 => 300,
        2 => 900,
        _ => 3600,
    })
}

#[derive(Default)]
struct Follow {
    status: Mutex<Status>,
    now: tokio::sync::Notify,
    forced: AtomicBool,
    /// Premuto «Aggiorna» sulla versione proposta.
    accepted: AtomicBool,
    /// Ultima volta che la finestra ha detto «qui si sta lavorando».
    busy: Mutex<Option<Instant>>,
}

/// Dopo tanto senza toccare niente, nessuno sta più lavorando.
const QUIET: Duration = Duration::from_secs(120);
/// Comunque non si resta indietro rispetto al server più di così.
const PATIENCE: Duration = Duration::from_secs(1800);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Follow {
    fn set(&self, f: impl FnOnce(&mut Status)) {
        f(&mut lock(&self.status));
    }

    /// Aspetta `t`, o meno se qualcuno chiede di controllare.
    async fn rest(&self, t: Duration) {
        tokio::select! {
            _ = tokio::time::sleep(t) => {}
            _ = self.now.notified() => {}
        }
    }

    /// L'installazione chiude la finestra: se qualcuno sta scegliendo foto o
    /// preparando una stampa si aspetta che smetta (o che lo chieda lui).
    async fn until_free(&self, patience: Duration) {
        let start = Instant::now();
        loop {
            let last = *lock(&self.busy);
            let left = last.map_or(Duration::ZERO, |t| QUIET.saturating_sub(t.elapsed())).min(patience.saturating_sub(start.elapsed()));
            if left.is_zero() || self.forced.swap(false, Ordering::SeqCst) {
                return;
            }
            self.set(|s| s.phase = Phase::Waiting);
            self.rest(left).await;
        }
    }

    /// Un controllo.
    async fn check(&self, data_dir: &Path, tries: &mut Tries) -> anyhow::Result<(ApiClient, Next)> {
        let forced = self.forced.swap(false, Ordering::SeqCst);
        // Il server predefinito, ritrovato anche se ha cambiato indirizzo.
        let api = crate::net::Connector::system().connect(None).await?;
        let info = api.info().await?;
        let server = Version::parse(&info.version).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("versione del server illeggibile", "unreadable server version")))?;
        let own = Version::current();
        let accepted = self.accepted.swap(false, Ordering::SeqCst).then(|| lock(&self.status).offer.as_deref().and_then(Version::parse)).flatten();
        if let Some(v) = accepted {
            return Ok((api.clone(), self.take_offer(&api, data_dir, v, server, tries).await));
        }
        self.set(|s| {
            s.server = Some(server.to_string());
            s.server_name = Some(info.name.clone());
            s.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        });
        match tries.decide(own, server, forced, Instant::now()) {
            Todo::Nothing => {
                self.set(|s| (s.phase, s.error, s.offer, s.trust) = (Phase::Aligned, None, None, None));
                Ok((api, Next::Hold(None)))
            }
            Todo::Later(t) => {
                if tries.failed.is_some() {
                    // L'installazione appena scaduta lascia scritto com'è finita.
                    if let Some(a) = attempts::settle(data_dir, own) {
                        tries.why = Some(a.message());
                    }
                }
                let failed = tries.failed.map(|_| tries.why.clone().unwrap_or_else(|| lanusb_core::tr!("l'installazione non è arrivata in fondo", "the installation did not finish").into()));
                self.set(|s| {
                    if failed.is_some() {
                        (s.phase, s.error) = (Phase::Failed, failed);
                    } else {
                        s.phase = Phase::Installing;
                    }
                });
                Ok((api, Next::Rest(t)))
            }
            Todo::Install => {
                tracing::info!("versione del server diversa (qui {own}, server {server}): mi allineo");
                self.set(|s| (s.phase, s.error, s.trust) = (Phase::Downloading, None, None));
                let known = tries.missing.filter(|(v, t, _)| *v == server && !forced && t.elapsed() < AFTER_FAILURE);
                let got = match fetch(&api, data_dir, server, known.is_none()).await {
                    Ok((target, path)) => {
                        if !forced {
                            self.until_free(PATIENCE).await;
                        }
                        install_noted(data_dir, target, server, &path).map_err(Miss::Broken)
                    }
                    Err(e) => Err(e),
                };
                match got {
                    Ok(a) => {
                        tries.broken = 0;
                        tries.times = a.times;
                        tries.started = Some((server, Instant::now()));
                        self.set(|s| s.phase = Phase::Installing);
                        Ok((api, Next::Rest(INSTALL_LIMIT)))
                    }
                    Err(Miss::Nowhere(repo)) => {
                        let (at, offer) = match known {
                            Some((_, t, o)) => (t, o),
                            None => {
                                let o = match PackageTarget::current() {
                                    Some(t) => offer_from_github(&repo, t).await.unwrap_or_default(),
                                    None => None,
                                };
                                tracing::warn!("il server ha la {server} ma non il pacchetto per questo sistema, e su GitHub non c'è; da proporre: {}", o.map_or("niente".into(), |v| v.to_string()));
                                (Instant::now(), o)
                            }
                        };
                        tries.missing = Some((server, at, offer));
                        self.set(|s| {
                            s.phase = if offer.is_some() { Phase::Offer } else { Phase::Failed };
                            s.offer = offer.map(|v| v.to_string());
                            s.error = Some(lanusb_core::tr!(
                                format!("Il server ha la versione {server}, ma non ha il pacchetto per questo sistema, e su GitHub quella versione non c'è ancora."),
                                format!("The server has version {server}, but it does not have the package for this system, and that version is not on GitHub yet.")
                            ));
                        });
                        // Quando il server riparte (magari con il pacchetto) lo si sa subito.
                        Ok((api, Next::Hold(Some(AFTER_FAILURE.saturating_sub(at.elapsed()).max(Duration::from_secs(60))))))
                    }
                    Err(Miss::Broken(e)) => {
                        tracing::warn!("allineamento alla versione {server}: {e:#}");
                        let ask = e.downcast_ref::<NotTrusted>().is_some();
                        self.set(|s| (s.phase, s.error, s.trust) = (Phase::Failed, Some(format!("{e:#}")), api.server_id().filter(|_| ask).map(Into::into)));
                        if ask {
                            // Si aspetta chi deve dire di sì, o un altro pacchetto.
                            return Ok((api, Next::Hold(Some(AFTER_FAILURE))));
                        }
                        // Rete caduta a metà: si ritenta presto, poi sempre meno.
                        tries.broken += 1;
                        Ok((api, Next::Rest(after_broken(tries.broken))))
                    }
                }
            }
        }
    }

    /// Installa la versione proposta: la sceglie sempre il servizio, la
    /// finestra ha detto solo di sì.
    async fn take_offer(&self, api: &ApiClient, data_dir: &Path, v: Version, server: Version, tries: &mut Tries) -> Next {
        tracing::info!("aggiornamento proposto accettato: installo la {v}");
        self.set(|s| (s.phase, s.error) = (Phase::Downloading, None));
        let done = async {
            let target = PackageTarget::current().ok_or_else(unsupported)?;
            let trusted = api.server_id().zip(api.server_key()).is_some_and(|(id, key)| lanusb_core::trust::is_trusted(data_dir, id, key));
            let repo = repo_of(api.update_status().await.ok().filter(|_| trusted).as_ref());
            let path = package_path(data_dir, target, v);
            package_from_github(&repo, v, target, &path).await?;
            install_noted(data_dir, target, v, &path)
        };
        match done.await {
            Ok(a) => {
                tries.times = a.times;
                // Finché l'installazione è in corso non si ricomincia da capo.
                tries.started = Some((server, Instant::now()));
                self.set(|s| s.phase = Phase::Installing);
                Next::Rest(INSTALL_LIMIT)
            }
            Err(e) => {
                tracing::warn!("aggiornamento proposto alla {v}: {e:#}");
                // La proposta resta: si può ripremere.
                self.set(|s| (s.phase, s.error) = (Phase::Offer, Some(format!("{e:#}"))));
                Next::Rest(Duration::from_secs(300))
            }
        }
    }
}

/// Servizio del client: resta allineato al server finché `stop` finisce.
pub async fn run(data_dir: PathBuf, stop: impl std::future::Future<Output = ()>) {
    let f = Arc::new(Follow::default());
    f.set(|s| s.own = Version::current().to_string());
    let door = tokio::spawn(door(f.clone(), data_dir.clone()));
    tokio::select! {
        _ = follow(&f, &data_dir) => {}
        _ = stop => {}
    }
    door.abort();
    let _ = std::fs::remove_file(data_dir.join(DOOR));
}

async fn follow(f: &Follow, data_dir: &Path) {
    let mut tries = Tries::recall(data_dir, Version::current());
    // Resta il pacchetto di questa versione: serve a tornare indietro.
    crate::download::tidy(&lanusb_core::trust::dir(data_dir), &[Version::current()]);
    let mut misses = 0;
    loop {
        match f.check(data_dir, &mut tries).await {
            Ok((_, Next::Rest(t))) => {
                misses = 0;
                f.rest(t).await;
            }
            Ok((api, Next::Hold(limit))) => {
                misses = 0;
                let _ = tokio::time::timeout(limit.unwrap_or(Duration::MAX), hold(f, &api, data_dir)).await;
            }
            Err(e) => {
                misses += 1;
                tracing::debug!("allineamento: il server non risponde ({e:#})");
                f.set(|s| (s.phase, s.error) = (Phase::Offline, Some(format!("{e:#}"))));
                f.rest(retry_after(misses)).await;
            }
        }
    }
}

/// Versioni uguali: si resta in linea con il server finché non succede
/// qualcosa (si riavvia, cade la rete, si chiede di controllare).
async fn hold(f: &Follow, api: &ApiClient, data_dir: &Path) {
    loop {
        let r = tokio::select! {
            r = api.update_wait(HOLD) => r,
            _ = f.now.notified() => return,
        };
        match r {
            // Tempo scaduto e niente di nuovo.
            Ok(Some(l)) if !l.now => {}
            // Sta per riavviarsi: un attimo e si va a vedere com'è tornato.
            Ok(Some(l)) => {
                if l.plain {
                    tracing::info!("il server torna a una versione prima della 0.5: per un'ora lo accetto anche in chiaro");
                    let mut known = lanusb_core::identity::KnownServers::load(data_dir);
                    known.allow_plain(api.server_id().unwrap_or_default());
                    if let Err(e) = known.save() {
                        tracing::warn!("elenco dei server non aggiornato: {e}");
                    }
                }
                tracing::info!("il server si riavvia: controllo la versione appena torna");
                return f.rest(Duration::from_secs(2)).await;
            }
            // Server che non sa avvisare.
            Ok(None) => return f.rest(HOLD).await,
            Err(e) => {
                tracing::debug!("allineamento: collegamento perso ({e:#})");
                return f.rest(Duration::from_secs(1)).await;
            }
        }
    }
}

/// Il pacchetto non si può confrontare con quello ufficiale, e di questo
/// server nessun amministratore ha detto di fidarsi.
#[derive(Debug, thiserror::Error)]
#[error("{}", lanusb_core::tr!("la versione del server non è tra quelle ufficiali: per installarla serve il permesso di un amministratore", "the server's version is not among the official ones: installing it needs an administrator's permission"))]
struct NotTrusted;

/// Perché il pacchetto non c'è.
enum Miss {
    /// Il server non ce l'ha e su GitHub (questo repository) la versione non
    /// esiste: ritentare subito non serve.
    Nowhere(String),
    Broken(anyhow::Error),
}

fn unsupported() -> anyhow::Error {
    anyhow::anyhow!("{}", lanusb_core::tr!("sistema non supportato", "unsupported system"))
}

fn repo_of(status: Option<&update::UpdateStatus>) -> String {
    status.and_then(|s| s.settings.as_ref()).map(|s| s.repo.trim()).filter(|r| !r.is_empty()).unwrap_or(update::DEFAULT_REPO).to_string()
}

fn package_path(data_dir: &Path, target: PackageTarget, v: Version) -> PathBuf {
    lanusb_core::trust::dir(data_dir).join(target.asset_name(v))
}

/// Pacchetto della versione `v`: prima dal server; se non riesce (pacchetto
/// mancante, rete lenta, impronta diversa) la stessa versione da GitHub, a
/// meno che non si sappia già che non c'è (`github` falso).
async fn fetch(api: &ApiClient, data_dir: &Path, v: Version, github: bool) -> Result<(PackageTarget, PathBuf), Miss> {
    let target = PackageTarget::current().ok_or_else(|| Miss::Broken(unsupported()))?;
    let path = package_path(data_dir, target, v);
    let mut repo = update::DEFAULT_REPO.to_string();
    // Anche con gli aggiornamenti spenti sul server il pacchetto non c'è.
    let mut absent = true;
    // Quello che si installa qui gira da amministratore: vale se è uguale a
    // quello ufficiale, o se un amministratore si fida di questo server.
    let trusted = api.server_id().zip(api.server_key()).is_some_and(|(id, key)| lanusb_core::trust::is_trusted(data_dir, id, key));
    let from_server = async {
        let status = api.update_status().await?;
        if trusted {
            repo = repo_of(Some(&status));
        }
        absent = !status.packages.contains_key(&target);
        let (_, sha) = status.packages.get(&target).cloned().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("il server non ha il pacchetto per questo sistema", "the server does not have the package for this system")))?;
        // Prima si guarda se va bene, poi si scarica: sono 100 MB.
        match official_sha(&repo, v, target).await {
            Ok(official) if official == sha => {}
            Ok(_) => anyhow::bail!("{}", lanusb_core::tr!("il pacchetto del server non è quello ufficiale: scartato", "the server's package is not the official one: discarded")),
            // Versione di prova, o niente internet.
            Err(e) if trusted => tracing::info!("la {v} non si può confrontare con quella ufficiale ({e:#}): vale la fiducia nel server"),
            Err(_) => return Err(NotTrusted.into()),
        }
        crate::download::save(&path, &sha, 0, |from| api.update_package(target, from), |_| {}).await
    };
    if let Err(e) = from_server.await {
        if e.downcast_ref::<NotTrusted>().is_some() {
            return Err(Miss::Broken(NotTrusted.into()));
        }
        if absent && !github {
            return Err(Miss::Nowhere(repo));
        }
        tracing::warn!("allineamento: dal server non riuscito ({e:#}), scarico la versione {v} da GitHub");
        match package_from_github(&repo, v, target, &path).await {
            Ok(()) => {}
            Err(g) if absent && not_there(&g) => return Err(Miss::Nowhere(repo)),
            Err(g) => return Err(Miss::Broken(anyhow::anyhow!("server: {e:#}; GitHub: {g:#}"))),
        }
    }
    Ok((target, path))
}

/// GitHub ha risposto che quella versione non c'è (non è la rete).
fn not_there(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>().and_then(|e| e.status()) == Some(reqwest::StatusCode::NOT_FOUND)
}

/// Agente dell'utente: una notifica, una volta per versione, quando c'è un
/// aggiornamento da proporre. Chiede solo al servizio di questo PC.
pub async fn tell_offers(data_dir: PathBuf) {
    let mut told: Option<String> = None;
    loop {
        tokio::time::sleep(Duration::from_secs(120)).await;
        let Some(v) = ask(&data_dir, false, false).await.ok().filter(|s| s.phase == Phase::Offer).and_then(|s| s.offer) else { continue };
        if told.as_ref() != Some(&v) {
            crate::language::refresh();
            crate::notify::show(crate::notify::Note {
                title: lanusb_core::tr!(format!("LanUSB {v} è disponibile"), format!("LanUSB {v} is available")),
                body: lanusb_core::tr!("Il server non ha l'aggiornamento per questo PC: puoi prendere l'ultima versione ufficiale.", "The server does not have the update for this PC: you can take the latest official version.").into(),
                actions: vec![crate::notify::NoteAction { label: lanusb_core::tr!("Apri", "Open").into(), url: crate::notify::url("open", &[("page", "impostazioni")]) }],
            });
            told = Some(v);
        }
    }
}

// ------------------------------------------------- la finestra chiede al servizio

#[derive(Serialize, Deserialize)]
struct DoorFile {
    port: u16,
}

/// Porta solo locale: da qui la finestra legge lo stato e chiede un
/// controllo. Non si può scegliere cosa installare: solo «guarda adesso» o
/// «va bene quella che proponi».
async fn door(f: Arc<Follow>, data_dir: PathBuf) {
    use axum::routing::{get, post};
    let l = match tokio::net::TcpListener::bind(("127.0.0.1", 0)).await {
        Ok(l) => l,
        Err(e) => return tracing::warn!("porta locale del client non aperta: {e}"),
    };
    let Ok(port) = l.local_addr().map(|a| a.port()) else { return };
    let (g, h, k) = (f.clone(), f.clone(), f);
    let app = axum::Router::new()
        .route("/status", get(move || async move { axum::Json(lock(&g.status).clone()) }))
        .route("/busy", post(move || async move { *lock(&k.busy) = Some(Instant::now()) }))
        .route(
            "/check",
            post(move |b: String| async move {
                if b == "force" {
                    h.forced.store(true, Ordering::SeqCst);
                }
                if b == "offer" {
                    h.accepted.store(true, Ordering::SeqCst);
                    h.set(|s| s.phase = Phase::Downloading);
                }
                h.set(|s| {
                    if s.phase != Phase::Downloading && (b == "force" || s.phase != Phase::Installing) {
                        s.phase = Phase::Checking;
                    }
                });
                h.now.notify_one();
                axum::Json(lock(&h.status).clone())
            }),
        )
        .layer(axum::middleware::from_fn(|r: axum::extract::Request, next: axum::middleware::Next| async move {
            if r.headers().contains_key(HEADER) {
                next.run(r).await
            } else {
                axum::response::IntoResponse::into_response(axum::http::StatusCode::FORBIDDEN)
            }
        }));
    if let Err(e) = std::fs::write(data_dir.join(DOOR), serde_json::to_vec(&DoorFile { port }).unwrap_or_default()) {
        return tracing::warn!("porta locale del client non scritta: {e}");
    }
    let _ = axum::serve(l, app).await;
}

/// Stato del servizio di questo PC; con `check` gli si chiede di controllare
/// adesso (`force`: anche una versione che prima non si era installata).
pub async fn ask(data_dir: &Path, check: bool, force: bool) -> anyhow::Result<Status> {
    knock(data_dir, check.then_some(if force { "force" } else { "" })).await
}

/// La finestra: qui si sta lavorando, non chiudermi adesso.
pub async fn busy(data_dir: &Path) -> anyhow::Result<()> {
    door_call(data_dir, |http, base| http.post(format!("{base}/busy"))).await?;
    Ok(())
}

/// Sì alla versione proposta.
pub async fn accept(data_dir: &Path) -> anyhow::Result<Status> {
    knock(data_dir, Some("offer")).await
}

async fn knock(data_dir: &Path, post: Option<&'static str>) -> anyhow::Result<Status> {
    let r = door_call(data_dir, |http, base| match post {
        Some(b) => http.post(format!("{base}/check")).body(b),
        None => http.get(format!("{base}/status")),
    });
    Ok(serde_json::from_str(&r.await?.text().await?)?)
}

async fn door_call(data_dir: &Path, ask: impl FnOnce(&reqwest::Client, &str) -> reqwest::RequestBuilder) -> anyhow::Result<reqwest::Response> {
    let d: DoorFile = serde_json::from_slice(&std::fs::read(data_dir.join(DOOR))?)?;
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build()?;
    let base = format!("http://127.0.0.1:{}", d.port);
    Ok(ask(&http, &base).header(HEADER, "1").send().await?.error_for_status()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_tried_once_then_left_alone_for_an_hour() {
        let (own, new, t) = (Version(0, 4, 24), Version(0, 4, 25), Instant::now());
        let mut x = Tries::default();
        assert_eq!(x.decide(own, own, false, t), Todo::Nothing);
        assert_eq!(x.decide(own, new, false, t), Todo::Install);
        x.started = Some((new, t));
        // Aprire e chiudere la finestra non rilancia l'installazione.
        assert!(matches!(x.decide(own, new, false, t + Duration::from_secs(60)), Todo::Later(_)));
        assert!(matches!(x.decide(own, new, true, t + Duration::from_secs(60)), Todo::Later(_)));
        let later = t + INSTALL_LIMIT;
        x.times = 1;
        assert_eq!(x.decide(own, new, false, later), Todo::Later(attempts::pause(1)));
        // Il pulsante sì, e anche una versione diversa.
        assert_eq!(x.decide(own, Version(0, 4, 26), false, later), Todo::Install);
        assert_eq!(x.decide(own, new, true, later), Todo::Install);
        x.failed = Some((new, later + AFTER_FAILURE));
        assert!(matches!(x.decide(own, new, false, later), Todo::Later(_)));
        assert_eq!(x.decide(own, new, false, later + AFTER_FAILURE), Todo::Install);
    }

    #[test]
    fn a_broken_package_is_not_downloaded_every_five_minutes() {
        let day: u64 = (1..).map(|n| after_broken(n).as_secs()).scan(0, |t, s| { *t += s; Some(*t) }).take_while(|t| *t < 86_400).count() as u64;
        assert!(day <= 26, "{day}");
        assert_eq!(after_broken(1), Duration::from_secs(300));
    }

    #[test]
    fn a_missing_server_is_looked_for_less_and_less() {
        let first: Duration = (1..=12).map(retry_after).sum();
        assert!(first >= Duration::from_secs(50) && first <= Duration::from_secs(60), "{first:?}");
        assert_eq!(retry_after(100), Duration::from_secs(300));
    }

    #[tokio::test]
    async fn the_door_wants_its_header_and_wakes_the_service() {
        let dir = tempfile::tempdir().unwrap();
        let f = Arc::new(Follow::default());
        let t = tokio::spawn(door(f.clone(), dir.path().into()));
        while !dir.path().join(DOOR).exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        f.set(|s| s.phase = Phase::Aligned);
        assert_eq!(ask(dir.path(), false, false).await.unwrap().phase, Phase::Aligned);
        assert_eq!(ask(dir.path(), true, true).await.unwrap().phase, Phase::Checking);
        assert!(!f.accepted.load(Ordering::SeqCst));
        assert_eq!(accept(dir.path()).await.unwrap().phase, Phase::Downloading);
        assert!(f.accepted.load(Ordering::SeqCst));
        tokio::time::timeout(Duration::from_secs(1), f.now.notified()).await.expect("svegliato");
        assert!(f.forced.load(Ordering::SeqCst));
        // Chi sta preparando una stampa fa aspettare, ma non per sempre.
        f.forced.store(false, Ordering::SeqCst);
        let t0 = Instant::now();
        f.until_free(PATIENCE).await;
        assert!(t0.elapsed() < Duration::from_millis(50), "nessuno al lavoro");
        busy(dir.path()).await.unwrap();
        f.until_free(Duration::from_millis(300)).await;
        assert!(t0.elapsed() >= Duration::from_millis(300));
        assert_eq!(lock(&f.status).phase, Phase::Waiting);
        let g = f.clone();
        let w = tokio::spawn(async move { g.until_free(PATIENCE).await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!w.is_finished());
        ask(dir.path(), true, true).await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), w).await.expect("«Allinea adesso» non aspetta").unwrap();
        let d: DoorFile = serde_json::from_slice(&std::fs::read(dir.path().join(DOOR)).unwrap()).unwrap();
        let r = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("http://127.0.0.1:{}/check", d.port)).send().await.unwrap();
        assert_eq!(r.status(), 403);
        t.abort();
    }
}
