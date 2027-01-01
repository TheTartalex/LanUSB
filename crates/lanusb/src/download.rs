//! Scaricamento di un pacchetto di aggiornamento: a pezzi, su disco.
//!
//! Il file cresce come `.part` accanto a quello vero: se la rete cade (o il PC
//! si spegne) si riprende da dov'era. Prende il suo nome solo quando
//! l'impronta è quella giusta.

use lanusb_core::update::sha256_file;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Un pezzo che non arriva per tanto: collegamento morto.
const SILENCE: Duration = Duration::from_secs(60);
/// Quante volte di fila si riprende senza che arrivi niente.
const TRIES: u32 = 5;
/// Oltre al pacchetto, quello che serve a installarlo.
const ROOM: u64 = 400 << 20;

/// Errori che riprovare non cambia.
#[derive(Debug, thiserror::Error)]
enum Stop {
    #[error("{}", full(.need, .free))]
    Room { need: u64, free: u64 },
    #[error("{0}")]
    Disk(std::io::Error),
}

fn full(need: &u64, free: &u64) -> String {
    let (need, free) = (need >> 20, free >> 20);
    lanusb_core::tr!(format!("Sul disco servono {need} MB liberi per l'aggiornamento e ce ne sono {free}."), format!("The update needs {need} MB free on the disk and there are {free}."))
}

fn part(path: &Path) -> PathBuf {
    let mut n = path.as_os_str().to_owned();
    n.push(".part");
    n.into()
}

async fn sha(path: PathBuf) -> std::io::Result<String> {
    tokio::task::spawn_blocking(move || sha256_file(&path)).await.unwrap_or_else(|e| Err(std::io::Error::other(e)))
}

/// Mette in `path` il file con impronta `want`. `ask(n)` chiede i dati dal
/// byte `n` in poi; `size` è la grandezza annunciata, se si sa.
pub async fn save<F, R>(path: &Path, want: &str, size: u64, ask: F, progress: impl Fn(u8) + Send + Sync) -> anyhow::Result<()>
where
    F: Fn(u64) -> R,
    R: Future<Output = anyhow::Result<reqwest::Response>>,
{
    if sha(path.into()).await.is_ok_and(|s| s == want) {
        return Ok(());
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = part(path);
    // Un pezzo rimasto da prima può essere di un file poi ripubblicato.
    let mut old = len(&tmp) > 0;
    loop {
        let mut tries = 0;
        loop {
            let before = len(&tmp);
            match piece(&tmp, size, &ask, &progress).await {
                Ok(()) => break,
                Err(e) => {
                    let now = len(&tmp);
                    tries = if now > before { 1 } else { tries + 1 };
                    let no = e.downcast_ref::<Stop>().is_some() || e.downcast_ref::<reqwest::Error>().is_some_and(|e| e.is_status());
                    // Mai arrivato niente: lo si dice subito, chi chiama sa cos'altro provare.
                    if no || now == 0 || tries > TRIES {
                        return Err(e);
                    }
                    tracing::warn!("scaricamento interrotto a {} MB ({e:#}): riprendo", now >> 20);
                    tokio::time::sleep(Duration::from_secs(1 << tries.min(5))).await;
                }
            }
        }
        if sha(tmp.clone()).await? == want {
            std::fs::rename(&tmp, path)?;
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);
        if !std::mem::take(&mut old) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            anyhow::bail!("{}", lanusb_core::tr!(format!("{name}: impronta diversa da quella pubblicata (scaricamento rovinato o manomesso), non lo uso"), format!("{name}: checksum differs from the published one (broken or tampered download), not using it")));
        }
    }
}

fn len(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

async fn piece<F, R>(tmp: &Path, size: u64, ask: &F, progress: &impl Fn(u8)) -> anyhow::Result<()>
where
    F: Fn(u64) -> R,
    R: Future<Output = anyhow::Result<reqwest::Response>>,
{
    use std::io::Write;
    let from = len(tmp);
    // Finito la volta scorsa, e chiuso prima di controllarlo.
    if size > 0 && from == size {
        return Ok(());
    }
    let r = ask(from).await?;
    if r.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        // È già tutto qui, o il file di là è più corto: lo dirà l'impronta.
        return Ok(());
    }
    let mut r = r.error_for_status()?;
    // Chi non sa riprendere manda tutto da capo.
    let from = if r.status() == reqwest::StatusCode::PARTIAL_CONTENT { from } else { 0 };
    let left = r.content_length().filter(|n| *n > 0).unwrap_or(size.saturating_sub(from));
    let total = (from + left).max(1);
    if let Some((_, free)) = tmp.parent().and_then(crate::storage::space) {
        let need = left + if left > 1 << 20 { ROOM } else { 0 };
        if free < need {
            return Err(Stop::Room { need, free }.into());
        }
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(from > 0).write(true).truncate(from == 0).open(tmp).map_err(Stop::Disk)?;
    let mut got = from;
    while let Some(c) = tokio::time::timeout(SILENCE, r.chunk()).await.map_err(|_| anyhow::anyhow!("{}", lanusb_core::tr!("non arriva più niente", "nothing is arriving any more")))?? {
        f.write_all(&c).map_err(Stop::Disk)?;
        got += c.len() as u64;
        progress((got * 100 / total).min(100) as u8);
    }
    f.sync_all().map_err(Stop::Disk)?;
    if got < total && left > 0 {
        anyhow::bail!("{}", lanusb_core::tr!("il file non è arrivato tutto", "the file did not arrive whole"));
    }
    Ok(())
}

/// Toglie i pacchetti (interi e a metà) delle versioni che non servono più.
pub fn tidy(dir: &Path, keep: &[lanusb_core::update::Version]) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let ours = (n.starts_with("LanUSB-") || n.starts_with("lanusb_")) && e.file_type().is_ok_and(|t| t.is_file());
        let wanted = keep.iter().any(|v| lanusb_core::update::PackageTarget::ALL.iter().any(|t| n.strip_suffix(".part").unwrap_or(&n) == t.asset_name(*v)));
        if ours && !wanted {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
