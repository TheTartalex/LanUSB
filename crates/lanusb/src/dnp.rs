//! **Stampanti fotografiche DNP e Citizen**: stato, carta installata e stampe
//! rimaste, chiesti alla stampante senza le librerie del produttore.
//!
//! Il dialogo è di righe di testo: un comando di 32 byte e una risposta con 8
//! cifre di lunghezza e il contenuto. Si mandano **solo comandi di lettura**
//! ([`Ask`]): niente impostazioni, contatori da azzerare o firmware.
//!
//! Due strade, provate in quest'ordine:
//! 1. lo spooler di Windows (`\Printer.Command:Command`), che passa dal driver;
//! 2. la porta USB della stampante, solo con la coda vuota: scrivere durante
//!    una stampa la rovinerebbe.

use crate::supplies::{Paper, PrinterStatus, Supply};
use lanusb_core::tr;

/// Informazioni che si chiedono. Tutte di sola lettura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Status,
    Firmware,
    Media,
    /// Stampe rimaste.
    Left,
    /// Stampe di un rotolo nuovo.
    Full,
    /// Quante di quelle contate non vanno considerate.
    Margin,
}

impl Ask {
    /// ESC P, gruppo (6), nome (16), lunghezza dei dati (8, qui nessuno).
    pub fn command(self) -> [u8; 32] {
        let (group, name) = match self {
            Ask::Status => ("STATUS", ""),
            Ask::Firmware => ("INFO", "FVER"),
            Ask::Media => ("INFO", "MEDIA"),
            Ask::Left => ("INFO", "MQTY"),
            Ask::Full => ("INFO", "MQTY_DEFAULT"),
            Ask::Margin => ("INFO", "MEDIA_OFFSET"),
        };
        let mut out = [b' '; 32];
        out[..2].copy_from_slice(b"\x1bP");
        out[2..2 + group.len()].copy_from_slice(group.as_bytes());
        out[8..8 + name.len()].copy_from_slice(name.as_bytes());
        out
    }
}

/// Contenuto di una risposta, quando è arrivata tutta.
pub fn reply(b: &[u8]) -> Option<String> {
    let len: usize = std::str::from_utf8(b.get(..8)?).ok()?.trim().parse().ok()?;
    let body = b.get(8..8usize.checked_add(len)?)?;
    let text: String = body.iter().map(|c| char::from(*c)).collect();
    Some(text.split(['\r', '\0']).next().unwrap_or_default().trim_end().to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Ds40,
    Ds80,
    Rx1,
    Ds620,
    Ds820,
    Qw410,
    /// Citizen CW-01 e CW-02: contano come la DS40.
    Cw,
    /// Citizen CX-02 (come la DS620).
    Cx02,
}

/// Modello dal nome del driver («DP-DS620», «DS-RX1», «CITIZEN CX-02»). A una
/// stampante che non è di queste non si manda niente: solo parole intere.
pub fn model(driver: &str) -> Option<Model> {
    let up = driver.to_ascii_uppercase();
    let words: Vec<&str> = up.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let citizen = words.contains(&"CITIZEN");
    let one = |w: &str| match w {
        "DS40" => Some(Model::Ds40),
        "DS80" | "DS80DX" => Some(Model::Ds80),
        "RX1" | "RX1HS" | "DSRX1" | "DSRX1HS" => Some(Model::Rx1),
        "DS620" | "DS620A" => Some(Model::Ds620),
        "DS820" | "DS820A" => Some(Model::Ds820),
        "QW410" => Some(Model::Qw410),
        "CW01" | "CW02" if citizen => Some(Model::Cw),
        "CY" | "CY02" if citizen => Some(Model::Rx1),
        "CX02" | "CX02W" if citizen => Some(Model::Cx02),
        "CZ01" if citizen => Some(Model::Qw410),
        _ => None,
    };
    words.iter().find_map(|w| one(w)).or_else(|| words.windows(2).find_map(|w| one(&w.concat())))
}

/// Carta installata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Media {
    pub code: u16,
    pub sticker: bool,
}

impl Media {
    /// Le cifre dopo i primi 4 caratteri: «00310», «01310» (adesiva). L'ultima
    /// cifra dispari indica solo una carta con i segni per il taglio.
    fn parse(t: &str) -> Option<Self> {
        let digits: String = t.get(4..)?.trim_start().chars().take_while(char::is_ascii_digit).take(5).collect();
        let n: u32 = digits.parse().ok()?;
        let code = (n % 1000) as u16;
        // La QW410 usa anche i codici dispari per formati diversi.
        let code = if matches!(code, 151 | 161) { code } else { code & !1 };
        (code > 0).then_some(Self { code, sticker: n / 1000 == 1 })
    }

    pub fn size(self) -> Option<&'static str> {
        Some(match self.code {
            200 => "9×13",
            210 => "13×18",
            150 | 300 => "10×15",
            151 => "10×20",
            160 => "11×15",
            161 => "11×20",
            310 => "15×20",
            400 => "15×23",
            500 => "20×25",
            510 => "20×30",
            600 => "A4",
            _ => return None,
        })
    }

    fn text(self) -> String {
        let size = self.size().map(String::from).unwrap_or_else(|| tr!(format!("codice {}", self.code), format!("code {}", self.code)));
        if self.sticker {
            tr!(format!("{size} adesiva"), format!("{size} sticker"))
        } else {
            size
        }
    }
}

/// Quello che la stampante ha risposto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// Codice di stato: 0 pronta, 1 in stampa… `None` se non l'ha detto.
    pub status: Option<u32>,
    pub media: Option<Media>,
    pub left: Option<u32>,
    pub full: Option<u32>,
    /// Domande e risposte, per i log.
    pub talk: Vec<String>,
}

/// Sotto queste stampe il rotolo è «quasi finito».
const FEW: u32 = 20;
/// In attesa, con la testina spenta.
const STANDBY: u32 = 900;

fn number(t: &str, prefix: &str) -> Option<u32> {
    let d: String = t.strip_prefix(prefix)?.trim_start().chars().take_while(char::is_ascii_digit).collect();
    d.parse().ok()
}

/// Versione del firmware dalla risposta («DS-RX1 02.06», «DS40 V1.60»).
fn firmware(t: &str) -> Option<(u32, u32)> {
    let (a, b) = t.rsplit_once('.')?;
    let major: String = a.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    let minor: String = b.chars().take_while(char::is_ascii_digit).collect();
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Fa le domande a una stampante. `ask` manda un comando e dà la risposta.
pub fn read(m: Model, ask: &mut dyn FnMut(Ask) -> Option<Vec<u8>>) -> Option<Reading> {
    let mut r = Reading::default();
    let mut get = |a: Ask, r: &mut Reading| {
        let raw = ask(a);
        let text = raw.as_deref().and_then(reply);
        r.talk.push(format!("{a:?}: {}", text.as_ref().map(|t| format!("{t:?}")).or(raw.map(|b| format!("? {:?}", String::from_utf8_lossy(&b[..b.len().min(80)])))).unwrap_or_else(|| "-".into())));
        text
    };
    // Senza una prima risposta sensata non è la strada giusta: niente altro.
    let st = get(Ask::Status, &mut r)?;
    r.status = st.trim().parse().ok();
    if r.status.is_none() && !st.starts_with("FU") {
        return None;
    }
    // In attesa o in aggiornamento non la si disturba.
    if r.status.is_none_or(|s| s == STANDBY) {
        return Some(r);
    }
    r.media = get(Ask::Media, &mut r).as_deref().and_then(Media::parse);
    let version = (m == Model::Rx1).then(|| get(Ask::Firmware, &mut r).as_deref().and_then(firmware)).flatten();
    let old = match m {
        Model::Ds40 | Model::Ds80 | Model::Cw => true,
        Model::Rx1 => version.is_none_or(|v| v < (2, 0)),
        _ => false,
    };
    let left = get(Ask::Left, &mut r).as_deref().and_then(|t| number(t, "MQTY"));
    let margin = if old {
        // Contano una stampa in meno e ne tengono 50 di margine.
        49
    } else if matches!(m, Model::Rx1 | Model::Ds820 | Model::Qw410) {
        get(Ask::Margin, &mut r).and_then(|t| t.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().ok()).unwrap_or(0)
    } else {
        0
    };
    r.left = left.map(|n| n.saturating_sub(margin));
    let knows_full = !old || version.is_some_and(|v| v >= (1, 10));
    if knows_full && r.left.is_some() {
        let full = get(Ask::Full, &mut r).as_deref().and_then(|t| number(t, "MDEF"));
        r.full = full.map(|n| n.saturating_sub(if old { 50 } else { margin })).filter(|n| *n > 0 && r.left.is_some_and(|l| l <= *n));
    }
    Some(r)
}

/// Motivo in stile IPP di uno stato, se non è pronta o in stampa.
fn reason(status: u32) -> Option<String> {
    Some(match status {
        0..=2 | STANDBY => return None,
        500 | 510 => "cooling-report".into(),
        1000 => "cover-open-error".into(),
        1010 => "scrap-box-missing-error".into(),
        1100 => "media-empty-error".into(),
        1200 => "marker-supply-empty-error".into(),
        1300 => "media-jam-error".into(),
        1400 => "ribbon-error".into(),
        1500 => "media-mismatch-error".into(),
        n => format!("fault-{n}-error"),
    })
}

/// Aggiunge allo stato della coda quello che ha detto la stampante.
pub fn apply(r: &Reading, st: &mut PrinterStatus) {
    if let Some(s) = r.status {
        if let Some(why) = reason(s) {
            if s >= 1000 {
                st.state = Some("stopped".into());
            }
            let base = |x: &str| x.trim_end_matches("-error").trim_end_matches("-warning").to_string();
            st.reasons.retain(|x| base(x) != base(&why));
            st.reasons.push(why);
        } else if s == 1 {
            st.state = Some("processing".into());
        }
    }
    if r.media.is_none() && r.left.is_none() {
        return;
    }
    let media = r.media.map(Media::text).unwrap_or_default();
    // Il conto è del nastro: la carta messa nella stampante può essere un'altra.
    let what = tr!(format!("Nastro {media}"), format!("Ribbon {media}")).trim_end().to_string();
    let name = match r.left {
        Some(1) => tr!(format!("{what} · 1 stampa rimasta"), format!("{what} · 1 print left")),
        Some(n) => tr!(format!("{what} · {n} stampe rimaste"), format!("{what} · {n} prints left")),
        None => what,
    };
    let low = r.left.is_some_and(|n| n <= FEW);
    if low && r.left != Some(0) {
        st.reasons.push("ribbon-low-warning".into());
    }
    let level = r.left.zip(r.full).map(|(l, f)| (u64::from(l) * 100).div_ceil(u64::from(f)).min(100) as u8);
    st.supplies = vec![Supply { name, level, color: None, kind: Some("ribbon".into()), low, left: r.left }];
    st.paper = Some(Paper { kind: "ribbon", size: Some(media).filter(|m| !m.is_empty()), left: r.left, full: r.full, ..Default::default() });
}

#[cfg(windows)]
pub use win::{last_talk, status};

#[cfg(windows)]
mod win {
    use super::{model, read, Ask, Reading};
    use lanusb_core::spooler::{job_status as js, system_spooler, QueueState};
    use std::collections::HashMap;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    /// Non più spesso di così: chi guarda la pagina e il controllo ogni minuto
    /// usano la stessa risposta.
    const EVERY: Duration = Duration::from_secs(30);
    /// Dopo una lettura non riuscita si aspetta di più.
    const RETRY: Duration = Duration::from_secs(300);
    /// Una lettura vecchia non si mostra più.
    const OLD: Duration = Duration::from_secs(6 * 3600);
    const IO_WAIT: u32 = 3000;

    #[derive(Default)]
    struct Entry {
        /// Una lettura in corso: non se ne comincia un'altra.
        busy: bool,
        tried: Option<Instant>,
        last: Option<(Instant, Reading)>,
        failed: bool,
        /// Ha risposto dalla porta USB: lo spooler non serve provarlo ancora.
        usb: bool,
        /// Interfaccia USB della porta.
        device: Option<(String, String)>,
        talk: Vec<String>,
    }

    static SEEN: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);

    fn seen() -> MutexGuard<'static, Option<HashMap<String, Entry>>> {
        SEEN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T>(queue: &str, f: impl FnOnce(&mut Entry) -> T) -> T {
        f(seen().get_or_insert_with(HashMap::new).entry(queue.into()).or_default())
    }

    /// Libera la coda anche se la lettura si interrompe.
    struct Busy<'a>(&'a str);
    impl Drop for Busy<'_> {
        fn drop(&mut self) {
            with(self.0, |e| e.busy = false);
        }
    }

    /// Ultima conversazione con la stampante di una coda, per i log.
    pub fn last_talk(queue: &str) -> Vec<String> {
        with(queue, |e| e.talk.clone())
    }

    /// Stato di una DNP o Citizen (bloccante). None se non è di queste, o se
    /// non ha risposto.
    pub fn status(queue: &str, st: &QueueState) -> Option<Reading> {
        let m = model(&st.driver)?;
        let away = st.reasons.iter().any(|r| r == "offline") || queue.starts_with(r"\\") || st.network_host.is_some();
        let go = !away
            && with(queue, |e| {
                let wait = if e.failed { RETRY } else { EVERY };
                let go = !e.busy && e.tried.is_none_or(|t| t.elapsed() >= wait);
                if go {
                    e.busy = true;
                    e.tried = Some(Instant::now());
                }
                go
            });
        if go {
            let _free = Busy(queue);
            let mut talk = Vec::new();
            let r = ask_printer(queue, m, st, &mut talk);
            with(queue, |e| {
                if let Some(got) = r {
                    e.talk = talk;
                    e.failed = got.is_none();
                    // In attesa risponde solo lo stato: la carta è quella di prima.
                    if let Some(mut n) = got {
                        if let Some((_, old)) = e.last.take().filter(|_| n.status == Some(super::STANDBY)) {
                            (n.media, n.left, n.full) = (old.media, old.left, old.full);
                        }
                        e.last = Some((Instant::now(), n));
                    }
                }
            });
        }
        if away {
            return None;
        }
        with(queue, |e| e.last.as_ref().filter(|(t, _)| t.elapsed() < OLD).map(|(t, r)| {
            let mut r = r.clone();
            if t.elapsed() > EVERY * 4 {
                // La carta resta quella, lo stato no.
                r.status = None;
            }
            r
        }))
    }

    /// `None`: adesso non è il momento (sta stampando). `Some(None)`: non ha
    /// risposto.
    fn ask_printer(queue: &str, m: super::Model, st: &QueueState, talk: &mut Vec<String>) -> Option<Option<Reading>> {
        let jobs = system_spooler().jobs(queue).ok()?;
        const STUCK: u32 = js::ERROR | js::PAPEROUT | js::BLOCKED | js::USER_INTERVENTION;
        if jobs.iter().any(|j| j.status & (js::PRINTING | js::SPOOLING) != 0 && j.status & STUCK == 0) {
            return None;
        }
        talk.push(format!("{m:?} · {}", st.port));
        let mut ok = None;
        if !with(queue, |e| e.usb) {
            talk.push("spooler:".into());
            ok = read(m, &mut |a: Ask| crate::supplies::printer_command(queue, &a.command()));
            note(&ok, talk);
        }
        if ok.is_none() {
            // Con la coda occupata si riprova dopo, non è un errore.
            if !jobs.is_empty() {
                return None;
            }
            if !st.port.to_ascii_uppercase().starts_with("USB") {
                talk.push("usb: -".into());
                return Some(None);
            }
            talk.push("usb:".into());
            let dev = device(queue, &st.port);
            if let Some(d) = &dev {
                match usb::Port::open(d) {
                    Ok(p) => ok = read(m, &mut |a: Ask| p.ask(&a.command())),
                    Err(code) => {
                        talk.push(format!("CreateFile: {code}"));
                        with(queue, |e| e.device = None);
                    }
                }
            } else {
                talk.push("?".into());
            }
            note(&ok, talk);
            with(queue, |e| e.usb = ok.is_some());
        }
        Some(ok)
    }

    fn note(r: &Option<Reading>, talk: &mut Vec<String>) {
        match r {
            Some(r) => talk.extend(r.talk.iter().cloned()),
            None => talk.push("-".into()),
        }
    }

    /// Interfaccia USB della porta della coda, solo se è di DNP o Citizen.
    fn device(queue: &str, port: &str) -> Option<String> {
        if let Some((_, d)) = with(queue, |e| e.device.clone()).filter(|(p, _)| p == port) {
            return Some(d);
        }
        let q = system_spooler().queue_details().ok()?.into_iter().find(|q| q.name == queue)?;
        let id = q.device.to_ascii_lowercase();
        let path = q.device.strip_prefix("##?#").filter(|_| id.contains("vid_1343") || id.contains("vid_1452"))?;
        let path = format!(r"\\?\{path}");
        with(queue, |e| e.device = Some((port.into(), path.clone())));
        Some(path)
    }

    /// Porta USB della stampante (usbprint.sys), con un tempo massimo.
    mod usb {
        use super::IO_WAIT;
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
        use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
        use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

        pub struct Port {
            h: HANDLE,
            event: HANDLE,
        }

        impl Drop for Port {
            fn drop(&mut self) {
                // SAFETY: maniglie aperte in `open`, chiuse una volta sola.
                unsafe {
                    CloseHandle(self.event);
                    CloseHandle(self.h);
                }
            }
        }

        impl Port {
            pub fn open(path: &str) -> Result<Self, u32> {
                let p: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                // SAFETY: percorso terminato da zero; le maniglie si chiudono in Drop.
                unsafe {
                    let h = CreateFileW(p.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
                    if h == INVALID_HANDLE_VALUE {
                        return Err(GetLastError());
                    }
                    let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
                    if event.is_null() {
                        let e = GetLastError();
                        CloseHandle(h);
                        return Err(e);
                    }
                    Ok(Self { h, event })
                }
            }

            /// Un'operazione con tempo massimo: byte passati. `start` riceve la
            /// struttura da usare e dice se è partita.
            fn run(&self, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32) -> Option<usize> {
                // SAFETY: `o` e la memoria usata da `start` restano vive finché
                // GetOverlappedResult (con attesa) dice che l'operazione è finita,
                // anche dopo un annullamento.
                unsafe {
                    let mut o: OVERLAPPED = std::mem::zeroed();
                    o.hEvent = self.event;
                    if start(self.h, &mut o) == 0 && GetLastError() != ERROR_IO_PENDING {
                        return None;
                    }
                    if WaitForSingleObject(self.event, IO_WAIT) != WAIT_OBJECT_0 {
                        CancelIoEx(self.h, &o);
                    }
                    let mut n = 0u32;
                    (GetOverlappedResult(self.h, &o, &mut n, 1) != 0).then_some(n as usize)
                }
            }

            pub fn ask(&self, cmd: &[u8; 32]) -> Option<Vec<u8>> {
                let sent = self.run(|h, o| unsafe { WriteFile(h, cmd.as_ptr(), cmd.len() as u32, std::ptr::null_mut(), o) })?;
                if sent != cmd.len() {
                    return None;
                }
                let mut out = Vec::new();
                // La risposta può arrivare a pezzi.
                for _ in 0..8 {
                    let mut buf = [0u8; 4096];
                    let Some(n) = self.run(|h, o| unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut(), o) }) else { break };
                    out.extend_from_slice(&buf[..n]);
                    if super::super::reply(&out).is_some() || out.len() > 4096 {
                        break;
                    }
                }
                (!out.is_empty()).then_some(out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(t: &str) -> Vec<u8> {
        format!("{:08}{t}", t.len()).into_bytes()
    }

    #[test]
    fn commands_are_32_bytes_and_only_read() {
        assert_eq!(&Ask::Status.command(), b"\x1bPSTATUS                        ");
        assert_eq!(&Ask::Left.command(), b"\x1bPINFO  MQTY                    ");
        assert_eq!(&Ask::Full.command(), b"\x1bPINFO  MQTY_DEFAULT            ");
        for a in [Ask::Status, Ask::Firmware, Ask::Media, Ask::Left, Ask::Full, Ask::Margin] {
            let c = a.command();
            assert!(c[2..8] == *b"STATUS" || c[2..8] == *b"INFO  ", "{a:?}");
        }
    }

    #[test]
    fn replies() {
        assert_eq!(reply(b"00000005 0000extra").as_deref(), Some(" 0000"));
        assert_eq!(reply(b"00000008MQTY0187").as_deref(), Some("MQTY0187"));
        assert_eq!(reply(b"00000006AB\r\0\0\0").as_deref(), Some("AB"));
        for bad in [&b""[..], b"0000", b"00000008MQTY", b"xxxxxxxxMQTY", b"99999999999"] {
            assert_eq!(reply(bad), None);
        }
    }

    #[test]
    fn models_from_the_driver_name() {
        for (d, m) in [("DP-DS620", Model::Ds620), ("DS-RX1", Model::Rx1), ("DNP DS80DX", Model::Ds80), ("DP-QW410", Model::Qw410), ("CITIZEN CX-02", Model::Cx02), ("CITIZEN CW-01", Model::Cw), ("DS820", Model::Ds820), ("DS40", Model::Ds40)] {
            assert_eq!(model(d), Some(m), "{d}");
        }
        for d in ["HP LaserJet DS4000", "EPSON SL-D800", "Generic CX 02", "Canon CX-02", "Microsoft Print to PDF", ""] {
            assert_eq!(model(d), None, "{d}");
        }
    }

    #[test]
    fn ds620_paper_and_prints_left() {
        let mut asked = Vec::new();
        let r = read(Model::Ds620, &mut |a| {
            asked.push(a);
            Some(answer(match a {
                Ask::Status => "00000",
                Ask::Media => "CS0 01310",
                Ask::Left => "MQTY0150",
                Ask::Full => "MDEF0200",
                _ => unreachable!(),
            }))
        })
        .unwrap();
        assert_eq!(asked, [Ask::Status, Ask::Media, Ask::Left, Ask::Full]);
        assert_eq!((r.status, r.left, r.full), (Some(0), Some(150), Some(200)));
        assert_eq!(r.media, Some(Media { code: 310, sticker: true }));
        let mut st = PrinterStatus { state: Some("idle".into()), ..Default::default() };
        apply(&r, &mut st);
        assert!(st.supplies[0].name.contains("15×20") && st.supplies[0].name.contains("150"), "{:?}", st.supplies);
        let p = st.paper.as_ref().unwrap();
        assert_eq!((p.kind, p.left, p.full), ("ribbon", Some(150), Some(200)));
        assert_eq!((st.supplies[0].level, st.supplies[0].low, st.reasons.len()), (Some(75), false, 0));
    }

    #[test]
    fn older_models_keep_a_margin() {
        let one = |m, fw: &'static str, left: &'static str| {
            read(m, &mut |a| match a {
                Ask::Status => Some(answer("00000")),
                Ask::Media => Some(answer("RX1 00300")),
                Ask::Firmware => Some(answer(fw)),
                Ask::Left => Some(answer(left)),
                Ask::Margin => Some(answer("0050")),
                Ask::Full => Some(answer("MDEF0750")),
            })
            .unwrap()
        };
        let r = one(Model::Ds40, "", "MQTY0100");
        assert_eq!((r.left, r.full), (Some(51), None));
        assert_eq!(one(Model::Ds40, "", "MQTY0010").left, Some(0));
        let r = one(Model::Rx1, "DS-RX1 02.06", "MQTY0750");
        assert_eq!((r.left, r.full), (Some(700), Some(700)));
        let r = one(Model::Rx1, "DS-RX1 01.12", "MQTY0100");
        assert_eq!((r.left, r.full), (Some(51), Some(700)));
        assert_eq!(one(Model::Rx1, "DS-RX1 01.02", "MQTY0100").full, None);
    }

    #[test]
    fn faults_become_reasons() {
        let of = |s: &'static str| {
            let r = read(Model::Ds620, &mut |a| match a {
                Ask::Status => Some(answer(s)),
                Ask::Left => Some(answer("MQTY0012")),
                _ => None,
            })
            .unwrap();
            let mut st = PrinterStatus { state: Some("idle".into()), reasons: vec!["media-empty-error".into()], ..Default::default() };
            apply(&r, &mut st);
            st
        };
        let st = of("01100");
        assert_eq!(st.reasons, ["media-empty-error", "ribbon-low-warning"]);
        assert_eq!(st.state.as_deref(), Some("stopped"));
        assert!(of("01000").reasons.contains(&"cover-open-error".to_string()));
        assert!(of("02300").reasons.contains(&"fault-2300-error".to_string()));
        assert_eq!(of("00500").state.as_deref(), Some("idle"));
        // In attesa si chiede solo lo stato.
        assert!(of("00900").supplies.is_empty());
    }

    #[test]
    fn a_printer_that_does_not_answer_is_left_alone() {
        let mut n = 0;
        assert_eq!(read(Model::Ds820, &mut |_| { n += 1; None }), None);
        assert_eq!(read(Model::Ds820, &mut |_| { n += 1; Some(b"HTTP/1.1 400".to_vec()) }), None);
        assert_eq!(n, 2);
    }
}
