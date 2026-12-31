//! È il LanUSB vero? Il programma installato e i setup scaricati si
//! confrontano con le impronte della pagina pubblica su GitHub: un virus con
//! il nostro nome e la nostra icona non può averne una uguale.

use lanusb_core::tr;
use lanusb_core::update::{self, Version, DEFAULT_REPO};
use std::path::Path;
use std::time::Duration;

/// Esito di un confronto.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Uguale a quello pubblicato, con questo nome.
    Official(String),
    /// Questa versione non è (ancora) pubblicata: niente con cui confrontare.
    Unpublished,
    /// Diverso da quello pubblicato con lo stesso nome.
    Different,
    /// Non è tra i file pubblicati.
    Unknown,
}

/// Nome nell'elenco delle impronte del programma dentro il pacchetto.
fn inner_name(file: &str) -> String {
    let arch = match std::env::consts::ARCH {
        "x86_64" if cfg!(windows) => "x64",
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        "arm" => "armhf",
        a => a,
    };
    format!("{file}@{}-{arch}", if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "debian" })
}

fn http() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder().user_agent("LanUSB-updater").timeout(Duration::from_secs(12)).build()
}

/// Il programma che sta girando su questo PC.
pub async fn this_program() -> anyhow::Result<Verdict> {
    let exe = std::env::current_exe()?;
    let name = inner_name(if cfg!(windows) { "lanusb.exe" } else { "lanusb" });
    let sha = tokio::task::spawn_blocking(move || std::fs::read(exe.with_file_name(if cfg!(windows) { "lanusb.exe" } else { "lanusb" })).map(|b| update::sha256_hex(&b))).await??;
    let v = Version::current();
    let get = |u: String, a: &'static str| async move { http()?.get(u).header("Accept", a).send().await };
    let r = get(format!("https://api.github.com/repos/{DEFAULT_REPO}/releases/tags/v{v}"), "application/vnd.github+json").await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Verdict::Unpublished);
    }
    let rel = update::all_releases(&r.error_for_status()?.text().await?, true);
    let Some(sums) = rel.iter().flat_map(|r| &r.assets).find(|a| a.name == "SHA256SUMS.txt") else { return Ok(Verdict::Unpublished) };
    let sums = update::parse_sha256sums(&get(sums.api_url.clone(), "application/octet-stream").await?.error_for_status()?.text().await?);
    Ok(compare(&sums, &name, &sha))
}

fn compare(sums: &std::collections::BTreeMap<String, String>, name: &str, sha: &str) -> Verdict {
    match sums.get(name) {
        Some(s) if s == sha => Verdict::Official(name.into()),
        Some(_) => Verdict::Different,
        // Versioni prima della 0.5: c'erano solo le impronte dei setup.
        None => Verdict::Unpublished,
    }
}

/// Un file qualunque (un setup ricevuto, scaricato, su una chiavetta).
pub async fn file(path: &Path) -> anyhow::Result<Verdict> {
    let p = path.to_path_buf();
    let sha = tokio::task::spawn_blocking(move || std::fs::read(p).map(|b| update::sha256_hex(&b))).await??;
    let body = http()?
        .get(format!("https://api.github.com/repos/{DEFAULT_REPO}/releases?per_page=100"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    Ok(among(&body, path.file_name().and_then(|n| n.to_str()).unwrap_or_default(), &sha))
}

fn among(releases: &str, name: &str, sha: &str) -> Verdict {
    let v: serde_json::Value = serde_json::from_str(releases).unwrap_or_default();
    let assets = || v.as_array().into_iter().flatten().filter_map(|r| r["assets"].as_array()).flatten();
    let want = format!("sha256:{sha}");
    if let Some(a) = assets().find(|a| a["digest"].as_str().is_some_and(|d| d.eq_ignore_ascii_case(&want))) {
        return Verdict::Official(a["name"].as_str().unwrap_or(name).into());
    }
    if assets().any(|a| a["name"].as_str() == Some(name)) {
        Verdict::Different
    } else {
        Verdict::Unknown
    }
}

impl Verdict {
    pub fn text(&self) -> String {
        match self {
            Verdict::Official(n) => tr!(format!("è quello ufficiale ({n})"), format!("it is the official one ({n})")),
            Verdict::Unpublished => tr!("versione di prova: non è su GitHub, non c’è con cosa confrontarla", "test version: it is not on GitHub, there is nothing to compare it with").into(),
            Verdict::Different => tr!("è diverso da quello ufficiale: non usarlo", "it differs from the official one: do not use it").into(),
            Verdict::Unknown => tr!("non è tra i file pubblicati di LanUSB: non aprirlo se non sai da dove arriva", "it is not among the published LanUSB files: do not open it if you do not know where it comes from").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        let sha = update::sha256_hex(b"vero");
        let list = format!(r#"[{{"assets":[{{"name":"LanUSB-Setup-0.5.0-x64.exe","digest":"sha256:{sha}"}}]}}]"#);
        assert_eq!(among(&list, "rinominato.exe", &sha), Verdict::Official("LanUSB-Setup-0.5.0-x64.exe".into()));
        assert_eq!(among(&list, "LanUSB-Setup-0.5.0-x64.exe", "aa"), Verdict::Different);
        assert_eq!(among(&list, "gratis.exe", "aa"), Verdict::Unknown);
        assert_eq!(among("rotto", "x", "aa"), Verdict::Unknown);
        let sums = update::parse_sha256sums(&format!("{sha}  {}\n", inner_name("lanusb")));
        assert!(matches!(compare(&sums, &inner_name("lanusb"), &sha), Verdict::Official(_)));
        assert_eq!(compare(&sums, &inner_name("lanusb"), "aa"), Verdict::Different);
        assert_eq!(compare(&sums, "altro", "aa"), Verdict::Unpublished);
    }
}
