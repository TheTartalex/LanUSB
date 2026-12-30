//! Errori del sistema detti in parole semplici.
//!
//! «Connection refused (os error 111)» non dice niente a chi usa il
//! programma, e su Windows, Debian e macOS la stessa cosa ha testi e numeri
//! diversi. Qui la frase del sistema diventa la nostra, uguale ovunque e nella
//! lingua giusta; il numero resta tra parentesi, serve a chi dà assistenza. Nel
//! log rimane il testo originale.

use crate::tr;
use std::borrow::Cow;
use std::io::{Error, ErrorKind};

/// La frase per il codice `n` di questo sistema. `None`: meglio quella che dà
/// il sistema.
fn meaning(n: i32) -> Option<&'static str> {
    // Codici che la libreria di Rust non sa raggruppare.
    let own = match (cfg!(windows), n) {
        (true, 32 | 33) => Some(tr!("è in uso da un altro programma", "it is in use by another program")),
        (true, 21 | 1167) | (false, 6 | 19) => Some(tr!("il dispositivo non è collegato o non è pronto", "the device is not connected or not ready")),
        (true, 1117) | (false, 5) => Some(tr!("il dispositivo non risponde: prova a staccarlo e riattaccarlo", "the device does not respond: try unplugging and replugging it")),
        (true, 53 | 64 | 67 | 1231) => Some(tr!("la cartella di rete non si raggiunge", "the network folder cannot be reached")),
        (true, 86 | 1326) => Some(tr!("nome utente o password non corretti", "wrong user name or password")),
        (true, 1722) => Some(tr!("il servizio di stampa di Windows è fermo", "the Windows print service is stopped")),
        (true, 1801) => Some(tr!("la stampante non c'è più in Windows", "the printer is no longer in Windows")),
        _ => None,
    };
    own.or_else(|| of_kind(Error::from_raw_os_error(n).kind()))
}

fn of_kind(k: ErrorKind) -> Option<&'static str> {
    Some(match k {
        ErrorKind::ConnectionRefused => tr!("non risponde nessuno: il programma o il servizio è spento", "nobody answers: the program or service is off"),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe | ErrorKind::NotConnected => tr!("il collegamento si è interrotto", "the connection was interrupted"),
        ErrorKind::TimedOut => tr!("nessuna risposta in tempo", "no answer in time"),
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown => tr!("non si raggiunge: PC spento o rete scollegata", "cannot be reached: PC off or network disconnected"),
        ErrorKind::AddrInUse => tr!("la porta è già usata da un altro programma", "the port is already used by another program"),
        ErrorKind::AddrNotAvailable => tr!("questo indirizzo non è più di questo PC", "this address no longer belongs to this PC"),
        ErrorKind::NotFound => tr!("non c'è: spostato, eliminato o scollegato", "not there: moved, deleted or disconnected"),
        ErrorKind::PermissionDenied => tr!("manca il permesso", "permission is missing"),
        ErrorKind::AlreadyExists => tr!("esiste già", "it already exists"),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => tr!("il disco è pieno: libera un po' di spazio", "the disk is full: free up some space"),
        ErrorKind::ReadOnlyFilesystem => tr!("il disco è in sola lettura", "the disk is read-only"),
        ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => tr!("è in uso da un altro programma", "it is in use by another program"),
        ErrorKind::OutOfMemory => tr!("memoria esaurita", "out of memory"),
        _ => return None,
    })
}

/// Un messaggio per l'utente con dentro, forse, una frase del sistema:
/// «coda non letta: Connection refused (os error 111)» → «coda non letta: non
/// risponde nessuno… (errore 111)». Il resto non si tocca.
pub fn text(msg: &str) -> Cow<'_, str> {
    const MARK: &str = " (os error ";
    if !msg.contains(MARK) {
        return Cow::Borrowed(msg);
    }
    let mut out = String::with_capacity(msg.len());
    let mut rest = msg;
    while let Some(at) = rest.find(MARK) {
        let after = &rest[at + MARK.len()..];
        let Some((n, tail)) = after.split_once(')').and_then(|(n, t)| Some((n.parse::<i32>().ok()?, t))) else {
            out.push_str(&rest[..at + MARK.len()]);
            rest = after;
            continue;
        };
        let head = &rest[..at];
        // Dove comincia la frase del sistema.
        let from = [": ", "\n", " · ", "(", "→ "].iter().filter_map(|s| head.rfind(s).map(|i| i + s.len())).max().unwrap_or(0);
        match meaning(n) {
            Some(m) => {
                out.push_str(&head[..from]);
                out.push_str(m);
            }
            None => out.push_str(head.trim_end_matches(['.', ' '])),
        }
        out.push_str(&tr!(format!(" (errore {n})"), format!(" (error {n})")));
        rest = tail;
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Per i messaggi che partono in JSON (`#[serde(serialize_with)]`).
pub fn serialize<S: serde::Serializer>(msg: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&text(msg))
}

/// Un comando come lo si dice a voce: il programma senza percorso e l'azione,
/// senza opzioni («C:\…\usbipd.exe detach --busid 1-2» → «usbipd detach»).
/// Quello intero è nel log.
pub fn command(cmd: &str) -> String {
    let cmd = cmd.trim();
    let low = cmd.to_ascii_lowercase();
    // Un percorso di Windows può avere spazi: il programma finisce a «.exe».
    let end = low.find(".exe").map(|i| i + 4).or_else(|| cmd.find(char::is_whitespace)).unwrap_or(cmd.len());
    let (program, args) = cmd.split_at(end);
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = if name.to_ascii_lowercase().ends_with(".exe") { &name[..name.len() - 4] } else { name };
    let verb = args.trim_start_matches('"').split_whitespace().next().filter(|w| w.chars().count() <= 24 && w.chars().all(|c| c.is_alphanumeric() || c == '-') && !w.starts_with('-') && !w.starts_with(|c: char| c.is_ascii_digit()));
    match verb {
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    }
}

/// « (codice 5)» quando il comando ne ha dato uno.
pub(crate) fn code(code: Option<i32>) -> String {
    code.map(|c| tr!(format!(" (codice {c})"), format!(" (code {c})"))).unwrap_or_default()
}

/// «: perché», solo se c'è un perché.
pub(crate) fn why(detail: &str) -> String {
    let d = detail.trim();
    if d.is_empty() { String::new() } else { format!(": {}", text(d)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_sentences_become_ours() {
        let refused = if cfg!(windows) { 10061 } else if cfg!(target_os = "macos") { 61 } else { 111 };
        let e = Error::from_raw_os_error(refused);
        let t = text(&format!("coda di stampa non letta: {e}")).into_owned();
        assert!(t.starts_with("coda di stampa non letta: "), "{t}");
        assert!(!t.contains("os error") && t.contains(&refused.to_string()), "{t}");
        assert!(t.contains(of_kind(ErrorKind::ConnectionRefused).unwrap()), "{t}");
        // Il testo che segue resta, anche con due errori.
        let t = text(&format!("A: {e} · B: {e}. Scegline un'altra.")).into_owned();
        assert_eq!(t.matches(of_kind(ErrorKind::ConnectionRefused).unwrap()).count(), 2, "{t}");
        assert!(t.starts_with("A: ") && t.contains(" · B: ") && t.ends_with(". Scegline un'altra."), "{t}");
    }

    #[test]
    fn other_messages_are_untouched() {
        for m in ["", "tutto bene", "carta finita (codice 3)", "strano (os error boh)", "strano (os error "] {
            assert_eq!(text(m), m);
        }
        // Codice sconosciuto: la frase del sistema resta, cambia solo la coda.
        let t = text("cosa: Bizzarro. (os error 99999)").into_owned();
        assert!(t.starts_with("cosa: Bizzarro (") && t.contains("99999"), "{t}");
    }

    #[test]
    fn commands_are_short() {
        assert_eq!(command(r"C:\Program Files\usbipd-win\usbipd.exe detach --busid 1-2"), "usbipd detach");
        assert_eq!(command("lpq -P Coda"), "lpq");
        assert_eq!(command("/usr/sbin/cupsenable DNP_DS620"), "cupsenable");
        assert_eq!(command("powershell -NoProfile -Command Get-Printer"), "powershell");
        assert_eq!(command("stampa AutoShare"), "stampa AutoShare");
        assert_eq!(command(""), "");
    }
}
