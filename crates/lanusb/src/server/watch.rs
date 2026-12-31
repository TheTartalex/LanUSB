//! Il guardiano: chi bussa da fuori rete, chi prova chiavi a caso, due PC
//! con la stessa identità o lo stesso indirizzo, e un client che riscrive i
//! file di un disco condiviso come farebbe un ransomware.
//!
//! Non decide niente di nascosto: scrive nei log, avvisa il PC server e
//! mostra tutto in Diagnostica. Blocca da solo due cose sole, tutte e due
//! annullabili: i troppi tentativi (per un minuto) e la scrittura sui dischi
//! di un client sospetto (finché sul server non si preme «Consenti»).

use super::*;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Avvenimenti tenuti da parte, e per quanto.
const KEEP: usize = 50;
const KEEP_FOR: Duration = Duration::from_secs(48 * 3600);
/// Lo stesso avviso non si ripete prima di un'ora.
const AGAIN: Duration = Duration::from_secs(3600);
/// Tentativi sbagliati in un minuto prima di non rispondere più.
const FAILS: u32 = 15;
/// File rovinati in dieci minuti prima di bloccare chi li scrive.
const SPOILED: usize = 8;
const SPOILED_IN: Duration = Duration::from_secs(600);
/// Due PC che si alternano entro questo tempo sono accesi insieme.
const TOGETHER: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, serde::Serialize)]
pub(super) struct Note {
    /// "outside", "tries", "clone", "same_ip", "spoiled".
    pub kind: &'static str,
    pub text: String,
    pub client: Option<String>,
    /// Secondi dal 1970.
    pub at: u64,
    pub times: u32,
    #[serde(skip)]
    key: String,
    #[serde(skip)]
    since: Instant,
}

#[derive(Default)]
pub(super) struct Watch {
    notes: Mutex<VecDeque<Note>>,
    fails: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    /// Per identità gli ultimi indirizzi, per indirizzo le ultime identità.
    by_id: Mutex<HashMap<String, VecDeque<Seen>>>,
    by_ip: Mutex<HashMap<String, VecDeque<Seen>>>,
    spoiled: Mutex<HashMap<String, VecDeque<Instant>>>,
    /// File buoni svuotati da poco: di solito li si sta per riscrivere.
    emptied: Mutex<HashMap<PathBuf, Instant>>,
    /// Client che non possono più scrivere sui dischi.
    blocked: Mutex<Vec<String>>,
}

struct Seen {
    what: String,
    at: Instant,
    /// Indirizzi che il PC dice di avere.
    own: Vec<IpAddr>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Annota che `what` è stato visto adesso; vero se si alterna con un altro
/// (A, B e di nuovo A in poco tempo). Un solo cambio non conta: è il DHCP.
fn alternates(v: &mut VecDeque<Seen>, what: &str, own: &[IpAddr], same_pc: impl Fn(&Seen, &[IpAddr]) -> bool) -> bool {
    let now = Instant::now();
    if let Some(last) = v.back_mut().filter(|s| s.what == what) {
        last.at = now;
        return false;
    }
    let back = v.len() >= 2 && {
        let (a, b) = (&v[v.len() - 2], &v[v.len() - 1]);
        a.what == what && now.duration_since(a.at) < TOGETHER && !b.own.is_empty() && !own.is_empty() && !same_pc(b, own)
    };
    v.push_back(Seen { what: what.into(), at: now, own: own.to_vec() });
    while v.len() > 3 {
        v.pop_front();
    }
    back
}

impl Watch {
    /// Vero se l'avviso è nuovo (non già dato nell'ultima ora).
    fn note(&self, kind: &'static str, key: String, client: Option<&str>, text: String) -> bool {
        let now = Instant::now();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut g = lock(&self.notes);
        g.retain(|n| now.duration_since(n.since) < KEEP_FOR);
        if let Some(n) = g.iter_mut().find(|n| n.kind == kind && n.key == key && now.duration_since(n.since) < AGAIN) {
            (n.at, n.times) = (at, n.times.saturating_add(1));
            return false;
        }
        tracing::warn!("sicurezza: {text}");
        g.push_back(Note { kind, text, client: client.map(Into::into), at, times: 1, key, since: now });
        while g.len() > KEEP {
            g.pop_front();
        }
        true
    }

    pub(super) fn notes(&self) -> Vec<Note> {
        let now = Instant::now();
        lock(&self.notes).iter().rev().filter(|n| now.duration_since(n.since) < KEEP_FOR).cloned().collect()
    }

    pub(super) fn outside(&self, ip: IpAddr) -> bool {
        self.note("outside", ip.to_string(), None, lanusb_core::tr!(format!("respinto un collegamento da fuori rete ({ip})"), format!("a connection from outside the network was refused ({ip})")))
    }

    /// Troppi tentativi sbagliati da qui: per un minuto non si risponde.
    pub(super) fn too_many(&self, ip: IpAddr) -> bool {
        lock(&self.fails).get(&ip).is_some_and(|(n, t)| *n >= FAILS && t.elapsed() < Duration::from_secs(60))
    }

    pub(super) fn failed(&self, ip: IpAddr) -> bool {
        let mut g = lock(&self.fails);
        if g.len() > 1000 {
            g.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(60));
        }
        let e = g.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= Duration::from_secs(60) {
            *e = (0, Instant::now());
        }
        e.0 += 1;
        let over = e.0 == FAILS;
        drop(g);
        over && self.note("tries", ip.to_string(), None, lanusb_core::tr!(format!("troppi tentativi di accesso sbagliati da {ip}"), format!("too many wrong access attempts from {ip}")))
    }

    /// Un client approvato ha appena parlato da `ip`.
    pub(super) fn place(&self, c: &AuthClient, ip: IpAddr, own: &[IpAddr]) -> bool {
        if ip.is_loopback() || own.is_empty() {
            return false;
        }
        let (id, at) = (&c.id, ip.to_string());
        // Stessa identità da due indirizzi che non sono dello stesso PC.
        let twin = alternates(lock(&self.by_id).entry(id.clone()).or_default(), &at, own, |b, own| b.what.parse().is_ok_and(|b| own.contains(&b)) || b.own.contains(&ip));
        // Due identità dallo stesso indirizzo, che tutti e due dicono proprio
        // (dietro un router o una macchina virtuale l'indirizzo è di un altro).
        let shared = own.contains(&ip) && alternates(lock(&self.by_ip).entry(at.clone()).or_default(), id, own, |b, _| !b.own.contains(&ip));
        let mut new = false;
        if twin {
            new |= self.note("clone", id.clone(), Some(&c.name), lanusb_core::tr!(
                format!("due PC accesi usano la stessa identità di «{}» (disco clonato?): su quello copiato esegui «lanusb identity --new»", c.name),
                format!("two running PCs use the same identity as “{}” (cloned disk?): on the copy run “lanusb identity --new”", c.name)
            ));
        }
        if shared {
            new |= self.note("same_ip", at.clone(), Some(&c.name), lanusb_core::tr!(
                format!("due PC usano lo stesso indirizzo {at}: uno è «{}». Dai a uno dei due un altro indirizzo", c.name),
                format!("two PCs use the same address {at}: one is “{}”. Give one of them another address", c.name)
            ));
        }
        new
    }

    fn emptied(&self, path: &Path) {
        let mut g = lock(&self.emptied);
        g.retain(|_, t| t.elapsed() < SPOILED_IN);
        if g.len() < 10_000 {
            g.insert(path.into(), Instant::now());
        }
    }

    fn was_emptied(&self, path: &Path) -> bool {
        lock(&self.emptied).remove(path).is_some_and(|t| t.elapsed() < SPOILED_IN)
    }

    pub(super) fn is_blocked(&self, client: &str) -> bool {
        lock(&self.blocked).iter().any(|b| b.eq_ignore_ascii_case(client))
    }

    pub(super) fn blocked(&self) -> Vec<String> {
        lock(&self.blocked).clone()
    }

    pub(super) fn allow(&self, client: &str) -> bool {
        lock(&self.spoiled).remove(&client.to_lowercase());
        let mut g = lock(&self.blocked);
        let n = g.len();
        g.retain(|b| !b.eq_ignore_ascii_case(client));
        n != g.len()
    }

    /// Un file di un disco è diventato illeggibile per mano di questo client.
    /// Vero quando sono troppi e si blocca.
    fn spoil(&self, client: &str, file: &str) -> bool {
        tracing::warn!("sicurezza: «{client}» ha reso illeggibile {file}");
        let mut g = lock(&self.spoiled);
        let v = g.entry(client.to_lowercase()).or_default();
        v.push_back(Instant::now());
        v.retain(|t| t.elapsed() < SPOILED_IN);
        let over = v.len() >= SPOILED;
        drop(g);
        if !over || self.is_blocked(client) {
            return false;
        }
        lock(&self.blocked).push(client.into());
        self.note("spoiled", client.to_lowercase(), Some(client), lanusb_core::tr!(
            format!("«{client}» stava rovinando i file di un disco condiviso, come fa un ransomware: non può più scriverci. Controlla quel PC con l’antivirus"),
            format!("“{client}” was damaging the files of a shared disk, as ransomware does: it can no longer write to it. Check that PC with the antivirus")
        ));
        true
    }
}

fn ext(name: &str) -> Option<(&str, String)> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.rsplit_once('.').filter(|(a, _)| !a.is_empty()).map(|(a, e)| (a, e.to_lowercase()))
}

/// L'inizio del file è quello che ci si aspetta da un file così? `None`:
/// tipo sconosciuto, o niente da dire.
fn as_expected(name: &str, head: &[u8]) -> Option<bool> {
    let (_, e) = ext(name)?;
    let is = |list: &[&[u8]]| list.iter().any(|m| head.starts_with(m));
    let ok = match e.as_str() {
        "jpg" | "jpeg" => is(&[b"\xff\xd8\xff"]),
        "png" => is(&[b"\x89PNG"]),
        "gif" => is(&[b"GIF8"]),
        "psd" | "psb" => is(&[b"8BPS"]),
        "pdf" => head.windows(4).any(|w| w == b"%PDF"),
        "tif" | "tiff" | "nef" | "nrw" | "cr2" | "arw" | "dng" | "pef" | "srw" => is(&[b"II", b"MM"]),
        "raf" => is(&[b"FUJI"]),
        "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "zip" | "epub" => is(&[b"PK"]),
        "doc" | "xls" | "ppt" => is(&[b"\xd0\xcf\x11\xe0", b"PK", b"{\\rtf", b"<"]),
        "mp4" | "mov" | "m4v" | "heic" | "heif" | "cr3" | "avif" => head.len() < 8 || [b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip"].iter().any(|m| &head[4..8] == *m),
        "webp" | "avi" | "wav" => is(&[b"RIFF"]),
        "7z" => is(&[b"7z"]),
        "rar" => is(&[b"Rar!"]),
        "mkv" | "webm" => is(&[b"\x1a\x45\xdf\xa3"]),
        _ => return None,
    };
    // Spazio prenotato, non ancora scritto.
    if head.len() < 8 || head.iter().all(|b| *b == 0) {
        return None;
    }
    Some(ok)
}

/// `foto.jpg` diventa `foto.jpg.xyz` o `foto.xyz`: chi lo fa a tanti file li
/// sta togliendo a chi li deve aprire.
fn hidden_by(from: &str, to: &str) -> bool {
    let known = |e: &str| as_expected(&format!("x.{e}"), b"????????").is_some();
    // Nomi di passaggio dei programmi onesti.
    const PASSING: &[&str] = &["tmp", "part", "bak", "old", "new", "temp", "crdownload", "xmp", "lanusb-part", "txt", "csv", "ini", "db", "sync", "partial", "filepart", "download"];
    let (Some((_, was)), Some((_, is))) = (ext(from), ext(to)) else { return false };
    known(&was) && was != is && !known(&is) && !PASSING.contains(&is.as_str()) && !matches!(is.as_str(), "bmp" | "svg" | "ai" | "eps" | "indd" | "cdr" | "orf" | "rw2" | "3fr" | "iiq" | "mp3" | "gz")
}

async fn looks(path: &Path) -> Option<bool> {
    use tokio::io::AsyncReadExt;
    let mut head = [0u8; 16];
    let mut f = tokio::fs::File::open(path).await.ok()?;
    let n = f.read(&mut head).await.ok()?;
    as_expected(&path.file_name()?.to_string_lossy(), &head[..n])
}

/// Il file c'è ed è quello che dice il nome? Da chiedere prima di scriverci.
pub(super) async fn good(path: &Path) -> bool {
    looks(path).await == Some(true)
}

impl Server {
    /// Il client può scrivere sui dischi?
    pub(super) fn may_write(&self, client: Option<&str>) -> Result<(), ApiErr> {
        if client.is_some_and(|c| self.watch.is_blocked(c)) {
            return Err(api_err(StatusCode::LOCKED, lanusb_core::tr!(
                "scrittura bloccata dal server: questo PC stava rovinando molti file insieme. Controllalo con l’antivirus, poi sul server premi «Consenti» in Diagnostica",
                "writing blocked by the server: this PC was damaging many files at once. Check it with the antivirus, then press “Allow” in Diagnostics on the server"
            )));
        }
        Ok(())
    }

    /// Un client ha scritto `path` su un disco. `was_good`: c'era già ed era
    /// quello che dice il nome (vedi [`good`]). I file nuovi non contano mai:
    /// una copia di sicurezza può averne di strani, e tanti.
    pub(super) async fn after_write(&self, client: Option<&str>, path: &Path, was_good: bool) {
        let (Some(c), Some(name)) = (client, path.file_name().map(|n| n.to_string_lossy().into_owned())) else { return };
        let was_good = was_good || self.watch.was_emptied(path);
        let now = if was_good { looks(path).await } else { None };
        if was_good && now.is_none() {
            // Certi programmi prima lo svuotano e poi lo riscrivono.
            self.watch.emptied(path);
        }
        // «foto.jpg.xyz» scritto accanto a «foto.jpg», che poi sparisce.
        let covered = ext(&name).is_some_and(|(stem, _)| hidden_by(stem, &name) && path.with_file_name(stem).is_file());
        if (covered || now == Some(false)) && self.watch.spoil(c, &name) {
            self.tell_security();
        }
    }

    pub(super) fn after_rename(&self, client: Option<&str>, from: &str, to: &str) {
        if let Some(c) = client.filter(|_| hidden_by(from, to)) {
            if self.watch.spoil(c, to) {
                self.tell_security();
            }
        }
    }

    /// Troppi errori da qui: per un minuto si risponde solo di aspettare.
    pub(super) fn calm(&self, ip: IpAddr) -> Result<(), ApiErr> {
        if self.watch.too_many(ip) {
            return Err(api_err(StatusCode::TOO_MANY_REQUESTS, lanusb_core::tr!("troppi tentativi sbagliati: riprova tra un minuto", "too many wrong attempts: try again in a minute")));
        }
        Ok(())
    }

    pub(super) fn wrong(&self, ip: IpAddr) {
        if self.watch.failed(ip) {
            self.tell_security();
        }
    }

    /// Notifica sul PC server.
    pub(super) fn tell_security(&self) {
        if let Some(n) = self.watch.notes().into_iter().next() {
            let kind = crate::events::EventKind::Security { client: crate::client::default_client_name(), text: n.text };
            self.events.push("", "LanUSB", kind);
        }
    }

    /// Si può bussare da qui? Rete locale, Tailscale e VPN indicate.
    pub(super) fn near(&self, ip: IpAddr) -> bool {
        if self.settings.net_ports().any_network || crate::net::is_near(ip, &self.vpn) {
            return true;
        }
        if self.watch.outside(ip) {
            self.tell_security();
        }
        false
    }
}

/// Avvisi di sicurezza e client bloccati (solo dal PC server).
pub(super) async fn security_get(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> ApiResult<serde_json::Value> {
    loopback_only(&addr)?;
    Ok(Json(serde_json::json!({ "notes": s.watch.notes(), "blocked": s.watch.blocked() })))
}

#[derive(serde::Deserialize)]
pub(super) struct AllowReq {
    client: String,
}

pub(super) async fn security_allow(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, Json(r): Json<AllowReq>) -> Result<StatusCode, ApiErr> {
    loopback_only(&addr)?;
    if s.watch.allow(&r.client) {
        tracing::info!("«{}» può di nuovo scrivere sui dischi", r.client);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(n: &str) -> AuthClient {
        AuthClient { id: format!("ID-{n}"), name: n.into() }
    }

    #[test]
    fn a_new_address_is_fine_two_pcs_at_once_are_not() {
        let w = Watch::default();
        let ip = |n: u8| IpAddr::from([192, 0, 2, n]);
        let a = who("BANCO-1");
        // Il DHCP cambia l'indirizzo; la VPN si accende e si spegne.
        assert!(!w.place(&a, ip(1), &[ip(1)]) && !w.place(&a, ip(2), &[ip(2)]));
        assert!(!w.place(&a, ip(9), &[ip(2), ip(9)]) && !w.place(&a, ip(2), &[ip(2)]));
        assert!(w.notes().is_empty());
        // Disco clonato: due PC che si alternano.
        let b = who("BANCO-2");
        assert!(!w.place(&b, ip(3), &[ip(3)]) && !w.place(&b, ip(4), &[ip(4)]) && w.place(&b, ip(3), &[ip(3)]));
        assert_eq!(w.notes()[0].kind, "clone");
        // Stesso indirizzo messo a mano su due PC.
        let (c, d) = (who("C"), who("D"));
        assert!(!w.place(&c, ip(7), &[ip(7)]) && !w.place(&d, ip(7), &[ip(7)]) && w.place(&c, ip(7), &[ip(7)]));
        assert_eq!(w.notes()[0].kind, "same_ip");
        // Due macchine virtuali dietro un PC: l'indirizzo non è loro.
        let (e, f) = (who("E"), who("F"));
        assert!(!w.place(&e, ip(8), &[ip(50)]) && !w.place(&f, ip(8), &[ip(51)]) && !w.place(&e, ip(8), &[ip(50)]));
    }

    #[test]
    fn many_wrong_keys_close_the_door_for_a_while() {
        let w = Watch::default();
        let ip = IpAddr::from([192, 0, 2, 5]);
        assert_eq!((0..FAILS).filter(|_| w.failed(ip)).count(), 1);
        assert!(w.too_many(ip) && !w.too_many(IpAddr::from([192, 0, 2, 6])));
    }

    #[test]
    fn ransomware_is_told_from_work() {
        assert_eq!(as_expected("a/Foto.JPG", b"\xff\xd8\xff\xe0aaaaaaaa"), Some(true));
        assert_eq!(as_expected("Foto.jpg", b"\x91\x02\xaa\x10aaaaaaaa"), Some(false));
        assert_eq!(as_expected("video.mp4", b"\0\0\0\x18ftypmp42"), Some(true));
        assert_eq!(as_expected("note.txt", b"qualunque cosa"), None);
        assert_eq!(as_expected("Foto.jpg", &[0; 16]), None, "spazio prenotato");
        assert!(hidden_by("foto.jpg", "foto.jpg.lockbit") && hidden_by("foto.jpg", "foto.x9f2"));
        for ok in [("foto.jpg", "foto-1.jpg"), ("foto.nef", "foto.jpg"), ("foto.jpg", "foto.jpg.tmp"), ("foto.jpg", "foto.bmp"), ("dati", "dati.x9f2")] {
            assert!(!hidden_by(ok.0, ok.1), "{ok:?}");
        }
        let w = Watch::default();
        let n = (0..20).filter(|i| w.spoil("BANCO-1", &format!("{i}.jpg"))).count();
        assert_eq!((n, w.is_blocked("banco-1"), w.is_blocked("BANCO-2")), (1, true, false));
        assert!(w.allow("BANCO-1") && !w.is_blocked("BANCO-1"));
    }
}
