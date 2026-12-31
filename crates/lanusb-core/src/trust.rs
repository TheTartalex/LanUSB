//! Di quali server ci si fida per gli aggiornamenti, e la cartella dei
//! pacchetti che solo gli amministratori possono toccare.
//!
//! `servers.json` lo può cambiare chiunque usi il PC (l'abbinamento si fa
//! dalla finestra). Per quello che poi gira da amministratore non basta: un
//! virus arrivato come utente normale ci scriverebbe il suo server e si
//! farebbe installare. L'elenco qui è nella cartella chiusa a chiave.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FILE: &str = "fidati.json";

/// Cartella dei pacchetti: scrivono solo amministratori e sistema.
pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updates")
}

/// Prepara la cartella chiusa. Va chiamata dal servizio, prima di leggere o
/// scrivere pacchetti.
pub fn lock_dir(data_dir: &Path) -> std::io::Result<()> {
    let d = dir(data_dir);
    // Un collegamento messo lì apposta porterebbe altrove i permessi.
    if std::fs::symlink_metadata(&d).is_ok_and(|m| !m.is_dir() || m.file_type().is_symlink() || is_junction(&m)) {
        std::fs::remove_file(&d).or_else(|_| std::fs::remove_dir(&d))?;
    }
    std::fs::create_dir_all(&d)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let run = |args: &[&str]| std::process::Command::new("icacls").args(args).creation_flags(0x0800_0000).output();
        let p = d.to_string_lossy().into_owned();
        // S-1-5-18 = sistema, S-1-5-32-544 = amministratori, S-1-5-32-545 = utenti.
        run(&[&p, "/setowner", "*S-1-5-32-544", "/T", "/C", "/L", "/Q"])?;
        run(&[&p, "/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/Q"])?;
        run(&[&format!("{p}\\*"), "/reset", "/T", "/C", "/L", "/Q"])?;
    }
    Ok(())
}

#[cfg(windows)]
fn is_junction(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_junction(_: &std::fs::Metadata) -> bool {
    false
}

fn read(data_dir: &Path) -> Option<BTreeMap<String, String>> {
    serde_json::from_slice(&std::fs::read(dir(data_dir).join(FILE)).ok()?).ok()
}

fn write(data_dir: &Path, list: &BTreeMap<String, String>) -> std::io::Result<()> {
    std::fs::write(dir(data_dir).join(FILE), serde_json::to_vec_pretty(list)?)
}

/// La prima volta (aggiornamento alla 0.5) ci si fida dei server già
/// abbinati: distribuivano aggiornamenti anche prima.
pub fn start(data_dir: &Path) -> std::io::Result<()> {
    lock_dir(data_dir)?;
    if !dir(data_dir).join(FILE).exists() {
        let known = crate::identity::KnownServers::load(data_dir);
        write(data_dir, &known.servers.into_iter().map(|s| (s.id, s.public_key)).collect())?;
    }
    Ok(())
}

pub fn is_trusted(data_dir: &Path, id: &str, public_key: &str) -> bool {
    read(data_dir).is_some_and(|l| l.get(id).is_some_and(|k| k == public_key))
}

/// Da amministratore: da ora gli aggiornamenti di questo server valgono
/// anche quando non si possono confrontare con quelli ufficiali.
pub fn trust(data_dir: &Path, id: &str) -> std::io::Result<()> {
    lock_dir(data_dir)?;
    let known = crate::identity::KnownServers::load(data_dir);
    let k = known.get(id).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, crate::tr!("server non abbinato", "server not paired")))?;
    let mut l = read(data_dir).unwrap_or_default();
    l.insert(k.id.clone(), k.public_key.clone());
    write(data_dir, &l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{KnownServer, KnownServers};

    fn add(d: &Path, id: &str, key: &str) {
        let mut k = KnownServers::load(d);
        k.upsert(KnownServer { id: id.into(), public_key: key.into(), name: "PC-SERVER".into(), last_addr: "192.0.2.2:7340".into(), last_seen: String::new(), secure: false, plain_until: 0, to_check: String::new() });
        k.save().unwrap();
    }

    #[test]
    fn a_new_name_in_the_users_list_is_not_trust() {
        let d = tempfile::tempdir().unwrap();
        add(d.path(), "A", "aa");
        start(d.path()).unwrap();
        assert!(is_trusted(d.path(), "A", "aa"), "abbinato prima della 0.5");
        // Aggiunto dopo, da chiunque: no, finché un amministratore non lo dice.
        add(d.path(), "B", "bb");
        start(d.path()).unwrap();
        assert!(!is_trusted(d.path(), "B", "bb"));
        trust(d.path(), "B").unwrap();
        assert!(is_trusted(d.path(), "B", "bb") && !is_trusted(d.path(), "B", "cc"));
        assert!(trust(d.path(), "C").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_link_is_removed() {
        let (d, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::os::unix::fs::symlink(other.path(), dir(d.path())).unwrap();
        start(d.path()).unwrap();
        assert!(!std::fs::symlink_metadata(dir(d.path())).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_dir(other.path()).unwrap().count(), 0);
    }
}
