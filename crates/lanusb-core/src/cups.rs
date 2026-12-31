//! I lavori di una coda di CUPS, chiesti direttamente al servizio.
//!
//! `lpq` non fa parte di CUPS: su Debian è in `cups-bsd`, che di solito manca, e
//! `lpstat` non dice il nome del documento. Qui si usa la domanda «Get-Jobs» di
//! IPP (RFC 8011) sul socket locale di CUPS: niente programmi da avviare, lo
//! stato vero di ogni lavoro (in attesa, fermo, in stampa, in errore) e nessun
//! testo tradotto da interpretare.

use crate::spooler::{job_status, SysJob};
use std::io::{Error, ErrorKind, Read, Result};

/// Linux e macOS.
#[cfg(unix)]
const SOCKETS: &[&str] = &["/run/cups/cups.sock", "/var/run/cups/cups.sock", "/private/var/run/cupsd"];

/// Lavori non finiti di `queue`, nell'ordine in cui CUPS li stampa.
#[cfg(unix)]
pub fn jobs(queue: &str) -> Result<Vec<SysJob>> {
    use std::path::PathBuf;
    let path = match std::env::var_os("CUPS_SERVER").filter(|s| !s.is_empty()).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        Some(_) => return Err(Error::new(ErrorKind::Unsupported, "CUPS su un altro PC")),
        None => SOCKETS.iter().map(PathBuf::from).find(|p| p.exists()).ok_or_else(|| Error::new(ErrorKind::NotConnected, crate::tr!("il servizio di stampa (CUPS) non è installato o non è acceso", "the print service (CUPS) is not installed or not running")))?,
    };
    let user = user_name();
    // Da amministratore CUPS dice anche nome del documento e proprietario dei
    // lavori degli altri; se non accetta l'identità si chiede senza.
    match ask(&path, queue, &user, true)? {
        (200, body) => parse_jobs(&body),
        (401 | 403, _) => match ask(&path, queue, &user, false)? {
            (200, body) => parse_jobs(&body),
            (code, _) => Err(Error::other(format!("CUPS: HTTP {code}"))),
        },
        (code, _) => Err(Error::other(format!("CUPS: HTTP {code}"))),
    }
}

#[cfg(unix)]
fn ask(path: &std::path::Path, queue: &str, user: &str, identify: bool) -> Result<(u16, Vec<u8>)> {
    use std::io::Write;
    let mut s = std::os::unix::net::UnixStream::connect(path).map_err(|e| match e.kind() {
        // Non «NotFound»: per chi chiama vuol dire «coda inesistente».
        ErrorKind::ConnectionRefused | ErrorKind::NotFound => Error::new(ErrorKind::NotConnected, crate::tr!("il servizio di stampa (CUPS) è spento", "the print service (CUPS) is off")),
        _ => e,
    })?;
    let limit = Some(std::time::Duration::from_secs(5));
    s.set_read_timeout(limit)?;
    s.set_write_timeout(limit)?;
    let body = request(queue, user);
    let auth = if identify { format!("Authorization: PeerCred {user}\r\n") } else { String::new() };
    let head = format!("POST / HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n{auth}Connection: close\r\n\r\n", body.len());
    s.write_all(&[head.as_bytes(), &body].concat())?;
    let mut all = Vec::new();
    s.take(16 << 20).read_to_end(&mut all)?;
    http_body(&all).ok_or_else(|| Error::new(ErrorKind::InvalidData, "risposta di CUPS non valida"))
}

/// Chi siamo per CUPS: il nome dell'utente con cui gira questo programma.
#[cfg(unix)]
fn user_name() -> String {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self").ok().map(|m| m.uid().to_string());
    let named = uid.and_then(|uid| {
        std::fs::read_to_string("/etc/passwd").ok()?.lines().find_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.get(2) == Some(&uid.as_str())).then(|| f[0].to_string())
        })
    });
    let clean = |s: String| Some(s).filter(|s| !s.is_empty() && s.len() < 200 && !s.chars().any(|c| c.is_control() || c.is_whitespace()));
    named.or_else(|| std::env::var("USER").ok()).and_then(clean).unwrap_or_else(|| "root".into())
}

/// Codice e corpo di una risposta HTTP letta fino in fondo.
#[cfg(any(unix, test))]
fn http_body(all: &[u8]) -> Option<(u16, Vec<u8>)> {
    let end = all.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&all[..end]).ok()?.to_ascii_lowercase();
    let code: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    let mut rest = &all[end + 4..];
    if code == 100 {
        return http_body(rest);
    }
    if !head.lines().any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked")) {
        return Some((code, rest.to_vec()));
    }
    let mut body = Vec::new();
    loop {
        let eol = rest.windows(2).position(|w| w == b"\r\n")?;
        let n = usize::from_str_radix(std::str::from_utf8(&rest[..eol]).ok()?.split(';').next()?.trim(), 16).ok()?;
        rest = &rest[eol + 2..];
        if n == 0 {
            return Some((code, body));
        }
        body.extend(rest.get(..n)?);
        rest = rest.get(n.checked_add(2)?..)?;
    }
}

const GET_JOBS: u16 = 0x000A;
const END: u8 = 0x03;
const JOB_GROUP: u8 = 0x02;
const WANTED: &[&str] = &["job-id", "job-name", "job-originating-user-name", "job-state", "job-printer-state-message", "job-impressions", "job-impressions-completed", "time-at-creation"];

#[cfg(any(unix, test))]
fn request(queue: &str, user: &str) -> Vec<u8> {
    let mut b = vec![1, 1];
    b.extend(GET_JOBS.to_be_bytes());
    b.extend(1u32.to_be_bytes());
    b.push(0x01);
    let mut put = |tag: u8, name: &str, value: &str| {
        b.push(tag);
        for s in [name, value] {
            b.extend((s.len() as u16).to_be_bytes());
            b.extend(s.as_bytes());
        }
    };
    let path: String = queue.bytes().map(|c| if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect();
    put(0x47, "attributes-charset", "utf-8");
    put(0x48, "attributes-natural-language", "en");
    put(0x45, "printer-uri", &format!("ipp://localhost/printers/{path}"));
    put(0x42, "requesting-user-name", user);
    put(0x44, "which-jobs", "not-completed");
    for (i, w) in WANTED.iter().enumerate() {
        put(0x44, if i == 0 { "requested-attributes" } else { "" }, w);
    }
    b.push(END);
    b
}

fn parse_jobs(b: &[u8]) -> Result<Vec<SysJob>> {
    let bad = || Error::new(ErrorKind::InvalidData, "risposta IPP non valida");
    let status = b.get(2..4).map(|s| u16::from_be_bytes([s[0], s[1]])).ok_or_else(bad)?;
    match status {
        0..=0xFF => read_jobs(b).ok_or_else(bad),
        0x0406 => Err(Error::new(ErrorKind::NotFound, "coda inesistente")),
        _ => Err(Error::other(format!("CUPS: IPP {status:#06x}"))),
    }
}

fn read_jobs(b: &[u8]) -> Option<Vec<SysJob>> {
    let (mut v, mut at, mut in_job): (Vec<SysJob>, usize, bool) = (Vec::new(), 8, false);
    loop {
        let tag = *b.get(at)?;
        at += 1;
        if tag == END {
            break;
        }
        if tag < 0x10 {
            in_job = tag == JOB_GROUP;
            if in_job {
                v.push(SysJob { position: v.len() as u32 + 1, ..Default::default() });
            }
            continue;
        }
        let mut field = || {
            let n = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
            let s = b.get(at + 2..at + 2 + n)?;
            at += 2 + n;
            Some(s)
        };
        let (name, value) = (field()?, field()?);
        let Some(j) = v.last_mut().filter(|_| in_job) else { continue };
        let int = || value.try_into().map(i32::from_be_bytes).unwrap_or(0).max(0);
        // I testi con lingua (0x35, 0x36) hanno davanti la lingua: qui non arrivano,
        // si è chiesto «en» e CUPS risponde con testi semplici.
        let text = || if (0x40..0x50).contains(&tag) { String::from_utf8_lossy(value).trim().to_string() } else { String::new() };
        match name {
            b"job-id" => j.id = int() as u32,
            b"job-name" => j.document = text(),
            b"job-originating-user-name" => j.owner = text(),
            b"job-printer-state-message" => j.status_text = text(),
            b"job-impressions" => j.total_pages = int() as u32,
            b"job-impressions-completed" => j.pages_printed = int() as u32,
            b"time-at-creation" => j.submitted = Some(i64::from(int())).filter(|t| *t > 0),
            b"job-state" => {
                j.status = match int() {
                    4 => job_status::PAUSED,
                    5 => job_status::PRINTING,
                    6 => job_status::ERROR,
                    _ => 0,
                }
            }
            _ => {}
        }
    }
    v.retain(|j| j.id != 0);
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attr(b: &mut Vec<u8>, tag: u8, name: &str, value: &[u8]) {
        b.push(tag);
        b.extend((name.len() as u16).to_be_bytes());
        b.extend(name.as_bytes());
        b.extend((value.len() as u16).to_be_bytes());
        b.extend(value);
    }

    fn answer() -> Vec<u8> {
        let mut b = vec![1, 1, 0, 0, 0, 0, 0, 1, 0x01];
        attr(&mut b, 0x47, "attributes-charset", b"utf-8");
        for (id, name, state) in [(42, "foto è 1.jpg", 5), (43, "Documento", 4), (44, "Terzo", 6)] {
            b.push(JOB_GROUP);
            attr(&mut b, 0x21, "job-id", &i32::to_be_bytes(id));
            attr(&mut b, 0x42, "job-name", name.as_bytes());
            attr(&mut b, 0x42, "job-originating-user-name", b"banco");
            attr(&mut b, 0x23, "job-state", &i32::to_be_bytes(state));
            attr(&mut b, 0x13, "job-impressions", b"");
            attr(&mut b, 0x21, "time-at-creation", &1_798_000_000i32.to_be_bytes());
        }
        b.push(END);
        b
    }

    #[test]
    fn jobs_with_their_state() {
        let v = parse_jobs(&answer()).unwrap();
        assert_eq!(v.iter().map(|j| (j.id, j.position, j.status)).collect::<Vec<_>>(), [(42, 1, job_status::PRINTING), (43, 2, job_status::PAUSED), (44, 3, job_status::ERROR)]);
        assert_eq!((v[0].document.as_str(), v[0].owner.as_str(), v[0].submitted, v[0].total_pages), ("foto è 1.jpg", "banco", Some(1_798_000_000), 0));
        assert_eq!(parse_jobs(&[1, 1, 0x04, 0x06, 0, 0, 0, 1, 3]).unwrap_err().kind(), ErrorKind::NotFound);
        // Una risposta interrotta è un errore, non una coda vuota.
        let b = answer();
        assert!((0..b.len()).all(|n| parse_jobs(&b[..n]).is_err()));
    }

    #[test]
    fn http_answers() {
        assert_eq!(http_body(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc"), Some((200, b"abc".to_vec())));
        assert_eq!(http_body(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), Some((200, b"abcde".to_vec())));
        assert_eq!(http_body(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nff\r\nabc"), None);
        assert!(String::from_utf8_lossy(&request("Foto è 1", "root")).contains("ipp://localhost/printers/Foto%20%C3%A8%201"));
    }
}
