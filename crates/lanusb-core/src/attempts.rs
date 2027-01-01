//! Tentativi di aggiornamento, scritti su disco.
//!
//! L'installazione ferma e riavvia LanUSB: se non riesce e non se ne tiene
//! nota, alla ripartenza si ricomincia da capo, senza fine. Qui resta scritto
//! quale versione si è provata, quante volte e com'è finita. Il file sta
//! nella cartella dei pacchetti, dove scrivono solo amministratori e sistema.

use crate::update::Version;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILE: &str = "tentativi.json";

/// Perché non è riuscito (lo scrive chi installa).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// Non è arrivato in fondo: PC spento, installazione interrotta.
    #[default]
    Unknown,
    /// Il programma nuovo non si apre su questo PC.
    Test,
    /// Si apre, ma il servizio non risponde.
    Start,
    /// File che non si riescono a sostituire.
    Files,
    /// Disco pieno.
    Disk,
}

impl Why {
    pub fn parse(s: &str) -> Self {
        serde_json::from_value(s.into()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    pub version: Version,
    pub times: u32,
    /// Ultima volta (secondi dal 1970).
    pub at: u64,
    /// Avviata e non ancora finita.
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub why: Why,
}

/// Quanto si aspetta dopo `times` fallimenti di fila: un'ora, sei, un giorno.
pub fn pause(times: u32) -> Duration {
    Duration::from_secs(3600 * match times {
        0 | 1 => 1,
        2 => 6,
        _ => 24,
    })
}

fn file(data_dir: &Path) -> PathBuf {
    crate::trust::dir(data_dir).join(FILE)
}

pub fn load(data_dir: &Path) -> Option<Attempt> {
    serde_json::from_slice(&std::fs::read(file(data_dir)).ok()?).ok()
}

fn store(data_dir: &Path, a: &Attempt) -> std::io::Result<()> {
    std::fs::create_dir_all(crate::trust::dir(data_dir))?;
    crate::fsutil::write_atomic(&file(data_dir), &serde_json::to_vec(a)?)
}

/// Sta per partire l'installazione di `v`.
pub fn begin(data_dir: &Path, v: Version, now: u64) -> std::io::Result<Attempt> {
    let times = load(data_dir).filter(|a| a.version == v).map_or(0, |a| a.times) + 1;
    let a = Attempt { version: v, times, at: now, running: true, why: Why::Unknown };
    store(data_dir, &a)?;
    Ok(a)
}

/// L'installazione di `v` non è riuscita.
pub fn failed(data_dir: &Path, v: Version, why: Why, now: u64) -> std::io::Result<Attempt> {
    let times = match load(data_dir).filter(|a| a.version == v) {
        Some(a) if a.running => a.times,
        Some(a) => a.times + 1,
        None => 1,
    };
    let a = Attempt { version: v, times, at: now, running: false, why };
    store(data_dir, &a)?;
    Ok(a)
}

/// Alla partenza: se la versione provata è questa è andata bene e la nota si
/// toglie; se no il tentativo è fallito, e si restituisce.
pub fn settle(data_dir: &Path, own: Version) -> Option<Attempt> {
    let mut a = load(data_dir)?;
    if a.version == own {
        let _ = std::fs::remove_file(file(data_dir));
        return None;
    }
    if a.running {
        a.running = false;
        let _ = store(data_dir, &a);
    }
    Some(a)
}

impl Attempt {
    /// Quanto manca prima di riprovare da soli (None: si può). Con l'orologio
    /// del PC tornato indietro non si resta fermi.
    pub fn wait(&self, now: u64) -> Option<Duration> {
        if self.running {
            return None;
        }
        let gone = Duration::from_secs(now.checked_sub(self.at)?);
        pause(self.times).checked_sub(gone).filter(|d| !d.is_zero())
    }

    pub fn message(&self) -> String {
        let v = self.version;
        let why = match self.why {
            Why::Unknown => crate::tr!("L'installazione non è arrivata in fondo.", "The installation did not finish."),
            Why::Test => crate::tr!("Il programma nuovo non si apre su questo PC: è rimasto quello di prima.", "The new program does not open on this PC: the previous one is still in place."),
            Why::Start => crate::tr!("Il programma nuovo non rispondeva: è stato rimesso quello di prima.", "The new program did not answer: the previous one was put back."),
            Why::Files => crate::tr!("Alcuni file non si potevano sostituire: è rimasto il programma di prima.", "Some files could not be replaced: the previous program is still in place."),
            Why::Disk => crate::tr!("Sul disco non c'è abbastanza spazio.", "There is not enough space on the disk."),
        };
        let next = match pause(self.times).as_secs() / 3600 {
            1 => crate::tr!("LanUSB riprova da solo tra un'ora.", "LanUSB tries again on its own in an hour."),
            6 => crate::tr!("LanUSB riprova da solo tra sei ore.", "LanUSB tries again on its own in six hours."),
            _ => crate::tr!("LanUSB riprova da solo domani.", "LanUSB tries again on its own tomorrow."),
        };
        format!("{} {why} {next}", crate::tr!(format!("L'aggiornamento alla {v} non è riuscito."), format!("The update to {v} did not work.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_update_is_not_repeated_forever() {
        let d = tempfile::tempdir().unwrap();
        let (own, new) = (Version(0, 5, 0), Version(0, 5, 1));
        assert!(settle(d.path(), own).is_none());
        // Ogni riavvio del servizio, per un giorno: quante volte si riprova.
        let (mut now, mut done) = (1_000_000u64, 0);
        let end = now + 86_400;
        while now < end {
            if settle(d.path(), own).and_then(|a| a.wait(now)).is_none() {
                begin(d.path(), new, now).unwrap();
                done += 1;
            }
            now += 120;
        }
        assert_eq!(done, 3, "subito, dopo un'ora, dopo altre sei");
        let a = settle(d.path(), own).unwrap();
        assert!(a.message().contains("0.5.1"));
        // Una versione diversa riparte da capo, e quella riuscita cancella tutto.
        assert_eq!(begin(d.path(), Version(0, 5, 2), now).unwrap().times, 1);
        assert!(settle(d.path(), Version(0, 5, 2)).is_none());
        assert!(load(d.path()).is_none());
    }

    #[test]
    fn who_installs_says_why_and_counts_once() {
        let d = tempfile::tempdir().unwrap();
        let v = Version(0, 5, 1);
        begin(d.path(), v, 100).unwrap();
        let a = failed(d.path(), v, Why::parse("start"), 160).unwrap();
        assert_eq!((a.times, a.why, a.running), (1, Why::Start, false));
        assert_eq!(a.wait(160), Some(Duration::from_secs(3600)));
        assert_eq!(a.wait(160 + 3600), None);
        assert_eq!(a.wait(10), None, "orologio indietro");
        // Un servizio vecchio che non tiene nota: conta chi installa.
        assert_eq!(failed(d.path(), v, Why::Start, 300).unwrap().times, 2);
        assert_eq!(Why::parse("boh"), Why::Unknown);
    }
}
