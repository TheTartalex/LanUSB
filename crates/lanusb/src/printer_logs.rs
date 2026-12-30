//! **Log dei driver delle stampanti fotografiche** nel pacchetto dei log
//! ([`crate::logpack`]): le Epson SureLab e le Fujifilm DX scrivono inchiostro,
//! carta e stati nei file del loro driver. Servono per imparare a leggerli.
//!
//! Solo lettura: non si avviano programmi del driver, non si caricano le sue
//! librerie e non si scrive nelle sue cartelle. Solo su Windows; altrove la
//! raccolta è vuota.

use crate::logpack::{scrub, PcFile};
use lanusb_core::spooler::QueueInfo;
use lanusb_core::tr;
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Sottocartella nel pacchetto.
pub const DIR: &str = "stampanti";
/// File presi da ogni cartella, dai più recenti.
const PER_FOLDER: usize = 20;
/// Byte in tutto.
const TOTAL: u64 = 20 << 20;
/// Spazio nella richiesta al server, che accetta [`crate::logpack::MAX_UPLOAD`]:
/// il resto è per i log di LanUSB. In JSON «\» e «"» contano doppio.
const JSON_ROOM: usize = 22 << 20;
/// Ultime righe con le voci di inchiostro, carta e stato, per cartella.
const KEY_LINES: usize = 300;
/// Di ogni voce si tengono comunque le ultime: gli stati, che si ripetono di
/// continuo, non devono far sparire inchiostro e carta.
const KEY_EACH: usize = 20;
/// Una riga più lunga non è testo da leggere.
const LINE: usize = 4000;
/// Tempo per le code di stampa e per i file.
const WAIT: Duration = Duration::from_secs(12);

const MAKERS: &[&str] = &["EPSON", "FUJIFILM"];
const KEYS: &[&str] = &[
    "InkRemainingAmount",
    "MaintenanceTank",
    "PaperRemaining",
    "PaperType",
    "PaperWidth",
    "PrinterStatus",
    "ChangeConnectStatus",
    "EventCode",
    "IsResetRequired",
    "FirmwareVersion",
    "OutputLogDevmode",
    "nMediaType",
    "stPaperSize",
    "eAutoRecovery",
    "Mismatch",
    "ERR\t",
    "CPSMPrinter::",
    "CPSMSDKMain::",
    "CPSMStatusMonitor::",
];

/// Cartelle di sistema e degli utenti dove un driver può tenere i log. Il
/// servizio gira come sistema: le cartelle degli utenti si cercano una a una.
pub(crate) fn roots() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut v: Vec<PathBuf> = ["ProgramData", "LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "PUBLIC"].iter().filter_map(|n| var(n)).collect();
    let users = var("PUBLIC").and_then(|p| p.parent().map(Path::to_path_buf));
    for u in users.iter().filter_map(|u| std::fs::read_dir(u).ok()).flatten().flatten() {
        let app = u.path().join("AppData");
        // VirtualStore: dove Windows sposta le scritture dei programmi vecchi.
        let virt = app.join("Local").join("VirtualStore");
        v.extend([app.join("Local"), app.join("Roaming"), virt.join("ProgramData"), virt.join("Program Files"), virt.join("Program Files (x86)")]);
    }
    v
}

/// `<radice>\EPSON\<modello>\log` e `<radice>\FUJIFILM\<modello>\log`: modello
/// e cartella, ognuna una volta sola.
pub(crate) fn folders(roots: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for r in roots {
        for maker in MAKERS {
            let mut found: Vec<PathBuf> = std::fs::read_dir(r.join(maker)).into_iter().flatten().flatten().map(|e| e.path()).collect();
            found.sort();
            for m in found {
                let log = m.join("log");
                if log.is_dir() && seen.insert(std::fs::canonicalize(&log).unwrap_or_else(|_| log.clone())) {
                    let model = m.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    out.push((format!("{maker} {model}"), log));
                }
            }
        }
    }
    out
}

struct Found {
    /// Posizione in [`folders`].
    folder: usize,
    name: String,
    path: PathBuf,
    at: SystemTime,
    size: u64,
}

/// I `.log` più recenti di una cartella e quanti ne restano fuori.
fn newest(folder: usize, dir: &Path) -> std::io::Result<(Vec<Found>, usize)> {
    let mut v: Vec<Found> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("log")))
        .filter_map(|e| {
            let m = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            // Windows aggiorna la data del file aperto solo alla chiusura: quello
            // di adesso si riconosce da quando è nato.
            let at = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let at = if cfg!(windows) { m.created().map_or(at, |c| c.max(at)) } else { at };
            Some(Found { folder, name: e.file_name().to_string_lossy().into_owned(), path: e.path(), at, size: m.len() })
        })
        .collect();
    v.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.name.cmp(&a.name)));
    let left = v.len().saturating_sub(PER_FOLDER);
    v.truncate(PER_FOLDER);
    Ok((v, left))
}

/// Gli ultimi `max` byte di un file (tutto, se è più corto).
pub(crate) fn read_end(path: &Path, max: u64) -> std::io::Result<(Vec<u8>, bool)> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let mut head = [0u8; 2];
    // Pari: un testo UTF-16 non va letto a metà carattere.
    let from = len.saturating_sub(max).next_multiple_of(2);
    let mut out = Vec::new();
    if from > 0 {
        // Il segno di UTF-16 sta all'inizio del file.
        if f.read(&mut head)? == 2 && matches!(head, [0xFF, 0xFE] | [0xFE, 0xFF]) {
            out.extend(head);
        }
        f.seek(SeekFrom::Start(from))?;
    }
    f.take(max).read_to_end(&mut out)?;
    Ok((out, from > 0))
}

/// Testo di un log: UTF-8, UTF-16 (con o senza segno iniziale) o la codifica
/// di Windows, che per le lettere accentate è come Latin-1.
pub(crate) fn decode(b: &[u8]) -> String {
    let utf16 = |b: &[u8], big: bool| {
        let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&u)
    };
    match b {
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, false),
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => return decode(rest),
        _ => {}
    }
    let some = &b[..b.len().min(4096)];
    let zeros = |odd: usize| some.iter().skip(odd).step_by(2).filter(|c| **c == 0).count();
    if some.len() >= 8 && zeros(1) * 10 > some.len() * 3 {
        return utf16(b, false);
    }
    match std::str::from_utf8(b) {
        Ok(t) => t.into(),
        // Un carattere tagliato all'inizio o alla fine non cambia la codifica.
        Err(_) if String::from_utf8_lossy(b).matches('\u{FFFD}').count() <= 6 && !b.is_empty() => String::from_utf8_lossy(b).into_owned(),
        Err(_) => b.iter().map(|c| char::from(*c)).collect(),
    }
}

/// Senza le righe che il driver ripete uguali ogni secondo: ne resta una ogni
/// [`REPEAT`]. Una riga torna appena il suo valore cambia.
fn collapse(t: &str) -> String {
    const REPEAT: usize = 2000;
    let mut last: std::collections::HashMap<String, (&str, usize)> = std::collections::HashMap::new();
    let mut out = String::with_capacity(t.len() / 4);
    for (i, l) in t.split_inclusive('\n').enumerate() {
        // Tipo, ora, processo e thread cambiano sempre: conta il resto.
        let mut p = l.splitn(5, '\t');
        let text = match (p.next(), p.next(), p.next(), p.next(), p.next()) {
            (Some("INF"), Some(_), Some(_), Some(_), Some(text)) => text,
            _ => {
                out.push_str(l);
                continue;
            }
        };
        let kind: String = text.chars().filter(|c| !c.is_ascii_digit()).collect();
        let old = last.get(&kind);
        if old.is_some_and(|(t, at)| *t == text && i - at < REPEAT) {
            continue;
        }
        last.insert(kind, (text, i));
        out.push_str(l);
    }
    out
}

fn json_len(t: &str) -> usize {
    t.bytes().map(|c| match c {
        b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 2,
        0..=0x1F => 6,
        _ => 1,
    }).sum()
}

/// Le righe che contano, dalla più vecchia: le ultime [`KEY_LINES`] e, di
/// ogni voce, almeno le ultime [`KEY_EACH`].
fn key_lines<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let hits: Vec<&str> = lines.iter().copied().filter(|l| l.len() <= LINE && KEYS.iter().any(|k| l.contains(k))).collect();
    let mut keep: BTreeSet<usize> = (hits.len().saturating_sub(KEY_LINES)..hits.len()).collect();
    for k in KEYS {
        keep.extend(hits.iter().enumerate().rev().filter(|(_, l)| l.contains(k)).take(KEY_EACH).map(|(i, _)| i));
    }
    keep.into_iter().map(|i| hits[i]).collect()
}

/// Copie dei log, elenco di quello che si è trovato e righe che contano.
fn read_logs(roots: &[PathBuf], total: u64, room: usize) -> (Vec<PcFile>, String) {
    let dirs = folders(roots);
    let mut report = String::new();
    if dirs.is_empty() {
        return (Vec::new(), tr!("Nessuna cartella di log dei driver Epson o Fujifilm.\n", "No log folder of the Epson or Fujifilm drivers.\n").into());
    }
    let mut all = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (i, (model, dir)) in dirs.iter().enumerate() {
        let mut t = format!("{model}: {}\n", dir.display());
        match newest(i, dir) {
            Ok((v, left)) => {
                if v.is_empty() {
                    t.push_str(tr!("  nessun file .log\n", "  no .log file\n"));
                }
                if left > 0 {
                    t.push_str(&tr!(format!("  altri {left} file più vecchi non presi\n"), format!("  {left} older files not taken\n")));
                }
                all.extend(v);
            }
            Err(e) => t.push_str(&tr!(format!("  cartella non leggibile: {e}\n"), format!("  folder not readable: {e}\n"))),
        }
        notes.push(t);
    }
    // Il limite in tutto va ai più recenti, di qualunque stampante siano.
    all.sort_by_key(|f| std::cmp::Reverse(f.at));
    let (mut bytes, mut json) = (0u64, 0usize);
    let mut taken: Vec<(usize, SystemTime, PcFile)> = Vec::new();
    for f in &all {
        let when = stamp(f.at);
        let name = &f.name;
        let line = if bytes >= total || json >= room {
            skipped(f, &when)
        } else {
            match read_end(&f.path, total - bytes) {
                Ok((b, cut)) => {
                    bytes += b.len() as u64;
                    let all_text = collapse(&scrub(&decode(&b)));
                    let text = fit(&all_text, room - json);
                    if text.is_empty() && !all_text.is_empty() {
                        // Non ci sta più nemmeno una riga.
                        json = room;
                        notes[f.folder].push_str(&skipped(f, &when));
                        continue;
                    }
                    let cut = cut || text.len() < all_text.len();
                    json += json_len(text);
                    let label = format!("{DIR}/{}_{name}", dirs[f.folder].0);
                    taken.push((f.folder, f.at, PcFile { name: unique(&taken, label), text: text.into() }));
                    if cut {
                        tr!(format!("  preso, solo la fine: {name} ({} byte, {when})\n", f.size), format!("  taken, only the end: {name} ({} bytes, {when})\n", f.size))
                    } else {
                        tr!(format!("  preso: {name} ({} byte, {when})\n", f.size), format!("  taken: {name} ({} bytes, {when})\n", f.size))
                    }
                }
                // Il driver può tenerlo aperto solo per sé: si va avanti.
                Err(e) => tr!(format!("  non leggibile: {name} ({e})\n"), format!("  not readable: {name} ({e})\n")),
            }
        };
        notes[f.folder].push_str(&line);
    }
    report.push_str(&notes.join("\n"));
    let mut keys = String::new();
    for (i, (model, _)) in dirs.iter().enumerate() {
        let mut files: Vec<&(usize, SystemTime, PcFile)> = taken.iter().filter(|t| t.0 == i).collect();
        files.sort_by_key(|t| t.1);
        let lines: Vec<&str> = files.iter().flat_map(|t| t.2.text.lines()).collect();
        let k = key_lines(&lines);
        keys.push_str(&format!("== {model} ==\n"));
        if k.is_empty() {
            keys.push_str(tr!("(nessuna riga con le voci cercate)\n", "(no line with the entries searched for)\n"));
        }
        for l in k {
            keys.push_str(l);
            keys.push('\n');
        }
        keys.push('\n');
    }
    let mut out = vec![PcFile { name: format!("{DIR}/righe-chiave.txt"), text: keys }];
    out.extend(taken.into_iter().map(|t| t.2));
    (out, report)
}

/// La fine del testo che in JSON sta in `room`, da un inizio di riga.
fn fit(t: &str, room: usize) -> &str {
    if json_len(t) <= room {
        return t;
    }
    let mut n = 0;
    let mut at = t.len();
    for l in t.split_inclusive('\n').rev() {
        n += json_len(l);
        if n > room {
            break;
        }
        at -= l.len();
    }
    &t[at..]
}

fn skipped(f: &Found, when: &str) -> String {
    tr!(format!("  saltato, troppi dati: {} ({} byte, {when})\n", f.name, f.size), format!("  skipped, too much data: {} ({} bytes, {when})\n", f.name, f.size))
}

fn stamp(t: SystemTime) -> String {
    crate::logfile::local_minute(t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn unique(taken: &[(usize, SystemTime, PcFile)], name: String) -> String {
    let mut out = name.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.2.name.eq_ignore_ascii_case(&out)) {
        out = match name.rsplit_once('.') {
            Some((a, b)) => format!("{a}-{n}.{b}"),
            None => format!("{name}-{n}"),
        };
        n += 1;
    }
    out
}

// ------------------------------------------------------------ code di stampa

/// Una coda di queste stampanti? Le DNP di solito hanno solo il modello nel
/// nome e nel driver («DP-DS620», «DS-RX1»); 1343 e 1452 sono i numeri USB di
/// Citizen e DNP.
fn photo_queue(q: &QueueInfo) -> bool {
    let t = format!("{} {}", q.name, q.driver).to_ascii_uppercase();
    let word = |w: &str| t.split(|c: char| !c.is_ascii_alphanumeric()).any(|x| x == w);
    ["DNP", "CITIZEN", "EPSON", "FUJIFILM", "DS620", "DS820", "QW410"].iter().any(|w| t.contains(w)) || ["DS40", "DS80", "RX1", "RX1HS", "DX100"].iter().any(|w| word(w)) || {
        let d = q.device.to_ascii_lowercase();
        d.contains("vid_1343") || d.contains("vid_1452")
    }
}

/// Code di stampa di queste stampanti, con lo stato che ne dà Windows.
fn queues_report(list: &[QueueInfo]) -> String {
    let mut t = String::new();
    for q in list.iter().filter(|q| photo_queue(q)) {
        t.push_str(&tr!(
            format!("{}\n  driver: {}\n  porta: {}\n", q.name, q.driver, q.port),
            format!("{}\n  driver: {}\n  port: {}\n", q.name, q.driver, q.port)
        ));
        if !q.device.is_empty() {
            t.push_str(&format!("  USB: {}\n", q.device));
        }
        if let Some(s) = lanusb_core::spooler::windows_queue_state(&q.name) {
            #[cfg(windows)]
            crate::dnp::status(&q.name, &s);
            let state = [s.state.unwrap_or_default(), s.reasons.join(", ")].join(" ");
            t.push_str(&tr!(format!("  stato: {}\n", state.trim()), format!("  state: {}\n", state.trim())));
        }
        // Quello che il driver dice allo spooler e, per DNP e Citizen, le
        // risposte della stampante ([`crate::dnp`]).
        for (k, v) in if crate::surelab::is_one(&q.driver) { Vec::new() } else { crate::supplies::driver_values(&q.name) } {
            t.push_str(&format!("  {k} = {v}\n"));
        }
        #[cfg(windows)]
        for l in crate::dnp::last_talk(&q.name) {
            t.push_str(&format!("  {l}\n"));
        }
    }
    if t.is_empty() {
        t.push_str(tr!("Nessuna coda di stampa DNP, Citizen, Epson o Fujifilm.\n", "No DNP, Citizen, Epson or Fujifilm print queue.\n"));
    }
    let errors = crate::userprint::windows_errors();
    if !errors.is_empty() {
        t.push_str(tr!("\nErrori di stampa di Windows, ultimo giorno\n\n", "\nWindows print errors, last day\n\n"));
        for e in errors {
            t.push_str(&e);
            t.push('\n');
        }
    }
    t
}

/// Tutto quello che va nel pacchetto. Il riepilogo e le righe che contano sono
/// i primi: un server di prima della 0.4.17 tiene solo i primi file.
pub async fn collect() -> Vec<PcFile> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let queues = tokio::task::spawn_blocking(|| match lanusb_core::spooler::system_spooler().queue_details() {
        Ok(q) => queues_report(&q),
        Err(e) => tr!(format!("Code di stampa non lette: {e}\n"), format!("Print queues not read: {e}\n")),
    });
    let logs = tokio::task::spawn_blocking(|| read_logs(&roots(), TOTAL, JSON_ROOM));
    let (queues, logs) = tokio::join!(tokio::time::timeout(WAIT, queues), tokio::time::timeout(WAIT, logs));
    let late = || tr!("Non finito in tempo.\n", "Not finished in time.\n").to_string();
    let queues = queues.ok().and_then(Result::ok).unwrap_or_else(late);
    let (files, report) = logs.ok().and_then(Result::ok).unwrap_or_else(|| (Vec::new(), late()));
    let mut out = vec![PcFile { name: format!("{DIR}/riepilogo.txt"), text: scrub(&summary(&report, &queues)) }];
    out.extend(files);
    out
}

fn summary(report: &str, queues: &str) -> String {
    tr!(
        format!("Stampanti fotografiche di questo PC\n\nLog dei driver Epson e Fujifilm\n\n{report}\nCode di stampa\n\n{queues}"),
        format!("Photo printers of this PC\n\nLogs of the Epson and Fujifilm drivers\n\n{report}\nPrint queues\n\n{queues}")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, dir: &str, name: &str, bytes: &[u8], age: u64) {
        let d = root.join(dir);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(name);
        std::fs::write(&f, bytes).unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 - age);
        std::fs::File::options().write(true).open(f).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn repeated_lines_are_kept_once() {
        let l = |t: &str, m: &str| format!("INF\t10:00:{t}\t1\t2\tx.cpp(1)\t{m}\r\n");
        let t = [l("00", "Status[0]"), l("01", "Status[0]"), l("02", "Status[1]"), l("03", "Ink[5]"), l("04", "Status[1]"), l("05", "Status[0]"), "ERR\ta\r\n".into(), "ERR\ta\r\n".into()].concat();
        let c = collapse(&t);
        let at: Vec<&str> = c.lines().map(|l| l.split('\t').nth(1).unwrap()).collect();
        assert_eq!(at, ["10:00:00", "10:00:02", "10:00:03", "10:00:05", "a", "a"]);
    }

    #[test]
    fn driver_logs_are_copied_and_listed() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "EPSON/SL-D800 Series/log", "_EKP1.log", b"CPSMPrinter::GetPrinterInformation InkRemainingAmount=[1][2]\nC:\\Users\\Mario Rossi\\x\nniente\n", 10);
        put(r, "EPSON/SL-D800 Series/log", "_EKP2.LOG", b"PaperRemaining=40\n", 5);
        put(r, "EPSON/SL-D800 Series/log", "altro.dat", b"PaperRemaining=1\n", 1);
        put(r, "FUJIFILM/DX100/log", "_EKP1.log", &[0xFF, 0xFE, b'E', 0, b'v', 0, b'e', 0, b'n', 0, b't', 0, b'C', 0, b'o', 0, b'd', 0, b'e', 0], 7);
        put(r, "EPSON/Scanner", "a.log", b"PaperType\n", 1);
        // La stessa radice due volte (ProgramFiles e ProgramW6432).
        let (files, report) = read_logs(&[r.to_path_buf(), r.to_path_buf(), r.join("manca")], TOTAL, JSON_ROOM);
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["stampanti/righe-chiave.txt", "stampanti/EPSON SL-D800 Series__EKP2.LOG", "stampanti/FUJIFILM DX100__EKP1.log", "stampanti/EPSON SL-D800 Series__EKP1.log"]);
        assert_eq!(files[0].text, "== EPSON SL-D800 Series ==\nCPSMPrinter::GetPrinterInformation InkRemainingAmount=[1][2]\nPaperRemaining=40\n\n== FUJIFILM DX100 ==\nEventCode\n\n");
        assert!(files[3].text.contains("C:\\Users\\UTENTE\\x"), "{}", files[3].text);
        assert!(report.contains("_EKP2.LOG") && !report.contains("altro.dat"), "{report}");
    }

    #[test]
    fn no_printer_folder_is_not_an_error() {
        let d = tempfile::tempdir().unwrap();
        let (files, report) = read_logs(&[d.path().to_path_buf()], TOTAL, JSON_ROOM);
        assert!(files.is_empty() && !report.is_empty());
    }

    #[test]
    fn limits_favour_the_most_recent() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..25u64 {
            put(d.path(), "EPSON/SL-D700 Series/log", &format!("_{i:02}.log"), "0123456789\n".repeat(10).as_bytes(), i);
        }
        // 20 file per cartella; 350 byte in tutto: tre interi e la fine del quarto.
        let (files, report) = read_logs(&[d.path().to_path_buf()], 350, JSON_ROOM);
        let names: Vec<&str> = files.iter().skip(1).map(|f| f.name.rsplit('_').next().unwrap()).collect();
        assert_eq!(names, ["00.log", "01.log", "02.log", "03.log"]);
        assert_eq!(files[4].text.len(), 20);
        assert_eq!(report.lines().filter(|l| l.contains(".log (")).count(), 20, "{report}");
        // Lo spazio in JSON: solo righe intere, dalla fine.
        let (files, _) = read_logs(&[d.path().to_path_buf()], TOTAL, 130);
        assert_eq!(files.iter().skip(1).map(|f| f.text.len()).collect::<Vec<_>>(), [110]);
    }

    #[test]
    fn repeated_states_do_not_hide_ink_and_paper() {
        let mut v = vec!["InkRemainingAmount=[80]".to_string(), "a".repeat(LINE) + "PaperType"];
        v.extend((0..1000).map(|i| format!("PrinterStatus={i}")));
        let l: Vec<&str> = v.iter().map(String::as_str).collect();
        let k = key_lines(&l);
        assert_eq!(k.len(), KEY_LINES + 1);
        assert_eq!((k[0], *k.last().unwrap()), ("InkRemainingAmount=[80]", "PrinterStatus=999"));
    }

    #[test]
    fn text_encodings() {
        assert_eq!(decode("però".as_bytes()), "però");
        assert_eq!(decode(b"a\xF2\xF2\xF2\xF2\xF2\xF2\xF2b"), "aòòòòòòòb");
        let wide: Vec<u8> = "PaperType[Glossy]".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "PaperType[Glossy]");
        assert_eq!(decode(b""), "");
        // La fine di un UTF-16 resta UTF-16.
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.log");
        let mut b = vec![0xFE, 0xFF];
        b.extend("uno due tre".encode_utf16().flat_map(u16::to_be_bytes));
        std::fs::write(&f, &b).unwrap();
        let (end, cut) = read_end(&f, 7).unwrap();
        assert!(cut);
        assert_eq!(decode(&end), "tre");
    }

    #[test]
    fn queues_of_photo_printers() {
        let q = |name: &str, driver: &str, device: &str| QueueInfo { name: name.into(), driver: driver.into(), port: "USB001".into(), device: device.into() };
        for (n, d, u) in [("Foto", "DP-DS620", ""), ("DS-RX1", "DS-RX1", ""), ("Lab", "EPSON SL-D800", ""), ("CITIZEN CX-02", "x", ""), ("Foto", "x", "usb#VID_1452&PID_9201#1")] {
            assert!(photo_queue(&q(n, d, u)), "{n} {d}");
        }
        assert!(!photo_queue(&q("Ufficio", "HP LaserJet DS4000", "usb#VID_03F0&PID_0001#1")));
        let t = queues_report(&[q("Lab", "EPSON SL-D800", ""), q("Ufficio", "HP", "")]);
        assert!(t.contains("EPSON SL-D800") && !t.contains("Ufficio"), "{t}");
        assert!(!queues_report(&[]).is_empty());
    }
}
