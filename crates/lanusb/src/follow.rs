//! Un client segue la versione del suo server, senza chiederla di continuo.
//!
//! Si controlla quando LanUSB parte, quando si apre e si chiude la finestra,
//! con «Allinea adesso» e quando il server torna dopo un aggiornamento. Tra
//! una volta e l'altra il servizio tiene aperta una sola richiesta: il server
//! risponde quando sta per riavviarsi, e se il collegamento cade ce ne si
//! accorge comunque.

use crate::client::ApiClient;
use crate::updater::{package_from_github, spawn_installer};
use lanusb_core::update::{self, PackageTarget, Version};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Quanto dura la richiesta tenuta aperta.
pub const HOLD: Duration = Duration::from_secs(600);
/// Dopo tanto un'installazione avviata e mai arrivata in fondo è fallita.
const INSTALL_LIMIT: Duration = Duration::from_secs(900);
/// Dopo un fallimento la stessa versione si ritenta da sola più tardi.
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
    Installing,
    /// Il server non risponde (o non ce n'è uno abbinato).
    Offline,
    Failed,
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
    failed: Option<(Version, Instant)>,
}

impl Tries {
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
                self.failed = Some((v, now));
            }
        }
        if let Some((_, t)) = self.failed.filter(|(v, _)| *v == server) {
            let gone = now.saturating_duration_since(t);
            if gone < AFTER_FAILURE {
                return Todo::Later(AFTER_FAILURE - gone);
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

#[derive(Default)]
struct Follow {
    status: Mutex<Status>,
    now: tokio::sync::Notify,
    forced: AtomicBool,
}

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

    /// Un controllo. `Ok(None)`: versione uguale, si può restare in attesa.
    async fn check(&self, data_dir: &Path, tries: &mut Tries) -> anyhow::Result<(ApiClient, Option<Duration>)> {
        let forced = self.forced.swap(false, Ordering::SeqCst);
        // Il server predefinito, ritrovato anche se ha cambiato indirizzo.
        let api = crate::net::Connector::system().connect(None).await?;
        let info = api.info().await?;
        let server = Version::parse(&info.version).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("versione del server illeggibile", "unreadable server version")))?;
        let own = Version::current();
        self.set(|s| {
            s.server = Some(server.to_string());
            s.server_name = Some(info.name.clone());
            s.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        });
        match tries.decide(own, server, forced, Instant::now()) {
            Todo::Nothing => {
                self.set(|s| (s.phase, s.error) = (Phase::Aligned, None));
                Ok((api, None))
            }
            Todo::Later(t) => {
                let failed = tries.failed.is_some();
                self.set(|s| {
                    if failed {
                        s.phase = Phase::Failed;
                        s.error.get_or_insert_with(|| lanusb_core::tr!("l'installazione non è arrivata in fondo", "the installation did not finish").into());
                    } else {
                        s.phase = Phase::Installing;
                    }
                });
                Ok((api, Some(t)))
            }
            Todo::Install => {
                tracing::info!("versione del server diversa (qui {own}, server {server}): mi allineo");
                self.set(|s| (s.phase, s.error) = (Phase::Downloading, None));
                match fetch_and_install(&api, data_dir, server).await {
                    Ok(()) => {
                        tries.started = Some((server, Instant::now()));
                        self.set(|s| s.phase = Phase::Installing);
                        Ok((api, Some(INSTALL_LIMIT)))
                    }
                    Err(e) => {
                        tracing::warn!("allineamento alla versione {server}: {e:#}");
                        self.set(|s| (s.phase, s.error) = (Phase::Failed, Some(format!("{e:#}"))));
                        // Rete caduta a metà: si ritenta presto, non all'infinito.
                        Ok((api, Some(Duration::from_secs(300))))
                    }
                }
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
    let mut tries = Tries::default();
    let mut misses = 0;
    loop {
        match f.check(data_dir, &mut tries).await {
            Ok((_, Some(t))) => {
                misses = 0;
                f.rest(t).await;
            }
            Ok((api, None)) => {
                misses = 0;
                hold(f, &api).await;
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
async fn hold(f: &Follow, api: &ApiClient) {
    loop {
        let r = tokio::select! {
            r = api.update_wait(HOLD) => r,
            _ = f.now.notified() => return,
        };
        match r {
            // Tempo scaduto e niente di nuovo.
            Ok(Some(false)) => {}
            // Sta per riavviarsi: un attimo e si va a vedere com'è tornato.
            Ok(Some(true)) => {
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

/// Pacchetto della versione `v`: prima dal server; se non riesce (pacchetto
/// mancante, rete lenta, impronta diversa) la stessa versione da GitHub.
async fn fetch_and_install(api: &ApiClient, data_dir: &Path, v: Version) -> anyhow::Result<()> {
    let target = PackageTarget::current().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("sistema non supportato", "unsupported system")))?;
    let mut repo = update::DEFAULT_REPO.to_string();
    let from_server = async {
        let status = api.update_status().await?;
        if let Some(r) = status.settings.as_ref().map(|s| s.repo.trim()).filter(|r| !r.is_empty()) {
            repo = r.to_string();
        }
        let (_, sha) = status.packages.get(&target).cloned().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("il server non ha il pacchetto per questo sistema", "the server does not have the package for this system")))?;
        let bytes = api.update_package(target).await?;
        if update::sha256_hex(&bytes) != sha {
            anyhow::bail!("{}", lanusb_core::tr!("pacchetto ricevuto dal server con impronta diversa: scartato", "package received from the server with a different checksum: discarded"));
        }
        anyhow::Ok(bytes)
    };
    let bytes = match from_server.await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("allineamento: dal server non riuscito ({e:#}), scarico la versione {v} da GitHub");
            package_from_github(&repo, v, target).await.map_err(|g| anyhow::anyhow!("server: {e:#}; GitHub: {g:#}"))?
        }
    };
    let dir = data_dir.join("updates");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(target.asset_name(v));
    std::fs::write(&path, &bytes)?;
    spawn_installer(target, &path)
}

// ------------------------------------------------- la finestra chiede al servizio

#[derive(Serialize, Deserialize)]
struct DoorFile {
    port: u16,
}

/// Porta solo locale: da qui la finestra legge lo stato e chiede un
/// controllo. Non si può scegliere cosa installare: solo «guarda adesso».
async fn door(f: Arc<Follow>, data_dir: PathBuf) {
    use axum::routing::{get, post};
    let l = match tokio::net::TcpListener::bind(("127.0.0.1", 0)).await {
        Ok(l) => l,
        Err(e) => return tracing::warn!("porta locale del client non aperta: {e}"),
    };
    let Ok(port) = l.local_addr().map(|a| a.port()) else { return };
    let (g, h) = (f.clone(), f);
    let app = axum::Router::new()
        .route("/status", get(move || async move { axum::Json(lock(&g.status).clone()) }))
        .route(
            "/check",
            post(move |b: String| async move {
                if b == "force" {
                    h.forced.store(true, Ordering::SeqCst);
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
    let d: DoorFile = serde_json::from_slice(&std::fs::read(data_dir.join(DOOR))?)?;
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build()?;
    let base = format!("http://127.0.0.1:{}", d.port);
    let r = if check { http.post(format!("{base}/check")).body(if force { "force" } else { "" }) } else { http.get(format!("{base}/status")) };
    Ok(serde_json::from_str(&r.header(HEADER, "1").send().await?.error_for_status()?.text().await?)?)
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
        assert_eq!(x.decide(own, new, false, later), Todo::Later(AFTER_FAILURE));
        // Il pulsante sì, e anche una versione diversa.
        assert_eq!(x.decide(own, Version(0, 4, 26), false, later), Todo::Install);
        assert_eq!(x.decide(own, new, true, later), Todo::Install);
        x.failed = Some((new, later));
        assert_eq!(x.decide(own, new, false, later + AFTER_FAILURE), Todo::Install);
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
        tokio::time::timeout(Duration::from_secs(1), f.now.notified()).await.expect("svegliato");
        assert!(f.forced.load(Ordering::SeqCst));
        let d: DoorFile = serde_json::from_slice(&std::fs::read(dir.path().join(DOOR)).unwrap()).unwrap();
        let r = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("http://127.0.0.1:{}/check", d.port)).send().await.unwrap();
        assert_eq!(r.status(), 403);
        t.abort();
    }
}
