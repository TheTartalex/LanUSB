//! **Stampe fatte da chi usa il PC** (Windows).
//!
//! Il servizio stampa come SYSTEM. Va bene per le stampanti su una porta USB o
//! di rete, ma i driver delle Epson SureLab stampano su una porta che è una
//! cartella (`C:\ProgramData\EPSON\…\PORT1`): lì il lavoro del servizio si
//! ferma con «errore» prima ancora che il driver cominci, mentre quello di un
//! programma aperto da chi usa il PC esce. Per queste code, e per quelle
//! collegate da un altro PC, la stampa parte quindi dalla sua sessione:
//!
//! ```text
//! servizio ── foto ──▶ lanusb user-print CODA TITOLO IMPOSTAZIONI TIPO
//! ```
//!
//! Se nessuno ha fatto l'accesso si prova comunque dal servizio.

use lanusb_core::autoshare::print::{PrintSettings, PrintSink as _, WindowsPrintSink};
use lanusb_core::tr;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Codici d'uscita dell'aiutante: stampa rifiutata, o aiutante non partito
/// (3–5, vedi [`crate::usersession`]).
const REFUSED: i32 = 10;

/// Una porta che è un file o una stampante di un altro PC.
fn needs_user(port: &str) -> bool {
    port.contains('\\')
}

/// Stampa dalla sessione di chi usa il PC. `None`: per questa coda non serve,
/// o non si può, e si stampa da qui.
pub fn submit(queue: &str, file: &Path, title: &str, s: &PrintSettings) -> Option<Result<String, String>> {
    if !cfg!(windows) || lanusb_core::spooler::windows_queue_state(queue).is_some_and(|q| !needs_user(&q.port)) {
        return None;
    }
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let args = [crate::usersession::PRINT, queue, title, &serde_json::to_string(s).ok()?, ext].map(str::to_string);
    let Some((exe, args)) = crate::usersession::wrap_stdin(&std::env::current_exe().ok()?, &args) else {
        tracing::info!("coda «{queue}»: nessuno ha fatto l'accesso a questo PC, stampa dal servizio");
        return None;
    };
    match run(&exe, &args, file) {
        Ok((Some(0), _)) => {
            tracing::info!("coda «{queue}»: stampa mandata dalla sessione di chi usa il PC");
            Some(Ok(title.to_string()))
        }
        Ok((Some(REFUSED), e)) => Some(Err(e)),
        Ok((code, e)) => {
            tracing::warn!("coda «{queue}»: stampa dalla sessione dell'utente non riuscita ({code:?}) {e}: si prova dal servizio");
            None
        }
        Err(e) => {
            tracing::warn!("coda «{queue}»: stampa dalla sessione dell'utente non partita: {e}");
            None
        }
    }
}

fn run(exe: &Path, args: &[String], file: &Path) -> std::io::Result<(Option<i32>, String)> {
    let mut f = std::fs::File::open(file)?;
    let mut c = Command::new(exe);
    c.args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    let mut child = c.spawn()?;
    let feed = child.stdin.take().map(|mut i| std::thread::spawn(move || std::io::copy(&mut f, &mut i)));
    let out = child.wait_with_output()?;
    if let Some(t) = feed {
        let _ = t.join();
    }
    Ok((out.status.code(), String::from_utf8_lossy(&out.stderr).trim().to_string()))
}

/// Nella sessione dell'utente: `CODA TITOLO IMPOSTAZIONI TIPO`, con la foto
/// nello standard input.
pub(crate) fn here(a: &[String]) -> i32 {
    let done = || -> Result<(), String> {
        let s: PrintSettings = serde_json::from_str(&a[2]).map_err(|e| e.to_string())?;
        let ext: String = a[3].chars().filter(char::is_ascii_alphanumeric).take(8).collect();
        let mut t = tempfile::Builder::new().prefix("lanusb-").suffix(&format!(".{ext}")).tempfile().map_err(|e| e.to_string())?;
        let n = std::io::copy(&mut std::io::stdin().lock(), &mut t).map_err(|e| e.to_string())?;
        t.flush().map_err(|e| e.to_string())?;
        if n == 0 {
            return Err(tr!("la foto non è arrivata", "the photo did not arrive").into());
        }
        // Chiuso (ma non ancora cancellato): il driver lo apre da solo.
        let t = t.into_temp_path();
        WindowsPrintSink.submit(&a[0], &t, &a[1], &s).map(drop).map_err(|e| e.to_string())
    };
    match done() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            REFUSED
        }
    }
}

/// Gli errori di stampa scritti da Windows nell'ultimo giorno, dal più
/// recente: un testo XML per ognuno.
pub fn windows_errors() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let mut c = Command::new("wevtutil");
    c.args(["qe", "Microsoft-Windows-PrintService/Admin", "/q:*[System[TimeCreated[timediff(@SystemTime) <= 86400000]]]", "/c:40", "/rd:true", "/f:xml"]).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let Ok(o) = c.output() else { return Vec::new() };
    split(&String::from_utf8_lossy(&o.stdout))
}

fn split(xml: &str) -> Vec<String> {
    xml.split("<Event ").skip(1).map(|e| format!("<Event {}", e.split_whitespace().collect::<Vec<_>>().join(" "))).collect()
}

/// Il codice d'errore di Windows per il documento che comincia con `title`.
pub fn windows_error(events: &[String], title: &str) -> Option<i32> {
    let e = events.iter().find(|e| e.contains(title))?;
    let body = e.split("<UserData>").nth(1).or_else(|| e.split("<EventData>").nth(1))?;
    body.split('<').filter_map(|t| t.split_once('>')).filter(|(n, _)| n.to_ascii_lowercase().contains("error")).find_map(|(_, v)| {
        let v = v.trim();
        v.strip_prefix("0x").map_or_else(|| v.parse::<u32>().ok(), |h| u32::from_str_radix(h, 16).ok()).filter(|n| *n != 0).map(|n| n as i32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_ports() {
        assert!(needs_user(r"C:\ProgramData\EPSON\SL-D800 Series\DriverJob\PORT1"));
        assert!(needs_user(r"\\PC-SERVER\Epson"));
        for p in ["USB002", "IP_192.0.2.2", "WSD-1", "NUL", "FILE:", "LPT1:"] {
            assert!(!needs_user(p), "{p}");
        }
    }

    #[test]
    fn error_codes() {
        let x = "<Event xmlns='a'><System><EventID>372</EventID></System><UserData><JobDiag><Document>LanUSB 0a1b2c3d a.jpg</Document>\r\n<Win32Error>5</Win32Error></JobDiag></UserData></Event><Event xmlns='a'><UserData><X><D>altro</D><ErrorCode>0x6</ErrorCode></X></UserData></Event>";
        let e = split(x);
        assert_eq!(e.len(), 2);
        assert_eq!(windows_error(&e, "LanUSB 0a1b2c3d"), Some(5));
        assert_eq!(windows_error(&e, "altro"), Some(6));
        assert_eq!(windows_error(&e, "manca"), None);
    }
}
