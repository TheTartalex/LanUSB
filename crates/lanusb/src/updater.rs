//! Aggiornamenti del server da GitHub. I client seguono il server:
//! [`crate::follow`].
//! Regole in `lanusb_core::update`; qui scaricamento, verifica e avvio
//! dell'installazione.

use lanusb_core::attempts;
use lanusb_core::update::{self, PackageTarget, ServerDecision, UpdateMode, UpdateSettings, UpdateStatus, Version};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LAST_CHECK_FILE: &str = "update-last-check.txt";
const SETTINGS_FILE: &str = "update.json";

type Packages = std::collections::BTreeMap<PackageTarget, (String, String)>;

pub struct Updater {
    dir: PathBuf,
    settings: Mutex<UpdateSettings>,
    status: Mutex<UpdateStatus>,
    /// Pacchetti della versione nuova scaricata, non ancora installata qui.
    next: Mutex<Option<(Version, Packages)>>,
    http: reqwest::Client,
    /// API di GitHub (sostituibile nei test).
    api_base: String,
    check_now: tokio::sync::Notify,
    /// Un controllo alla volta.
    one: tokio::sync::Mutex<()>,
    /// Si sta tornando a una versione che parla in chiaro (prima della 0.5).
    to_plain: std::sync::atomic::AtomicBool,
}

impl Updater {
    pub fn new(data_dir: &Path, api_base: Option<String>) -> anyhow::Result<Arc<Self>> {
        let dir = data_dir.to_path_buf();
        let mut settings: UpdateSettings = std::fs::read(dir.join(SETTINGS_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if settings.repo.trim().eq_ignore_ascii_case(update::OLD_REPO) {
            settings.repo = update::DEFAULT_REPO.into();
        }
        let last_check = std::fs::read_to_string(dir.join(LAST_CHECK_FILE)).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let failed = attempts::settle(&dir, Version::current()).filter(|a| a.wait(lanusb_core::time::now_secs()).is_some()).map(|a| a.message());
        let status = UpdateStatus { current: Some(Version::current()), last_check, failed, ..Default::default() };
        // `packages` si riempie sotto, dai file già scaricati.
        Ok(Arc::new(Self {
            dir,
            settings: Mutex::new(settings),
            status: Mutex::new(status),
            next: Mutex::new(None),
            http: reqwest::Client::builder().user_agent("LanUSB-updater").connect_timeout(Duration::from_secs(10)).build()?,
            api_base: api_base.unwrap_or_else(|| "https://api.github.com".into()),
            check_now: tokio::sync::Notify::new(),
            one: tokio::sync::Mutex::new(()),
            to_plain: Default::default(),
        }))
        .inspect(|me: &Arc<Self>| {
            let own = me.packages_on_disk(Version::current());
            me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).packages = own;
        })
    }

    pub fn status(&self) -> UpdateStatus {
        let mut s = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let (red, has) = self.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).redacted();
        s.settings = Some(red);
        s.token_set = has;
        s
    }

    /// Nuove impostazioni. Il token: None = lascia quello che c'è, "" = togli.
    pub fn set_settings(&self, mut new: UpdateSettings) -> anyhow::Result<()> {
        let mut cur = self.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match new.token.as_deref() {
            None => new.token = cur.token.clone(),
            Some("") => new.token = None,
            Some(_) => {}
        }
        new.check_every_hours = new.check_every_hours.max(1);
        save_secret(&self.dir.join(SETTINGS_FILE), &serde_json::to_vec_pretty(&new)?)?;
        *cur = new;
        drop(cur);
        self.check_now.notify_one();
        Ok(())
    }

    pub fn request_check(&self) {
        self.check_now.notify_one();
    }

    /// Pacchetto della versione di questo principale, per le postazioni.
    pub fn package(&self, target: PackageTarget) -> Option<(PathBuf, String)> {
        let st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (name, sha) = st.packages.get(&target)?;
        Some((self.version_dir(Version::current()).join(name), sha.clone()))
    }

    fn version_dir(&self, v: Version) -> PathBuf {
        self.dir.join("updates").join(v.to_string())
    }

    /// Pacchetti già presenti su disco per una versione (impronte ricalcolate).
    fn packages_on_disk(&self, v: Version) -> std::collections::BTreeMap<PackageTarget, (String, String)> {
        let dir = self.version_dir(v);
        PackageTarget::ALL
            .into_iter()
            .filter_map(|t| {
                let name = t.asset_name(v);
                let sha = update::sha256_file(&dir.join(&name)).ok()?;
                Some((t, (name, sha)))
            })
            .collect()
    }

    fn github(&self, url: &str, accept: &str, from: u64) -> reqwest::RequestBuilder {
        let mut r = part_of(self.http.get(url).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28"), from);
        if let Some(t) = self.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).token.clone().filter(|t| !t.is_empty()) {
            r = r.bearer_auth(t);
        }
        r
    }

    /// Come `github`, ma riprova: certe reti e certi antivirus chiudono la
    /// connessione a metà. Dalla seconda volta con una connessione nuova e HTTP/1.1.
    async fn ask(&self, url: &str, accept: &str, from: u64, limit: Duration) -> anyhow::Result<reqwest::Response> {
        let mut n = 0;
        loop {
            let mut r = self.github(url, accept, from).timeout(limit).build()?;
            let sent = if n == 0 {
                self.http.execute(r).await
            } else {
                *r.version_mut() = reqwest::Version::HTTP_11;
                reqwest::Client::builder().user_agent("LanUSB-updater").connect_timeout(Duration::from_secs(10)).http1_only().build()?.execute(r).await
            };
            match sent {
                Ok(r) => return Ok(r),
                Err(e) if n < 2 => {
                    n += 1;
                    tracing::warn!("GitHub, tentativo {n}: {:#}", anyhow::Error::from(e));
                    tokio::time::sleep(Duration::from_millis(500 * n)).await;
                }
                Err(e) => {
                    tracing::warn!("GitHub non raggiunto: {:#}", anyhow::Error::from(e));
                    anyhow::bail!("{}", lanusb_core::tr!("GitHub non si raggiunge: la connessione viene chiusa o non arriva risposta. Può essere un antivirus, il firewall o la rete. LanUSB riprova da solo entro un'ora.", "GitHub cannot be reached: the connection is closed or no answer comes. It may be an antivirus, the firewall or the network. LanUSB tries again on its own within an hour."));
                }
            }
        }
    }

    /// Controlla GitHub e scarica i pacchetti della nuova versione. Che cosa
    /// c'è di nuovo si sa subito; lo scaricamento va avanti dopo.
    pub async fn check(&self) -> anyhow::Result<ServerDecision> {
        let _one = self.one.lock().await;
        self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).checking = true;
        let r = self.check_once().await;
        let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        st.checking = false;
        st.downloading = false;
        st.last_error = r.as_ref().err().map(|e| format!("{e:#}"));
        r
    }

    async fn check_once(&self) -> anyhow::Result<ServerDecision> {
        let settings = self.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let current = Version::current();
        let url = format!("{}/repos/{}/releases?per_page=20", self.api_base, settings.repo);
        let resp = self.ask(&url, "application/vnd.github+json", 0, Duration::from_secs(20)).await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND || resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            anyhow::bail!("{}", lanusb_core::tr!(format!("GitHub non mostra il repository {}: il token di sola lettura manca o è scaduto", settings.repo), format!("GitHub does not show the repository {}: the read-only token is missing or expired", settings.repo)));
        }
        let body = resp.error_for_status()?.text().await?;
        let latest = update::latest_release(&body, settings.prereleases);
        // Una versione di prova può essere più avanti dell'ultima ufficiale.
        let official = update::latest_release(&body, false).map(|r| r.version).filter(|v| *v < current);
        let decision = update::server_decision(&settings, current, latest);
        {
            let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.official = official;
            let now = lanusb_core::time::now_rfc3339();
            let _ = std::fs::write(self.dir.join(LAST_CHECK_FILE), &now);
            st.last_check = Some(now);
            st.checking = false;
            if let ServerDecision::Download(rel) = &decision {
                st.latest = Some(rel.version);
                st.notes = rel.notes.clone();
            }
        }
        if let ServerDecision::Download(rel) = &decision {
            let already = self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|(v, _)| *v == rel.version);
            if !already {
                {
                    let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    st.downloading = true;
                    st.progress = 0;
                }
                // Prima quello di questo PC: si può installare senza aspettare
                // quelli degli altri sistemi.
                if let Some(own) = PackageTarget::current() {
                    let p = self.download(rel, Some(own)).await?;
                    if !p.is_empty() {
                        *self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((rel.version, p));
                        self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).downloading = false;
                    }
                }
                let p = self.download(rel, None).await?;
                *self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((rel.version, p));
            }
            self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).downloading = false;
        }
        // Pacchetti della versione attuale per le postazioni (ad esempio dopo
        // la prima installazione), se mancano per qualche sistema. Con una
        // versione nuova pronta non servono: le postazioni passano a quella.
        let have = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).packages.len();
        if have < PackageTarget::ALL.len() && !matches!(decision, ServerDecision::Download(_)) {
            if let Some(own) = update::all_releases(&body, true).iter().find(|r| r.version == current) {
                if let Ok(p) = self.download(own, None).await {
                    self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).packages = p;
                }
            }
        }
        Ok(decision)
    }

    /// I pacchetti di una release (con `only`, quello di un solo sistema).
    async fn download(&self, rel: &update::ReleaseInfo, only: Option<PackageTarget>) -> anyhow::Result<std::collections::BTreeMap<PackageTarget, (String, String)>> {
        let sums_asset = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt").ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!(format!("la versione {} non ha SHA256SUMS.txt", rel.version), format!("version {} has no SHA256SUMS.txt", rel.version))))?;
        let sums = update::parse_sha256sums(&self.ask(&sums_asset.api_url, "application/octet-stream", 0, Duration::from_secs(30)).await?.error_for_status()?.text().await?);
        let dir = self.version_dir(rel.version);
        std::fs::create_dir_all(&dir)?;
        let mut packages = std::collections::BTreeMap::new();
        for target in PackageTarget::ALL.into_iter().filter(|t| only.is_none_or(|o| o == *t)) {
            let name = target.asset_name(rel.version);
            let Some(asset) = rel.assets.iter().find(|a| a.name == name) else { continue };
            let Some(want) = sums.get(&name) else { anyhow::bail!("{}", lanusb_core::tr!(format!("{name} senza impronta in SHA256SUMS.txt"), format!("{name} without a checksum in SHA256SUMS.txt"))) };
            let path = dir.join(&name);
            crate::download::save(
                &path,
                want,
                asset.size,
                |from| self.ask(&asset.api_url, "application/octet-stream", from, Duration::from_secs(3 * 3600)),
                |p| self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).progress = p,
            )
            .await?;
            packages.insert(target, (name, want.clone()));
        }
        // Su disco restano solo la versione attuale e quella nuova.
        let keep = [self.version_dir(Version::current()), dir.clone()];
        if let Ok(rd) = std::fs::read_dir(self.dir.join("updates")) {
            for e in rd.flatten() {
                if !keep.contains(&e.path()) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        Ok(packages)
    }

    /// Torna all'ultima versione ufficiale quando questa è più avanti. Scarica
    /// solo il pacchetto di questo sistema: agli altri PC pensa la versione
    /// ufficiale appena riparte, e intanto i client la seguono.
    pub fn go_back(self: &Arc<Self>) -> anyhow::Result<Version> {
        let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let v = st.official.ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("non c'è una versione ufficiale a cui tornare: premi prima «Controlla ora»", "there is no official version to go back to: press “Check now” first")))?;
        if st.installing {
            anyhow::bail!("{}", lanusb_core::tr!("un'installazione è già in corso", "an installation is already running"));
        }
        st.installing = true;
        st.last_error = None;
        drop(st);
        let me = self.clone();
        tokio::spawn(async move {
            let r = async {
                me.fetch_version(v).await?;
                me.to_plain.store(v < Version(0, 5, 0), std::sync::atomic::Ordering::Relaxed);
                me.install_now()
            };
            if let Err(e) = r.await {
                tracing::warn!("ritorno alla versione {v}: {e:#}");
                me.to_plain.store(false, std::sync::atomic::Ordering::Relaxed);
                *me.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                let mut st = me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                st.installing = false;
                st.last_error = Some(format!("{e:#}"));
            }
        });
        Ok(v)
    }

    /// I client vanno avvisati, finché li si sente cifrati, che dopo il
    /// riavvio questo server parlerà in chiaro.
    pub fn leaves_plain(&self) -> bool {
        self.to_plain.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Scarica e verifica il pacchetto di questo sistema per la versione `v`.
    #[doc(hidden)]
    pub async fn fetch_version(&self, v: Version) -> anyhow::Result<()> {
        let target = PackageTarget::current().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("sistema non supportato", "unsupported system")))?;
        let repo = self.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).repo.clone();
        let body = self.github(&format!("{}/repos/{repo}/releases/tags/v{v}", self.api_base), "application/vnd.github+json", 0).timeout(Duration::from_secs(20)).send().await?.error_for_status()?.text().await?;
        let rel = update::all_releases(&body, false).into_iter().find(|r| r.version == v).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!(format!("release {v} non trovata"), format!("release {v} not found"))))?;
        let p = self.download(&rel, Some(target)).await?;
        *self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((v, p));
        Ok(())
    }

    /// Installa sul principale la versione scaricata.
    pub fn install_now(self: &Arc<Self>) -> anyhow::Result<()> {
        let target = PackageTarget::current().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("sistema non supportato", "unsupported system")))?;
        let (v, name, sha) = {
            let next = self.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (v, p) = next.as_ref().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("nessun aggiornamento scaricato", "no update downloaded")))?;
            let (name, sha) = p.get(&target).cloned().ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!("nessun aggiornamento pronto per questo sistema", "no update ready for this system")))?;
            (*v, name, sha)
        };
        let path = self.version_dir(v).join(name);
        if update::sha256_file(&path)? != sha {
            anyhow::bail!("{}", lanusb_core::tr!("il pacchetto scaricato è stato modificato: non lo installo", "the downloaded package was modified: not installing it"));
        }
        tracing::info!("aggiornamento: installo {}", path.display());
        install_noted(&self.dir, target, v, &path)?;
        {
            let mut st = self.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.installing = true;
            st.waiting_for_user = false;
            st.failed = None;
        }
        // Chi installa ferma questo processo: se dopo tanto è ancora qui, non
        // è andata.
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(crate::follow::INSTALL_LIMIT).await;
            let a = attempts::settle(&me.dir, Version::current());
            let mut st = me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            st.installing = false;
            st.failed = a.map(|a| a.message());
        });
        Ok(())
    }

    /// Controllo periodico. `idle()` dice se i dispositivi sono liberi.
    pub fn spawn(self: &Arc<Self>, idle: impl Fn() -> bool + Send + Sync + 'static) -> tokio::task::JoinHandle<()> {
        let me = self.clone();
        tokio::spawn(async move {
            // Primo controllo dopo un minuto (il PC si è appena acceso).
            let mut wait = Duration::from_secs(60);
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = me.check_now.notified() => {}
                }
                let settings = me.settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                wait = Duration::from_secs(settings.check_every_hours.max(1) as u64 * 3600);
                if settings.enabled {
                    let r = me.check().await;
                    let mut st = me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    match r {
                        Ok(ServerDecision::Download(rel)) => {
                            st.last_error = None;
                            st.waiting_for_user = settings.mode == UpdateMode::Ask;
                            tracing::info!("aggiornamento disponibile: {}", rel.version);
                        }
                        Ok(_) => st.last_error = None,
                        Err(e) => {
                            tracing::warn!("controllo aggiornamenti: {e:#}");
                            st.last_error = Some(format!("{e:#}"));
                            wait = Duration::from_secs(3600).min(wait);
                        }
                    }
                }
                // Una versione che non si è installata non si ripete subito.
                let now = lanusb_core::time::now_secs();
                let tried = attempts::load(&me.dir).and_then(|a| a.wait(now).map(|w| (a.version, w)));
                if tried.is_none() {
                    me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).failed = None;
                }
                // Modalità automatica: installa appena i dispositivi sono liberi.
                let ready = {
                    let st = me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    (settings.enabled && settings.mode == UpdateMode::Automatic && !st.installing).then(|| me.next.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|(v, _)| *v).filter(|v| *v > Version::current())).flatten()
                };
                if let Some(v) = ready {
                    if let Some((_, left)) = tried.filter(|(t, _)| *t == v) {
                        wait = wait.min(left + Duration::from_secs(1));
                    } else if settings.good_hour(local_hour()) && (!settings.only_when_idle || idle()) {
                        if let Err(e) = me.install_now() {
                            me.status.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last_error = Some(format!("{e:#}"));
                        }
                    } else {
                        // Riprova tra 5 minuti.
                        wait = Duration::from_secs(300);
                    }
                }
            }
        })
    }
}

/// Dal byte `from` in poi; senza compressione, se no i byte non tornano.
fn part_of(r: reqwest::RequestBuilder, from: u64) -> reqwest::RequestBuilder {
    let r = r.header("Accept-Encoding", "identity");
    if from > 0 { r.header("Range", format!("bytes={from}-")) } else { r }
}

fn local_hour() -> u8 {
    crate::logfile::local_now().get(11..13).and_then(|h| h.parse().ok()).unwrap_or(0)
}

/// Come [`spawn_installer`], scrivendo prima che ci si sta provando.
pub(crate) fn install_noted(data_dir: &Path, target: PackageTarget, v: Version, package: &Path) -> anyhow::Result<attempts::Attempt> {
    let now = lanusb_core::time::now_secs();
    let a = attempts::begin(data_dir, v, now)?;
    // Quello di adesso: sul server in una cartella per versione, sui client insieme.
    let own = Version::current();
    let dir = lanusb_core::trust::dir(data_dir);
    let before = [dir.join(own.to_string()), dir].into_iter().map(|d| d.join(target.asset_name(own))).find(|p| p.is_file());
    if let Err(e) = spawn_installer(target, package, before.as_deref()) {
        let _ = attempts::failed(data_dir, v, attempts::Why::Files, now);
        return Err(e);
    }
    Ok(a)
}

/// Avvia l'installazione fuori da questo processo (che verrà fermato).
pub fn spawn_installer(target: PackageTarget, package: &Path, before: Option<&Path>) -> anyhow::Result<()> {
    let (program, args) = target.install_command(&package.to_string_lossy(), before.map(|p| p.to_string_lossy()).as_deref());
    let mut cmd = std::process::Command::new(&program);
    cmd.args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()?;
    Ok(())
}

/// File con dati riservati (token): solo amministratori e sistema.
pub(crate) fn save_secret(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    {
        let p = path.to_string_lossy().into_owned();
        let _ = std::process::Command::new("icacls").args([p.as_str(), "/inheritance:r", "/grant:r", "*S-1-5-18:F", "*S-1-5-32-544:F"]).output();
    }
    Ok(())
}

// ------------------------------------------------------------ postazioni

/// Pacchetto della versione `version` per `target` dalla release pubblica di
/// GitHub, verificato con SHA256SUMS.txt della stessa release, in `path`.
pub(crate) async fn package_from_github(repo: &str, version: Version, target: PackageTarget, path: &Path) -> anyhow::Result<()> {
    package_from_github_at(&github_api(), repo, version, target, path).await
}

/// Indirizzo dell'API di GitHub; nelle prove se ne usa uno finto.
fn github_api() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("LANUSB_PROVA_GITHUB") {
        return u;
    }
    "https://api.github.com".into()
}

/// La versione ufficiale più nuova di questa con il pacchetto per `target`.
pub(crate) async fn offer_from_github(repo: &str, target: PackageTarget) -> anyhow::Result<Option<Version>> {
    let http = reqwest::Client::builder().user_agent("LanUSB-updater").timeout(Duration::from_secs(20)).build()?;
    let r = http.get(format!("{}/repos/{repo}/releases?per_page=20", github_api())).header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28").send().await?;
    Ok(update::offer_instead(&r.error_for_status()?.text().await?, Version::current(), target))
}

/// Impronta ufficiale del pacchetto, dalla release pubblica: poche righe da
/// scaricare, non il pacchetto.
pub(crate) async fn official_sha(repo: &str, version: Version, target: PackageTarget) -> anyhow::Result<String> {
    let http = reqwest::Client::builder().user_agent("LanUSB-updater").timeout(Duration::from_secs(15)).build()?;
    let get = |url: &str, accept: &'static str| http.get(url).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28");
    let body = get(&format!("{}/repos/{repo}/releases/tags/v{version}", github_api()), "application/vnd.github+json").send().await?.error_for_status()?.text().await?;
    let rel = update::all_releases(&format!("[{body}]"), true).into_iter().find(|r| r.version == version).ok_or_else(|| anyhow::anyhow!("release?"))?;
    let sums = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt").ok_or_else(|| anyhow::anyhow!("SHA256SUMS.txt?"))?;
    let sums = update::parse_sha256sums(&get(&sums.api_url, "application/octet-stream").send().await?.error_for_status()?.text().await?);
    sums.get(&target.asset_name(version)).cloned().ok_or_else(|| anyhow::anyhow!("SHA256SUMS.txt?"))
}

/// Come [`package_from_github`], con l'indirizzo dell'API (per le prove).
#[doc(hidden)]
pub async fn package_from_github_at(api_base: &str, repo: &str, version: Version, target: PackageTarget, path: &Path) -> anyhow::Result<()> {
    let http = reqwest::Client::builder().user_agent("LanUSB-updater").connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(3 * 3600)).build()?;
    let get = |url: &str, accept: &'static str| http.get(url).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28");
    let body = get(&format!("{api_base}/repos/{repo}/releases/tags/v{version}"), "application/vnd.github+json").send().await?.error_for_status()?.text().await?;
    let rel = update::all_releases(&format!("[{body}]"), true).into_iter().find(|r| r.version == version).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!(format!("release {version} non trovata"), format!("release {version} not found"))))?;
    let name = target.asset_name(version);
    let sums_asset = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt").ok_or_else(|| anyhow::anyhow!("SHA256SUMS.txt?"))?;
    let asset = rel.assets.iter().find(|a| a.name == name).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!(format!("{name} non c'è nella release"), format!("{name} is not in the release"))))?;
    let sums = update::parse_sha256sums(&get(&sums_asset.api_url, "application/octet-stream").send().await?.error_for_status()?.text().await?);
    let want = sums.get(&name).ok_or_else(|| anyhow::anyhow!("{}", lanusb_core::tr!(format!("{name} senza impronta in SHA256SUMS.txt"), format!("{name} without a checksum in SHA256SUMS.txt"))))?;
    crate::download::save(path, want, asset.size, |from| { let r = part_of(get(&asset.api_url, "application/octet-stream"), from); async move { Ok(r.send().await?) } }, |_| {}).await
}
