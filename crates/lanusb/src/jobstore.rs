//! Le stampe in coda sopravvivono al riavvio del server.
//!
//! Le foto stanno già nella cartella dei lavori; qui si scrive accanto chi le
//! ha mandate e come vanno stampate (`queue.json`). Alla partenza quelle che
//! aspettavano tornano in coda. Quella che stava uscendo no: non si sa se è
//! uscita, e rifarla da soli vorrebbe dire stamparla due volte. Resta in elenco
//! come non riuscita, con il perché.

use crate::pool::Loaded;
use lanusb_core::autoshare::print::PrintSettings;
use lanusb_core::model::{DeviceKey, Priority};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Dopo tre giorni una stampa dimenticata non esce più da sola.
const KEEP_MS: u64 = 72 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub id: uuid::Uuid,
    pub device: DeviceKey,
    pub device_name: String,
    pub client: String,
    #[serde(default)]
    pub priority: Priority,
    /// Nome del file nella cartella dei lavori.
    pub file: String,
    pub name: String,
    pub settings: PrintSettings,
    #[serde(default)]
    pub paper: Option<Loaded>,
    #[serde(default)]
    pub sheets: u32,
    #[serde(default)]
    pub once: Option<String>,
    /// Già data alla stampante.
    #[serde(default)]
    pub running: bool,
    /// Quando è arrivata (millisecondi dal 1970).
    #[serde(default)]
    pub at: u64,
}

pub struct Store {
    path: PathBuf,
    last: Mutex<Vec<Saved>>,
}

impl Store {
    /// Le stampe rimaste nella cartella `dir`, con il loro file. Tutto il resto
    /// (scansioni finite, file senza padrone) si butta.
    pub fn open(dir: &Path, now: u64) -> std::io::Result<(Self, Vec<Saved>)> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("queue.json");
        let mut left: Vec<Saved> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).map_err(|e| tracing::warn!("coda di stampa salvata illeggibile: {e}")).ok()).unwrap_or_default();
        left.retain(|s| {
            // Solo un nome: niente percorsi verso altre cartelle.
            let plain = Path::new(&s.file).file_name().is_some_and(|n| n == s.file.as_str());
            let old = now.saturating_sub(s.at) > KEEP_MS;
            if old {
                tracing::warn!("stampa «{}» di {} in coda da più di tre giorni: eliminata", s.name, s.client);
            }
            plain && !old && dir.join(&s.file).is_file()
        });
        for e in std::fs::read_dir(dir)?.flatten() {
            let name = e.file_name();
            if name != "queue.json" && !left.iter().any(|s| name == s.file.as_str()) {
                let p = e.path();
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        }
        Ok((Self { path, last: Mutex::new(Vec::new()) }, left))
    }

    /// Scrive la coda di adesso, se è cambiata. `list` si chiede con il
    /// lucchetto in mano: tra due salvataggi insieme vince il più recente.
    pub fn save(&self, list: impl FnOnce() -> Vec<Saved>) {
        let mut last = self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = list();
        if *last == now {
            return;
        }
        let r = serde_json::to_vec(&now).map_err(std::io::Error::other).and_then(|b| lanusb_core::fsutil::write_atomic(&self.path, &b));
        match r {
            Ok(()) => *last = now,
            Err(e) => tracing::warn!("coda di stampa non salvata: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(file: &str, at: u64) -> Saved {
        Saved {
            id: uuid::Uuid::new_v4(),
            device: DeviceKey("k".into()),
            device_name: "Stampante".into(),
            client: "BANCO-1".into(),
            priority: Priority::default(),
            file: file.into(),
            name: "foto.jpg".into(),
            settings: PrintSettings::default(),
            paper: Some(Loaded::roll(152, Some("satin"))),
            sheets: 2,
            once: None,
            running: false,
            at,
        }
    }

    #[test]
    fn only_good_prints_come_back() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("jobs");
        let now = 10 * KEEP_MS;
        let (s, left) = Store::open(&dir, now).unwrap();
        assert!(left.is_empty());
        for f in ["a.jpg", "vecchia.jpg", "orfana.jpg"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        std::fs::write(t.path().join("fuori.jpg"), b"x").unwrap();
        let good = one("a.jpg", now - 1000);
        s.save(|| vec![good.clone(), one("vecchia.jpg", now - KEEP_MS - 1), one("sparita.jpg", now), one("../fuori.jpg", now)]);
        let (_, left) = Store::open(&dir, now).unwrap();
        assert_eq!(left, vec![good]);
        assert!(dir.join("a.jpg").exists() && !dir.join("orfana.jpg").exists() && !dir.join("vecchia.jpg").exists());
        assert!(t.path().join("fuori.jpg").exists());
        // Rovinata: si riparte da vuota, senza fermare il server.
        std::fs::write(dir.join("queue.json"), b"{mezzo").unwrap();
        assert!(Store::open(&dir, now).unwrap().1.is_empty());
    }
}
