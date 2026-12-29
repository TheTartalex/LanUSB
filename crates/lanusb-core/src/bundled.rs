//! Debian: i programmi inclusi nel pacchetto (ffmpeg, usbip, Xvfb, xdotool…).
//!
//! Il `.deb` porta una copia privata in `/usr/lib/lanusb`, con le sue
//! librerie: si installa senza Internet e un aggiornamento del sistema non
//! cambia le versioni con cui LanUSB è stato provato
//! (`packaging/debian/build-tools.sh`). Su Windows ffmpeg sta accanto al
//! programma; altrove non c'è niente di incluso.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

const ROOT: &str = "/usr/lib/lanusb";

/// `bin` prima dei programmi del sistema, `extra` dopo: per scanner e
/// stampanti contano i driver dei produttori, agganciati a quelli del sistema.
fn path_with(root: &Path, path: Option<OsString>) -> Option<OsString> {
    let (bin, extra) = (root.join("bin"), root.join("extra"));
    if !bin.is_dir() {
        return None;
    }
    let old = path.unwrap_or_else(|| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    let system: Vec<PathBuf> = std::env::split_paths(&old).filter(|d| *d != bin && *d != extra).collect();
    std::env::join_paths(std::iter::once(bin).chain(system).chain(std::iter::once(extra))).ok()
}

/// Mette i programmi inclusi nel PATH di questo processo (e di quelli che
/// apre). Da chiamare all'avvio, prima di creare altri thread.
pub fn init() {
    if let Some(p) = cfg!(target_os = "linux").then(|| path_with(Path::new(ROOT), std::env::var_os("PATH"))).flatten() {
        std::env::set_var("PATH", p);
    }
}

/// Un programma incluso, se il pacchetto lo porta.
pub fn tool(name: &str) -> Option<PathBuf> {
    cfg!(target_os = "linux").then(|| Path::new(ROOT).join("bin").join(name)).filter(|p| p.is_file())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn included_programs_come_first_and_drivers_last() {
        let d = tempfile::tempdir().unwrap();
        // Senza la cartella (compilato da sé, Docker) non cambia niente.
        assert_eq!(path_with(d.path(), Some("/usr/bin".into())), None);
        std::fs::create_dir(d.path().join("bin")).unwrap();
        let r = d.path().display();
        let want = OsString::from(format!("{r}/bin:/usr/bin:/bin:{r}/extra"));
        let once = path_with(d.path(), Some("/usr/bin:/bin".into())).unwrap();
        assert_eq!(once, want);
        // Un processo aperto da LanUSB lo eredita: le voci non si ripetono.
        assert_eq!(path_with(d.path(), Some(once)).unwrap(), want);
    }
}
