//! Scrittura dei file di LanUSB.

use std::io::Write;
use std::path::Path;

/// Scrive `data` in `path` senza mai lasciare un file a metà: prima un file
/// temporaneo nella stessa cartella (scritto fino in fondo sul disco), poi
/// lo scambio con quello vecchio. Se qualcosa va storto (disco pieno,
/// spegnimento) resta la versione di prima. Su Unix il file nuovo prende i
/// permessi di quello vecchio (se non c'era: solo il proprietario).
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let r = (|| {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        // Un file nuovo nasce leggibile solo dal proprietario (c'è anche il
        // token dell'API locale): mai visibile ad altri nemmeno per un attimo.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        #[cfg(unix)]
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn beside(path: &Path, ext: &str) -> std::path::PathBuf {
    path.with_file_name(format!("{}.{ext}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()))
}

/// La copia buona che [`read_kept`] e [`write_kept`] tengono accanto al file.
pub fn spare(path: &Path) -> std::path::PathBuf {
    beside(path, "bak")
}

/// Legge un file che non si può perdere (chiave, client, dispositivi). Se è
/// rovinato (corrente saltata, disco guasto) torna la copia buona, e quello
/// rovinato resta accanto con `.broken`. Un file che non c'è resta un file che
/// non c'è: chi lo cancella apposta riparte da zero.
pub fn read_kept<T>(path: &Path, parse: impl Fn(&[u8]) -> Option<T>) -> std::io::Result<T> {
    let bak = spare(path);
    for turn in 0.. {
        let b = std::fs::read(path)?;
        if let Some(v) = parse(&b) {
            let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            if when(&bak) < when(path) {
                // Chi non può scrivere qui (un utente normale) ne fa a meno.
                let _ = std::fs::copy(path, &bak);
            }
            return Ok(v);
        }
        // Forse un altro programma lo sta scrivendo adesso.
        if turn == 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let _ = std::fs::copy(path, beside(path, "broken"));
    let name = path.display();
    match std::fs::read(&bak).ok().and_then(|b| parse(&b).map(|v| (b, v))) {
        Some((b, v)) => {
            tracing::error!("{name} era rovinato: ripresa la copia buona");
            let _ = write_atomic(path, &b);
            Ok(v)
        }
        None => {
            tracing::error!("{name} è rovinato e non c'è una copia buona");
            Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{name}: {}", crate::tr!("file rovinato", "damaged file"))))
        }
    }
}

/// [`write_atomic`], più la copia che serve a [`read_kept`].
pub fn write_kept(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_atomic(path, data)?;
    if let Err(e) = write_atomic(&spare(path), data) {
        tracing::debug!("copia di {}: {e}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn damaged_file_comes_back() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("conf.json");
        let read = || super::read_kept(&p, |b| serde_json::from_slice::<Vec<u8>>(b).ok());
        assert_eq!(read().unwrap_err().kind(), std::io::ErrorKind::NotFound);
        super::write_kept(&p, b"[1,2]").unwrap();
        for bad in [&b""[..], b"[1,", &[0; 20]] {
            std::fs::write(&p, bad).unwrap();
            assert_eq!(read().unwrap(), [1, 2]);
            assert_eq!(std::fs::read(&p).unwrap(), b"[1,2]", "rimesso a posto");
            assert_eq!(std::fs::read(d.path().join("conf.json.broken")).unwrap(), bad, "quello rovinato resta da guardare");
        }
        // Scritto da una versione di prima, senza copia: nasce alla lettura.
        let _ = std::fs::remove_file(super::spare(&p));
        read().unwrap();
        std::fs::write(&p, b"{").unwrap();
        assert_eq!(read().unwrap(), [1, 2]);
        // Cancellato apposta: non risorge.
        std::fs::remove_file(&p).unwrap();
        assert!(read().is_err());
        // Rovinati tutti e due: lo dice.
        std::fs::write(&p, b"{").unwrap();
        std::fs::write(super::spare(&p), b"{").unwrap();
        assert_eq!(read().unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn replaces_whole_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sub/conf.json");
        super::write_atomic(&p, b"uno").unwrap();
        super::write_atomic(&p, b"due").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"due");
        // Nessun temporaneo rimasto.
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
            super::write_atomic(&p, b"tre").unwrap();
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}
