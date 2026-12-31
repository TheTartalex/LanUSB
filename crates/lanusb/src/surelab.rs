//! **Epson SureLab e Fujifilm DX**: inchiostri, tanica di manutenzione, rotolo
//! montato e stato, letti dal log che il loro driver scrive da solo
//! (`…\EPSON\<modello>\log`). Alla stampante e al driver non si chiede niente.
//!
//! Il driver scrive quando lavora o quando è aperto un programma della
//! stampante: negli altri momenti vale l'ultima lettura, con la sua ora. Lo
//! stato («in stampa», «manca la carta») conta solo se è di adesso.

use crate::supplies::{Paper, PrinterStatus, Supply};
use lanusb_core::tr;
use std::path::Path;
use std::time::SystemTime;

/// Uno stato più vecchio di così non è quello di adesso.
const FRESH: u64 = 120;
/// Una lettura più vecchia non si mostra.
const OLD: u64 = 30 * 86_400;
/// La fine del log basta quasi sempre; se no se ne legge di più.
const TAIL: [u64; 2] = [256 << 10, 6 << 20];
/// Inchiostro o tanica quasi finiti, in percentuale.
const LOW: u8 = 10;
/// Rotolo quasi finito, in centimetri.
const FEW_CM: u32 = 300;

/// Colori nell'ordine del driver: giallo, ciano chiaro, ciano, magenta chiaro,
/// nero, magenta («Ink Remaining Y[..] LC[..] C[..] LM[..] BK[..] M[..]»).
const INKS: [&str; 6] = ["y", "lc", "c", "lm", "k", "m"];

/// Questa stampante scrive il log che sappiamo leggere?
pub fn is_one(driver: &str) -> bool {
    let d = driver.trim().to_ascii_uppercase();
    d.starts_with("EPSON SL-") || d.starts_with("FUJIFILM") || d.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.starts_with("DX100"))
}

/// Il driver di una coda e la cartella del log («EPSON SL-D800 Series», anche
/// per la coda interna «… Com Driver»).
fn same_model(driver: &str, folder: &str) -> bool {
    plain(driver) == plain(folder)
}

/// Il nome senza «Com Driver», che la coda interna del driver ha in più.
fn plain(t: &str) -> String {
    t.to_ascii_uppercase().replace("COM DRIVER", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Di quale stampante parla una riga: il nome tra parentesi quadre in fondo.
/// Due stampanti uguali sullo stesso PC scrivono nello stesso log.
fn tag(line: &str) -> Option<&str> {
    let (_, n) = line.trim_end().strip_suffix(']')?.rsplit_once('[')?;
    n.to_ascii_uppercase().contains("COM DRIVER").then_some(n)
}

/// Le righe della stampante di `queue`, e il nome con cui il log la chiama:
/// quello della coda, o quello scritto subito dopo averla aperta. None se il
/// log non la nomina.
fn only<'a>(text: &'a str, queue: &str) -> Option<(std::borrow::Cow<'a, str>, &'a str)> {
    let (want, mut named, mut open) = (plain(queue), None, false);
    for l in text.lines() {
        if let Some((_, r)) = l.split_once("PSMOpenPrinter\tIN Name[") {
            open = r.split(']').next().is_some_and(|n| plain(n) == want);
        } else if let Some((_, r)) = l.split_once("\tIN Printer=").filter(|_| open) {
            (named, open) = (Some(r.trim()), false);
        }
    }
    let name = named.or_else(|| text.lines().filter_map(tag).find(|t| plain(t) == want))?;
    let one = text.lines().filter_map(tag).all(|t| t == name);
    // Una stampante sola: valgono anche le righe senza nome (eventi, profili).
    Some((if one { text.into() } else { text.lines().filter(|l| tag(l) == Some(name)).collect::<Vec<_>>().join("\n").into() }, name))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub inks: Vec<(&'static str, u8)>,
    /// Spazio libero nella tanica di manutenzione, in percentuale.
    pub tank: Option<u8>,
    /// Larghezza (mm), centimetri rimasti e nome della carta.
    pub paper: Option<(u32, u32, String)>,
    /// Codice del tipo di carta del driver (724 lucida, 723 satinata…).
    pub kind: Option<u32>,
    /// Ora in cui il rotolo è stato rimesso, se dopo nessuno ha detto al
    /// driver che carta è: i metri sono quelli del rotolo di prima.
    pub swapped: Option<u32>,
    /// Profilo colore usato dal driver per l'ultima stampa.
    pub profile: Option<String>,
    /// Rotolo tolto.
    pub no_paper: bool,
    pub status: Option<u32>,
    pub event: Option<u32>,
    /// Ora (secondi dalla mezzanotte) dell'ultima riga letta.
    pub clock: Option<u32>,
    /// Il log non dice che è proprio questa stampante: con due uguali sullo
    /// stesso PC può essere l'altra.
    pub guess: bool,
}

fn clock(t: &str) -> Option<u32> {
    let mut p = t.trim().split([':', '.']).map(|x| x.parse::<u32>().ok());
    let (h, m, s) = (p.next()??, p.next()??, p.next()??);
    (h < 24 && m < 60 && s < 61).then_some(h * 3600 + m * 60 + s)
}

/// I valori fra parentesi quadre dopo `key`: `key[1][2][-1]` → 1, 2, -1.
fn values(line: &str, key: &str) -> Option<Vec<i64>> {
    let mut rest = &line[line.find(key)? + key.len()..];
    let mut v = Vec::new();
    while let Some(r) = rest.strip_prefix('[') {
        let end = r.find(']')?;
        let Ok(n) = r[..end].trim().parse() else { break };
        v.push(n);
        rest = &r[end + 1..];
    }
    (!v.is_empty()).then_some(v)
}

/// Gli ultimi valori scritti nel log.
pub fn parse(text: &str) -> Reading {
    let mut r = Reading { swapped: swapped(text), profile: profile(text), ..Default::default() };
    let (mut paper, mut ink) = (false, false);
    for l in text.lines().rev() {
        let mut hit = true;
        if r.status.is_none() && l.contains("GetPrinterStatus") && l.contains("OUT 0 PrinterStatus[") {
            r.status = values(l, " PrinterStatus").and_then(|v| u32::try_from(v[0]).ok());
        } else if !paper && l.contains("GetPrinterInformation") && l.contains("PaperRemaining[") {
            let one = |k: &str| values(l, k).and_then(|v| u32::try_from(v[0]).ok());
            let (left, wide) = (one("PaperRemaining"), one("PaperWidth"));
            // Il driver chiede anche di carte che non ci sono (larghezza 1 o 4).
            match (left, wide) {
                (Some(_), Some(0)) => {
                    r.no_paper = true;
                    paper = true;
                }
                (Some(cm), Some(w)) if (80..=330).contains(&w) => {
                    r.paper = Some((w, cm, paper_name(l)));
                    r.kind = one("PaperType").or(r.kind);
                    // Senza nome si guarda la riga prima della stessa carta.
                    paper = r.paper.as_ref().is_some_and(|p| !p.2.is_empty());
                }
                _ => hit = false,
            }
        } else if !ink && l.contains("GetPrinterInformation") && l.contains("InkRemainingAmount[") {
            let v = values(l, "InkRemainingAmount").unwrap_or_default();
            // Tutti a zero: il driver non è ancora collegato alla stampante.
            if v.len() >= INKS.len() && v.iter().take(INKS.len()).any(|n| *n > 0) {
                r.inks = INKS.iter().zip(&v).filter_map(|(id, n)| u8::try_from(*n).ok().filter(|n| *n <= 100).map(|n| (*id, n))).collect();
                ink = true;
            }
        } else if r.tank.is_none() && l.contains("GetPrinterInformation") && l.contains("MaintenanceTank[") {
            r.tank = values(l, "MaintenanceTank").and_then(|v| u8::try_from(v[0]).ok()).filter(|n| *n <= 100);
        } else if r.event.is_none() && l.contains("Set Event") && l.contains("EventCode[") {
            r.event = values(l, "EventCode").and_then(|v| u32::try_from(v[0]).ok());
        } else {
            hit = false;
        }
        if hit && r.clock.is_none() {
            r.clock = l.split('\t').nth(1).and_then(clock);
        }
        if paper && ink && r.tank.is_some() && r.status.is_some() && (r.status != Some(2) || r.event.is_some()) {
            break;
        }
    }
    r
}

fn profile(text: &str) -> Option<String> {
    text.lines().rev().filter(|l| l.contains("GetReasonableOutputProfile")).filter_map(|l| l.split_once("out_strFileName:")).map(|(_, t)| t.split(" [EPSON").next().unwrap_or(t).trim().to_string()).find(|t| t.to_ascii_lowercase().ends_with(".icc"))
}

/// Quando il rotolo è stato tolto e rimesso senza dire al driver che carta è
/// (`SetPrinterInformation`, dalle impostazioni della carta di Epson).
fn swapped(text: &str) -> Option<u32> {
    let (mut out, mut at) = (false, None);
    for l in text.lines().filter(|l| l.contains("PaperRemaining[")) {
        if l.contains("SetPrinterInformation") {
            (out, at) = (false, None);
        } else if let Some(w) = values(l, "PaperWidth").map(|v| v[0]) {
            if w == 0 {
                (out, at) = (true, None);
            } else if out && (80..=330).contains(&w) {
                (out, at) = (false, l.split('\t').nth(1).and_then(clock));
            }
        }
    }
    at
}

/// «PaperTypeName[Epson SLP-SP Glossy [Family]][EPSON SL-D800…» → «Epson SLP-SP Glossy».
fn paper_name(line: &str) -> String {
    let Some((_, t)) = line.split_once("PaperTypeName[") else { return String::new() };
    let t = t.split("[Family]").next().unwrap_or(t);
    t.split(']').next().unwrap_or(t).trim().to_string()
}

/// Superficie della carta dal nome.
pub fn finish(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    [("gloss", "gloss"), ("luster", "satin"), ("lustre", "satin"), ("satin", "satin"), ("semigloss", "satin"), ("matt", "matte")].iter().rev().find(|(w, _)| n.contains(w)).map(|(_, f)| *f)
}

/// Secondi passati dall'ora `clock` del log. `now`: ora di adesso; `written`:
/// secondi dall'ultima scrittura del file, che Windows può segnare in ritardo.
fn age(clock: u32, now: u32, written: u64) -> u64 {
    let a = u64::from((now + 86_400 - clock) % 86_400);
    a + (written + 3600).saturating_sub(a) / 86_400 * 86_400
}

/// Aggiunge allo stato della coda quello che c'è nel log, letto `age` secondi fa.
pub fn apply(r: &Reading, age: u64, st: &mut PrinterStatus) {
    let name = |id: &str| match id {
        "y" => tr!("Giallo", "Yellow"),
        "lc" => tr!("Ciano chiaro", "Light cyan"),
        "c" => tr!("Ciano", "Cyan"),
        "lm" => tr!("Magenta chiaro", "Light magenta"),
        "m" => tr!("Magenta", "Magenta"),
        _ => tr!("Nero", "Black"),
    };
    let color = |id: &str| match id {
        "y" => "#FFD21A",
        "lc" => "#8AD6F4",
        "c" => "#00A4E4",
        "lm" => "#F59CC8",
        "m" => "#DB0A7C",
        _ => "#2E2E2E",
    };
    st.supplies = ["k", "c", "lc", "m", "lm", "y"]
        .iter()
        .filter_map(|id| r.inks.iter().find(|(i, _)| i == id))
        .map(|(id, n)| Supply { name: name(id).into(), level: Some(*n), color: Some(color(id).into()), kind: Some("ink".into()), low: *n <= LOW, left: None })
        .collect();
    if let Some(n) = r.tank {
        st.supplies.push(Supply { name: tr!("Tanica di manutenzione", "Maintenance tank").into(), level: Some(n), color: None, kind: Some("waste".into()), low: n <= LOW, left: None });
    }
    let mut add = |why: String| {
        if !st.reasons.contains(&why) {
            st.reasons.push(why);
        }
    };
    if r.inks.iter().any(|(_, n)| *n == 0) {
        add("marker-supply-empty-error".into());
    } else if r.inks.iter().any(|(_, n)| *n <= LOW) {
        add("marker-supply-low-warning".into());
    }
    if r.tank.is_some_and(|n| n <= LOW) {
        add("marker-waste-almost-full-warning".into());
    }
    if let Some((width, cm, name)) = &r.paper {
        if *cm <= FEW_CM {
            add("media-low-warning".into());
        }
        st.paper = Some(Paper { kind: "roll", size: None, width_mm: Some(*width), left_cm: Some(*cm), finish: finish(name), name: Some(name.clone()).filter(|n| !n.is_empty()), left: None, full: None, swapped: r.swapped.map(|c| format!("{:02}:{:02}", c / 3600, c / 60 % 60)), guess: r.guess });
    }
    if age <= FRESH {
        match r.status {
            Some(1) => st.state = Some("processing".into()),
            Some(2) => {
                st.state = Some("stopped".into());
                add(match r.event {
                    _ if r.no_paper => "media-needed-error".into(),
                    Some(NO_PAPER) => "media-needed-error".into(),
                    Some(n) => format!("fault-{n}-error"),
                    None => "other-error".into(),
                });
            }
            _ => {}
        }
    }
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    st.read_at = Some(now.saturating_sub(age));
}

/// Il codice con cui la stampante dice che non c'è carta: compare a ogni
/// cambio di rotolo e passa quando il nuovo è pronto.
const NO_PAPER: u32 = 21301;

/// Perché la stampante tiene fermo un lavoro largo `want` millimetri.
pub fn why(r: &Reading, age: u64, want: Option<f64>) -> Option<String> {
    let cm = |mm: f64| format!("{:.1}", mm / 10.0).replace('.', tr!(",", "."));
    if age <= FRESH && (r.no_paper || (r.status == Some(2) && r.event == Some(NO_PAPER))) {
        return Some(tr!("nella stampante non c'è carta, rimetti il rotolo", "there is no paper in the printer, load the roll").into());
    }
    if let (Some(w), Some((have, _, _))) = (want, &r.paper) {
        let have = f64::from(*have);
        if (w - have).abs() > 2.0 {
            return Some(tr!(
                format!("la stampa è per il rotolo da {} cm, nella stampante c'è quello da {} cm", cm(w), cm(have)),
                format!("the print is for the {} cm roll, the printer has the {} cm one", cm(w), cm(have))
            ));
        }
    }
    let n = r.event.filter(|_| age <= FRESH && r.status == Some(2))?;
    Some(tr!(format!("codice {n}, guarda lo schermo della stampante"), format!("code {n}, look at the printer screen")))
}

/// Le code che il log non nomina, e quando le si è cercate: non lo si rilegge
/// tutto a ogni giro.
static UNNAMED: std::sync::Mutex<std::collections::BTreeMap<String, std::time::Instant>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(600);

/// Prima le righe di questa coda; se il log non la nomina, le ultime scritte.
fn read_folder(dir: &Path, now: u32, queue: &str) -> Option<(Reading, u64)> {
    let list = || UNNAMED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let id = format!("{}|{queue}", dir.display());
    if list().get(&id).is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
        if let Some(r) = read_as(dir, now, Some(queue)) {
            list().remove(&id);
            return Some(r);
        }
        list().insert(id, std::time::Instant::now());
    }
    read_as(dir, now, None).map(|(r, a)| (Reading { guess: true, ..r }, a))
}

/// Legge i log più recenti della cartella finché trova carta o inchiostri.
fn read_as(dir: &Path, now: u32, queue: Option<&str>) -> Option<(Reading, u64)> {
    let mut files: Vec<(SystemTime, std::path::PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("log")))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let at = m.modified().ok()?;
            Some((m.created().map_or(at, |c| c.max(at)), e.path()))
        })
        .collect();
    files.sort_by(|a, b| b.cmp(a));
    for (_, path) in files.into_iter().take(4) {
        // Dal file aperto: nell'elenco della cartella Windows aggiorna la data
        // solo quando il driver lo chiude.
        let Ok(m) = std::fs::File::open(&path).and_then(|f| f.metadata()) else { continue };
        let written = m.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()).map_or(0, |d| d.as_secs());
        if written > OLD {
            return None;
        }
        for (i, max) in TAIL.iter().enumerate() {
            let Ok((b, cut)) = crate::printer_logs::read_end(&path, *max) else { break };
            let text = crate::printer_logs::decode(&b);
            let r = match queue {
                Some(q) => only(&text, q).map(|(t, _)| parse(&t)).unwrap_or_default(),
                None => parse(&text),
            };
            let whole = !r.inks.is_empty() && (r.paper.is_some() || r.no_paper);
            if whole || ((!cut || i + 1 == TAIL.len()) && (!r.inks.is_empty() || r.paper.is_some())) {
                let a = r.clock.map_or(written, |c| age(c, now, written));
                return Some((r, a));
            }
            if !cut {
                break;
            }
        }
    }
    None
}

/// Lettura per la coda `queue` con questo driver (bloccante). None se il driver
/// non ha ancora scritto niente.
pub fn status(queue: &str, driver: &str) -> Option<(Reading, u64)> {
    let now = clock(crate::logfile::local_now().get(11..)?)?;
    let dirs = crate::printer_logs::folders(&crate::printer_logs::roots());
    dirs.iter().filter(|(m, _)| same_model(driver, m)).filter_map(|(_, d)| read_folder(d, now, queue)).min_by_key(|(r, a)| (r.guess, *a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: &str, from: &str, text: &str) -> String {
        format!("INF\t{t}\t14952\t10304\tPSMPrinter.cpp(1081)\t{from}\t{text} [EPSON SL-D800 Series Com Driver]\r\n")
    }
    const INFO: &str = "CPSMPrinter::GetPrinterInformation";

    fn log() -> String {
        [
            line("18:21:41.000", INFO, "InfoID[12] PaperType[724] PaperRemaining[4017] PaperWidth[127] PaperTypeName[Epson SLP-SP Glossy [Family]]"),
            line("18:21:41.000", INFO, "InfoID[12] InkRemainingAmount[61][64][80][23][73][36][-1][-1]"),
            line("18:21:41.000", INFO, "InfoID[12] MaintenanceTank[92]"),
            line("18:21:42.000", "CPSMSDKMain::GetPrinterStatus", "OUT 0 PrinterStatus[4]"),
            // Richieste su carte che non ci sono e senza il nome.
            line("18:21:43.000", INFO, "InfoID[2] PaperType[84] PaperRemaining[5398] PaperWidth[1]"),
            line("18:21:43.052", INFO, "InfoID[2] PaperType[724] PaperRemaining[4017] PaperWidth[127]"),
            line("18:21:43.060", INFO, "InfoID[3] InkRemainingAmount[0][0][0][0][0][0][-1][-1]"),
        ]
        .concat()
    }

    #[test]
    fn the_driver_log_gives_ink_paper_and_status() {
        let r = parse(&log());
        assert_eq!(r.inks, [("y", 61), ("lc", 64), ("c", 80), ("lm", 23), ("k", 73), ("m", 36)]);
        assert_eq!((r.tank, r.status, r.no_paper), (Some(92), Some(4), false));
        assert_eq!(r.paper, Some((127, 4017, "Epson SLP-SP Glossy".into())));
        assert_eq!((r.clock, r.kind, r.swapped), (Some(18 * 3600 + 21 * 60 + 43), Some(724), None));
        let mut st = PrinterStatus { state: Some("idle".into()), ..Default::default() };
        apply(&r, 1, &mut st);
        assert_eq!(st.supplies.iter().map(|s| s.level.unwrap()).collect::<Vec<_>>(), [73, 80, 64, 36, 23, 61, 92]);
        assert_eq!((st.state.as_deref(), st.reasons.len()), (Some("idle"), 0));
        let p = st.paper.unwrap();
        assert_eq!((p.kind, p.finish, p.width_mm, p.left_cm), ("roll", Some("gloss"), Some(127), Some(4017)));
    }

    #[test]
    fn a_removed_roll_and_low_supplies_become_warnings() {
        let t = log()
            + &line("18:30:00.000", INFO, "InfoID[12] PaperType[724] PaperRemaining[0] PaperWidth[0] PaperTypeName[Epson SLP-SP Glossy [Family]]")
            + &line("18:30:00.000", INFO, "InfoID[12] InkRemainingAmount[9][64][80][23][73][36][-1][-1]")
            + &line("18:30:00.000", INFO, "InfoID[12] MaintenanceTank[4]")
            + &line("18:30:00.100", "CPSMPrinter::NotifyEvent", "Set Event CallbackData Handle[1] EventCode[21301] FatalErrorCode[0]")
            + &line("18:30:01.000", "CPSMSDKMain::GetPrinterStatus", "OUT 0 PrinterStatus[2]");
        let r = parse(&t);
        assert!(r.no_paper && r.paper.is_none());
        let mut st = PrinterStatus::default();
        apply(&r, 3, &mut st);
        assert_eq!(st.reasons, ["marker-supply-low-warning", "marker-waste-almost-full-warning", "media-needed-error"]);
        assert_eq!(st.state.as_deref(), Some("stopped"));
        // Letto ieri: i livelli valgono, lo stato no.
        let mut st = PrinterStatus { state: Some("idle".into()), ..Default::default() };
        apply(&r, 86_400, &mut st);
        assert_eq!(st.reasons, ["marker-supply-low-warning", "marker-waste-almost-full-warning"]);
        assert_eq!(st.state.as_deref(), Some("idle"));
        // Il codice «senza carta» si dice a parole anche mentre il rotolo si carica.
        let r = Reading { no_paper: false, paper: Some((102, 250, String::new())), ..r };
        let mut st = PrinterStatus::default();
        apply(&r, 3, &mut st);
        assert!(st.reasons.contains(&"media-needed-error".into()) && st.reasons.contains(&"media-low-warning".into()), "{:?}", st.reasons);
    }

    #[test]
    fn a_roll_put_back_keeps_the_old_metres_until_someone_sets_them() {
        let one = |t: &str, cm: u32, w: u32| line(t, INFO, &format!("InfoID[12] PaperType[724] PaperRemaining[{cm}] PaperWidth[{w}] PaperTypeName[Epson SLP-SP Glossy [Family]]"));
        let t = log() + &one("16:38:11.000", 0, 0) + &one("16:40:31.000", 5398, 102) + &one("16:41:00.000", 5397, 102);
        let r = parse(&t);
        assert_eq!(r.swapped, Some(16 * 3600 + 40 * 60 + 31));
        let mut st = PrinterStatus::default();
        apply(&r, 1, &mut st);
        assert_eq!(st.paper.unwrap().swapped.as_deref(), Some("16:40"));
        let t = t + &line("16:41:24.000", "CPSMPrinter::SetPrinterInformation", "InfoID[2] PaperType[723] PaperRemaining[5800]") + &one("16:41:26.000", 5800, 102);
        assert_eq!(parse(&t).swapped, None);
        let t = t + &line("16:42:00.000", "CData::GetReasonableOutputProfile", "out_strFileName:Epson SL-D800 Photo Paper (Glossy).icc");
        assert_eq!(parse(&t).profile.as_deref(), Some("Epson SL-D800 Photo Paper (Glossy).icc"));
    }

    #[test]
    fn why_a_job_is_stopped() {
        let r = Reading { status: Some(4), kind: Some(723), paper: Some((102, 5561, "Epson SLP-SP Luster".into())), ..Default::default() };
        // Il rotolo giusto, anche un po' più largo della stampa: niente da dire.
        assert_eq!(why(&r, 5, Some(102.0)), None);
        assert_eq!(why(&r, 5, None), None);
        let t = why(&r, 5, Some(152.0)).unwrap();
        assert!(t.contains("15") && t.contains("10"), "{t}");
        let empty = Reading { status: Some(2), event: Some(NO_PAPER), ..Default::default() };
        assert!(why(&empty, 5, Some(102.0)).is_some());
        assert_eq!(why(&empty, 5000, Some(102.0)), None, "letto troppo tempo fa");
        assert!(why(&Reading { status: Some(2), event: Some(777), ..Default::default() }, 5, None).unwrap().contains("777"));
    }

    #[test]
    fn age_of_a_reading() {
        assert_eq!(age(100, 160, 60), 60);
        // Windows non ha ancora aggiornato la data del file.
        assert_eq!(age(66_000, 66_002, 5 * 3600), 2);
        // Dopo mezzanotte, e il giorno dopo alla stessa ora.
        assert_eq!(age(86_390, 10, 20), 20);
        assert_eq!(age(1000, 1005, 86_405), 86_405);
        assert_eq!(age(1000, 5000, 3 * 86_400 + 4000), 3 * 86_400 + 4000);
    }

    #[test]
    fn models_and_folders() {
        for d in ["EPSON SL-D800 Series", "EPSON SL-D700 Series Com Driver", "FUJIFILM DX100", "DX100-II"] {
            assert!(is_one(d), "{d}");
        }
        for d in ["EPSON SC-P5000 Series", "DP-DS620", "HP LaserJet", ""] {
            assert!(!is_one(d), "{d}");
        }
        assert!(same_model("EPSON SL-D800 Series Com Driver", "EPSON SL-D800 Series"));
        assert!(!same_model("EPSON SL-D700 Series", "EPSON SL-D800 Series"));
        for (n, f) in [("Epson SLP-SP Luster", Some("satin")), ("Epson SLP-SP Glossy", Some("gloss")), ("Epson SLPP ArtMatte", Some("matte")), ("x", None)] {
            assert_eq!(finish(n), f, "{n}");
        }
    }

    #[test]
    fn the_newest_file_with_values_is_used() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("EKP_0001.log"), log()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.path().join("EKP_0002.log"), "").unwrap();
        let (r, a) = read_folder(d.path(), 18 * 3600 + 22 * 60, "EPSON SL-D800 Series").unwrap();
        assert_eq!((r.inks.len(), a, r.guess), (6, 17, false));
        assert!(read_folder(&d.path().join("manca"), 0, "x").is_none());
        // Coda con un altro nome: gli stessi valori, ma può essere un'altra.
        assert!(read_folder(d.path(), 18 * 3600 + 22 * 60, "Banco").unwrap().0.guess);
    }

    /// Due D800 sullo stesso PC, una da 12,7 e una da 15,2: stesso log.
    #[test]
    fn two_equal_printers_are_told_apart() {
        let second = |t: String| t.replace("Series Com Driver]", "Series (Copy 1) Com Driver]").replace("PaperWidth[127]", "PaperWidth[152]");
        let t = log() + &second(log()) + &log().lines().next().map(|l| format!("{l}\r\n")).unwrap();
        let wide = |t: &str, q: &str| only(t, q).map(|(t, _)| parse(&t).paper.unwrap().0);
        assert_eq!(wide(&t, "EPSON SL-D800 Series"), Some(127));
        assert_eq!(wide(&t, "EPSON SL-D800 Series (Copy 1)"), Some(152));
        assert_eq!(wide(&t, "Banco"), None);
        // Coda rinominata: il nome interno sta subito dopo l'apertura.
        let open = "INF\t10:43:20.741\t1\t2\tPSMSDKMain.cpp(202)\tCPSMSDKMain::PSMOpenPrinter\tIN Name[Banco] Event[4a10f2b0]\r\nINF\t10:43:20.750\t1\t2\tPSMPrinter.cpp(98)\tCPSMPrinter::CPSMPrinter\tIN Printer=EPSON SL-D800 Series (Copy 1) Com Driver\r\n";
        assert_eq!(wide(&format!("{open}{t}"), "Banco"), Some(152));
    }
}
