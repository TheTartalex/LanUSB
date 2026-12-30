//! Programmi installati sul PC: servono a proporre le App remote e a sapere
//! con quale eseguibile un programma compare tra i processi (il catalogo
//! conosce i nomi, il sistema conosce i percorsi veri).
//!
//! * Windows: chiavi "Uninstall" del registro (64 e 32 bit, macchina e
//!   utente), con `DisplayIcon` che di solito indica l'eseguibile principale.
//! * Debian: `dpkg-query`.
//! * macOS: cartelle `.app` in /Applications.

use crate::backend::{run, Result};
use crate::catalog::{KnownApp, APPS};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    /// Eseguibile principale, se noto (percorso completo).
    pub exe: Option<String>,
}

impl InstalledApp {
    /// Nome del processo dell'eseguibile principale ("EpsonScan2").
    pub fn process_name(&self) -> Option<String> {
        let exe = self.exe.as_deref()?;
        let file = exe.rsplit(['\\', '/']).next()?;
        let file = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
        Some(file.to_string()).filter(|s| !s.is_empty())
    }
}

pub const WINDOWS_SCRIPT: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
$keys = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
Get-ItemProperty $keys | Where-Object { $_.DisplayName } | Select-Object DisplayName,DisplayVersion,Publisher,DisplayIcon,InstallLocation | ConvertTo-Json -Compress
# Una chiave che manca (il servizio non ha la sua HKCU) non è un errore.
exit 0"#;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WinEntry {
    display_name: Option<String>,
    display_version: Option<String>,
    publisher: Option<String>,
    display_icon: Option<String>,
}

/// Interpreta l'uscita JSON di [`WINDOWS_SCRIPT`] (oggetto singolo o lista).
pub fn parse_windows(json: &str) -> Vec<InstalledApp> {
    let json = json.trim();
    if json.is_empty() {
        return vec![];
    }
    let entries: Vec<WinEntry> = if json.starts_with('[') {
        serde_json::from_str(json).unwrap_or_default()
    } else {
        serde_json::from_str::<WinEntry>(json).map(|e| vec![e]).unwrap_or_default()
    };
    let mut out: Vec<InstalledApp> = entries
        .into_iter()
        .filter_map(|e| {
            let exe = e.display_icon.as_deref().and_then(|i| {
                // "C:\...\app.exe,0" oppure "\"C:\...\app.exe\"".
                let p = i.split(',').next()?.trim().trim_matches('"');
                p.to_lowercase().ends_with(".exe").then(|| p.to_string())
            });
            Some(InstalledApp { name: e.display_name?.trim().to_string(), version: e.display_version, publisher: e.publisher, exe })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// `dpkg-query -W -f '${Package}\t${Version}\n'`.
pub fn parse_dpkg(out: &str) -> Vec<InstalledApp> {
    out.lines()
        .filter_map(|l| {
            let (n, v) = l.split_once('\t')?;
            Some(InstalledApp { name: n.trim().to_string(), version: Some(v.trim().to_string()), publisher: None, exe: Some(n.trim().to_string()) })
        })
        .collect()
}

pub fn installed() -> Result<Vec<InstalledApp>> {
    if cfg!(windows) {
        Ok(parse_windows(&run("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", WINDOWS_SCRIPT])?))
    } else if cfg!(target_os = "macos") {
        let mut v = Vec::new();
        for dir in ["/Applications", "/Applications/Utilities"] {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if let Some(name) = n.strip_suffix(".app") {
                        v.push(InstalledApp { name: name.to_string(), version: None, publisher: None, exe: Some(name.to_string()) });
                    }
                }
            }
        }
        Ok(v)
    } else {
        Ok(parse_dpkg(&run("dpkg-query", &["-W", "-f", "${Package}\t${Version}\n"])?))
    }
}

/// Un programma che si può aprire: nome, eseguibile, argomenti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Program {
    pub name: String,
    pub exe: String,
    pub args: Vec<String>,
}

/// I programmi che l'utente vede nel menu (Start, applicazioni), più quelli
/// installati (`known`) che nel menu non hanno un collegamento.
pub fn startable(known: &[InstalledApp]) -> Vec<Program> {
    let mut v = if cfg!(windows) {
        let mut dirs: Vec<_> = std::env::var_os("ProgramData").map(|d| std::path::PathBuf::from(d).join(START_MENU)).into_iter().collect();
        // Il servizio lavora come sistema: i menu degli utenti si guardano uno per uno.
        let users = std::env::var_os("PUBLIC").and_then(|p| std::path::PathBuf::from(p).parent().map(std::path::Path::to_path_buf));
        dirs.extend(users.and_then(|u| std::fs::read_dir(u).ok()).into_iter().flatten().flatten().map(|u| u.path().join("AppData\\Roaming").join(START_MENU)));
        let mut v = Vec::new();
        for d in dirs {
            files(&d, "lnk", 5, &mut |p, b| {
                if let (Some((exe, args)), Some(name)) = (parse_lnk(b), p.file_stem()) {
                    v.push(Program { name: name.to_string_lossy().into_owned(), exe, args });
                }
            });
        }
        v
    } else if cfg!(target_os = "macos") {
        vec![]
    } else {
        let mut v = Vec::new();
        for d in ["/usr/share/applications", "/usr/local/share/applications"] {
            files(std::path::Path::new(d), "desktop", 2, &mut |_, b| v.extend(parse_desktop(&String::from_utf8_lossy(b))));
        }
        v
    };
    if !cfg!(target_os = "linux") {
        // Su Debian l'elenco dei pacchetti contiene librerie e servizi: basta il menu.
        v.extend(known.iter().filter_map(|a| Some(Program { name: a.name.clone(), exe: a.exe.clone()?, args: vec![] })));
    }
    tidy(v, |exe| !cfg!(windows) || std::path::Path::new(exe).is_file())
}

const START_MENU: &str = "Microsoft\\Windows\\Start Menu\\Programs";

fn files(dir: &std::path::Path, ext: &str, deep: u8, f: &mut dyn FnMut(&std::path::Path, &[u8])) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() && deep > 0 => files(&p, ext, deep - 1, f),
            Ok(_) if p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) && e.metadata().is_ok_and(|m| m.len() < 1 << 20) => {
                if let Ok(b) = std::fs::read(&p) {
                    f(&p, &b);
                }
            }
            _ => {}
        }
    }
}

/// Via i doppioni, i disinstallatori e gli strumenti di Windows (da un client
/// un prompt dei comandi del server non deve essere a portata di clic).
fn tidy(v: Vec<Program>, there: impl Fn(&str) -> bool) -> Vec<Program> {
    const NO: &[&str] = &["uninst", "unins0", "disinstalla", "\\system32\\", "\\syswow64\\", "\\explorer.exe", "msiexec", "\\package cache\\", "\\installer\\", "powershell", "\\cmd.exe", "lanusb"];
    let mut out: Vec<Program> = Vec::new();
    for p in v {
        let (name, exe) = (p.name.to_lowercase(), p.exe.to_lowercase());
        if NO.iter().any(|w| exe.contains(w) || name.contains(w)) || out.iter().any(|o| o.name.eq_ignore_ascii_case(&p.name) || o.exe.eq_ignore_ascii_case(&p.exe) && (p.args.is_empty() || o.args == p.args)) || !there(&p.exe) {
            continue;
        }
        out.push(p);
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Eseguibile e argomenti di un collegamento di Windows (formato [MS-SHLLINK]).
/// Solo i collegamenti a un `.exe` di questo PC.
pub fn parse_lnk(b: &[u8]) -> Option<(String, Vec<String>)> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize);
    if u32_at(0)? != 0x4C {
        return None;
    }
    let flags = u32_at(20)?;
    let mut at = 0x4C;
    if flags & 1 != 0 {
        at += 2 + u16_at(at)?;
    }
    if flags & 2 == 0 {
        return None;
    }
    let info = b.get(at..at.checked_add(u32_at(at)?)?)?;
    let field = |i: usize| Some(u32::from_le_bytes(info.get(i..i + 4)?.try_into().ok()?) as usize);
    if field(8)? & 1 == 0 {
        return None; // in rete: il servizio non ci arriva
    }
    let ansi = |i: usize| info.get(i..).map(|s| crate::text::decode(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]).into_owned());
    let wide = |i: usize| info.get(i..).map(|s| String::from_utf16_lossy(&s.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>()));
    let exe = if field(4)? >= 0x24 { wide(field(28)?)? + &wide(field(32)?)? } else { ansi(field(16)?)? + &ansi(field(24)?)? };
    at += info.len();
    // Nome, percorso relativo, cartella, argomenti: ciascuno se c'è.
    let mut args = String::new();
    for bit in [4, 8, 16, 32] {
        if flags & bit != 0 {
            let n = u16_at(at)? * if flags & 128 != 0 { 2 } else { 1 };
            let s = b.get(at + 2..at + 2 + n)?;
            if bit == 32 {
                args = if flags & 128 != 0 { String::from_utf16_lossy(&s.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { crate::text::decode(s).into_owned() };
            }
            at += 2 + n;
        }
    }
    // C'è chi conta anche lo zero finale: con quello dentro il programma non parte.
    exe.to_lowercase().ends_with(".exe").then(|| (exe, words(args.trim_end_matches('\0'))))
}

/// Parole di una riga di comando, con le virgolette.
fn words(s: &str) -> Vec<String> {
    let (mut out, mut w, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any || !w.is_empty() {
                    out.push(std::mem::take(&mut w));
                }
                any = false;
            }
            c => w.push(c),
        }
    }
    if any || !w.is_empty() {
        out.push(w);
    }
    out
}

/// Una voce del menu delle applicazioni di Linux.
fn parse_desktop(t: &str) -> Option<Program> {
    let main = t.split_once("[Desktop Entry]")?.1.split("\n[").next()?;
    let get = |k: &str| main.lines().find_map(|l| l.strip_prefix(k)?.trim_start().strip_prefix('=').map(|v| v.trim().to_string()));
    let yes = |k: &str| get(k).is_some_and(|v| v == "true");
    if get("Type").is_some_and(|t| t != "Application") || yes("NoDisplay") || yes("Hidden") || yes("Terminal") {
        return None;
    }
    let mut w = words(&get("Exec")?).into_iter().filter(|a| !(a.len() == 2 && a.starts_with('%')));
    Some(Program { name: get("Name")?, exe: w.next()?, args: w.collect() })
}

/// Programma del catalogo trovato installato.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogMatch {
    pub app: &'static KnownApp,
    pub installed: InstalledApp,
}

impl CatalogMatch {
    /// Nomi di processo da osservare: quelli del catalogo più l'eseguibile vero.
    pub fn process_patterns(&self) -> Vec<String> {
        let mut v: Vec<String> = self.app.processes.iter().map(|s| s.to_string()).collect();
        if let Some(p) = self.installed.process_name() {
            if !v.iter().any(|x| crate::catalog::glob_match(x, &p)) {
                v.push(p);
            }
        }
        v
    }
}

pub fn match_catalog(installed: &[InstalledApp]) -> Vec<CatalogMatch> {
    let mut out = Vec::new();
    for app in APPS {
        let found = installed.iter().find(|i| {
            let n = i.name.to_lowercase();
            app.installed_as.iter().any(|w| n.contains(w))
                // "Epson Scan" non deve prendere "Epson Scan 2".
                && !(app.id == "epson-scan" && n.contains("scan 2"))
        });
        if let Some(i) = found {
            out.push(CatalogMatch { app, installed: i.clone() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_registry_listing() {
        let json = r#"[{"DisplayName":"EPSON Scan","DisplayVersion":"3.9.4.0","Publisher":"Seiko Epson Corporation","DisplayIcon":"C:\\Windows\\escndv\\escndv.exe,0"},
            {"DisplayName":"Epson Scan 2","DisplayVersion":"6.5","Publisher":"Seiko Epson Corporation","DisplayIcon":"\"C:\\Program Files (x86)\\epson\\Epson Scan 2\\Core\\EpsonScan2.exe\""},
            {"DisplayName":"OBS Studio","DisplayIcon":"C:\\Program Files\\obs-studio\\bin\\64bit\\obs64.exe"},
            {"DisplayName":"Driver senza icona"}, {"DisplayVersion":"1"}]"#;
        let apps = parse_windows(json);
        assert_eq!(apps.len(), 4);
        let m = match_catalog(&apps);
        let ids: Vec<&str> = m.iter().map(|m| m.app.id).collect();
        assert_eq!(ids, vec!["epson-scan", "epson-scan-2", "obs"]);
        assert_eq!(m[0].installed.name, "EPSON Scan");
        assert!(m[1].process_patterns().contains(&"epsonscan2*".to_string()));
        assert_eq!(m[2].installed.process_name().as_deref(), Some("obs64"));
        // Un oggetto solo (PowerShell non mette la lista).
        assert_eq!(parse_windows(r#"{"DisplayName":"VueScan x64","DisplayIcon":"C:\\VueScan\\vuescan.exe"}"#)[0].process_name().as_deref(), Some("vuescan"));
    }

    /// Un collegamento come lo scrive Windows.
    fn lnk(path: &str, args: &str, wide: bool) -> Vec<u8> {
        let u16s = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[20..24].copy_from_slice(&(1u32 | 2 | 4 | 32 | 128).to_le_bytes());
        b.extend([3, 0, 9, 9, 9]); // elenco degli elementi, saltato
        let head = if wide { 0x24u32 } else { 0x1C };
        let ansi: Vec<u8> = path.bytes().chain([0, 0]).collect(); // percorso e coda vuota
        let mut info: Vec<u8> = [0, head, 1, 0, head, 0, head + ansi.len() as u32 - 1].iter().flat_map(|v| v.to_le_bytes()).collect();
        if wide {
            let at = head + ansi.len() as u32;
            info.extend([at, at + 2 * path.encode_utf16().count() as u32].iter().flat_map(|v| v.to_le_bytes()));
        }
        info.extend(&ansi);
        if wide {
            info.extend(u16s(path));
            info.extend([0, 0]);
        }
        let len = info.len() as u32;
        info[..4].copy_from_slice(&len.to_le_bytes());
        b.extend(info);
        for s in ["descrizione", args] {
            b.extend((s.encode_utf16().count() as u16).to_le_bytes());
            b.extend(u16s(s));
        }
        b
    }

    #[test]
    fn start_menu_shortcuts() {
        let p = r"C:\Program Files (x86)\epson\Epson Scan 2\Core\es2launcher.exe";
        for wide in [false, true] {
            let b = lnk(p, r#"/a "due parole""#, wide);
            assert_eq!(parse_lnk(&b), Some((p.to_string(), vec!["/a".to_string(), "due parole".to_string()])), "wide {wide}");
            // Un file tagliato a metà non deve fermare la ricerca.
            for n in 0..b.len() {
                let _ = parse_lnk(&b[..n]);
            }
        }
        assert_eq!(parse_lnk(&lnk(r"C:\Manuali\guida.pdf", "", true)), None);
        assert_eq!(parse_lnk(&lnk(p, "-k\0", true)), Some((p.to_string(), vec!["-k".to_string()])));
        assert_eq!(parse_lnk(&lnk(p, "\0", true)), Some((p.to_string(), vec![])));
        assert_eq!(parse_lnk(b"non un collegamento"), None);
    }

    #[test]
    fn list_without_duplicates_nor_system_tools() {
        let p = |n: &str, e: &str| Program { name: n.into(), exe: e.into(), args: vec![] };
        let v = tidy(
            vec![p("Zoom", r"C:\Zoom\Zoom.exe"), p("EPSON Scan", r"C:\Windows\twain_32\escndv\escndv.exe"), p("Epson Scan 3.9", r"c:\windows\twain_32\escndv\ESCNDV.exe"), p("Disinstalla Zoom", r"C:\Zoom\u.exe"),
                p("Zoom rimozione", r"C:\Zoom\unins000.exe"), p("Prompt dei comandi", r"C:\Windows\System32\cmd.exe"), p("Sparito", r"C:\via.exe")],
            |e| !e.ends_with("via.exe"),
        );
        assert_eq!(v.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["EPSON Scan", "Zoom"]);
    }

    #[test]
    fn linux_menu() {
        let t = "[Desktop Entry]\nType=Application\nName=XSane\nName[it]=Altro\nExec=xsane --gimp %F\n\n[Desktop Action a]\nName=No\nExec=no\n";
        assert_eq!(parse_desktop(t), Some(Program { name: "XSane".into(), exe: "xsane".into(), args: vec!["--gimp".into()] }));
        assert_eq!(parse_desktop(&t.replace("Type=Application", "Type=Application\nNoDisplay=true")), None);
    }

    #[test]
    fn dpkg_listing() {
        let apps = parse_dpkg("xsane\t0.999-12\nsane-utils\t1.2.1-7\n");
        assert_eq!(match_catalog(&apps).iter().map(|m| m.app.id).collect::<Vec<_>>(), vec!["xsane"]);
    }
}
