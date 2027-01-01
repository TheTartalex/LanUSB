//! Aggiornamenti: il principale legge le versioni da un GitHub finto,
//! scarica i pacchetti verificando le impronte e li tiene per le postazioni.

use axum::routing::get;
use axum::Router;
use lanusb::updater::Updater;
use lanusb_core::update::{sha256_hex, PackageTarget, ServerDecision, UpdateSettings, Version};

fn moved(to: &str) -> (axum::http::StatusCode, [(&'static str, String); 1]) {
    (axum::http::StatusCode::MOVED_PERMANENTLY, [("location", to.to_string())])
}

async fn fake_github(win: Vec<u8>, deb: Vec<u8>, tamper: bool) -> String {
    fake_github_at(Version(Version::current().0, Version::current().1 + 1, 0), win, deb, tamper).await
}

async fn fake_github_at(next: Version, win: Vec<u8>, deb: Vec<u8>, tamper: bool) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let sums = format!("{}  {}\n{}  {}\n", sha256_hex(&win), PackageTarget::WindowsX64.asset_name(next), sha256_hex(if tamper { b"altro" } else { &deb }), PackageTarget::DebianAmd64.asset_name(next));
    let releases = serde_json::json!([{
        "tag_name": format!("v{next}"), "draft": false, "prerelease": false, "body": "Novità",
        "assets": [
            {"name": PackageTarget::WindowsX64.asset_name(next), "url": format!("{base}/a/1"), "size": win.len()},
            {"name": PackageTarget::DebianAmd64.asset_name(next), "url": format!("{base}/a/2"), "size": deb.len()},
            {"name": "SHA256SUMS.txt", "url": format!("{base}/a/3"), "size": sums.len()}
        ]
    }])
    .to_string();
    let tag = serde_json::from_str::<serde_json::Value>(&releases).unwrap()[0].to_string();
    let (releases2, tag2) = (releases.clone(), tag.clone());
    let app = Router::new()
        // Repository rinominato: come GitHub, 301 verso il suo identificativo.
        .route("/repos/o/vecchio/releases", get(|| async { moved("/repositories/7/releases?per_page=20") }))
        .route(&format!("/repos/o/vecchio/releases/tags/v{next}"), get(move || async move { moved(&format!("/repositories/7/releases/tags/v{next}")) }))
        .route("/repositories/7/releases", get(move || async move { releases2 }))
        .route(&format!("/repositories/7/releases/tags/v{next}"), get(move || async move { tag2 }))
        .route("/repos/o/r/releases", get(move || async move { releases }))
        .route(&format!("/repos/o/r/releases/tags/v{next}"), get(move || async move { tag }))
        .route("/a/1", get(move || async move { win }))
        .route("/a/2", get(move || async move { deb }))
        .route("/a/3", get(move || async move { sums }));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

#[tokio::test]
async fn server_downloads_and_verifies_new_version() {
    let dir = tempfile::tempdir().unwrap();
    let base = fake_github(b"setup windows".to_vec(), b"pacchetto debian".to_vec(), false).await;
    let up = Updater::new(dir.path(), Some(base)).unwrap();
    up.set_settings(UpdateSettings { repo: "o/r".into(), token: Some("github_pat_prova".into()), ..Default::default() }).unwrap();
    let d = up.check().await.unwrap();
    let ServerDecision::Download(rel) = d else { panic!("{d:?}") };
    assert!(rel.version > Version::current());
    let st = up.status();
    assert_eq!(st.latest, Some(rel.version));
    assert!(st.token_set);
    assert!(st.settings.unwrap().token.is_none(), "il token non esce dalle API");
    let file = dir.path().join("updates").join(rel.version.to_string()).join(PackageTarget::DebianAmd64.asset_name(rel.version));
    assert_eq!(std::fs::read(file).unwrap(), b"pacchetto debian");
    // Il token è salvato in un file riservato.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.path().join("update.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

/// Che cosa c'è di nuovo si sa subito, anche se lo scaricamento è lungo.
#[tokio::test]
async fn the_new_version_shows_before_the_download_ends() {
    let next = Version(Version::current().0, Version::current().1 + 1, 0);
    let Some(own) = PackageTarget::current() else { return };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let name = own.asset_name(next);
    let releases = serde_json::json!([{ "tag_name": format!("v{next}"), "draft": false, "prerelease": false, "body": "", "assets": [
        {"name": name, "url": format!("{base}/slow"), "size": 5}, {"name": "SHA256SUMS.txt", "url": format!("{base}/sums"), "size": 1}] }]).to_string();
    let sums = format!("{}  {name}\n", sha256_hex(b"setup"));
    let gate = std::sync::Arc::new(tokio::sync::Notify::new());
    let g = gate.clone();
    let app = Router::new()
        .route("/repos/o/r/releases", get(move || async move { releases }))
        .route("/sums", get(move || async move { sums }))
        .route("/slow", get(move || async move { g.notified().await; "setup" }));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    let up = Updater::new(dir.path(), Some(base)).unwrap();
    up.set_settings(UpdateSettings { repo: "o/r".into(), ..Default::default() }).unwrap();
    assert!(up.status().last_check.is_none());
    let u = up.clone();
    let work = tokio::spawn(async move { u.check().await.map(|_| ()) });
    for _ in 0..200 {
        if up.status().downloading { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let st = up.status();
    assert!(st.downloading && !st.checking && st.last_check.is_some());
    assert_eq!(st.latest, Some(next));
    assert!(up.install_now().is_err(), "non ancora scaricato");
    gate.notify_one();
    work.await.unwrap().unwrap();
    assert!(!up.status().downloading);
    // Dopo un riavvio l'ultimo controllo si ricorda.
    assert_eq!(Updater::new(dir.path(), None).unwrap().status().last_check, st.last_check);
}

#[tokio::test]
async fn tampered_package_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let base = fake_github(b"setup".to_vec(), b"deb".to_vec(), true).await;
    let up = Updater::new(dir.path(), Some(base)).unwrap();
    up.set_settings(UpdateSettings { repo: "o/r".into(), ..Default::default() }).unwrap();
    let e = up.check().await.unwrap_err().to_string();
    assert!(e.contains("impronta diversa"), "{e}");
}

/// Postazione: se il server non dà il pacchetto, la stessa versione da GitHub.
#[tokio::test]
async fn workstation_falls_back_to_github_for_the_server_version() {
    let base = fake_github(b"setup windows".to_vec(), b"pacchetto debian".to_vec(), false).await;
    let next = Version(Version::current().0, Version::current().1 + 1, 0);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.deb");
    lanusb::updater::package_from_github_at(&base, "o/r", next, PackageTarget::DebianAmd64, &file).await.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"pacchetto debian");
    // Impronta che non torna: rifiutato.
    let bad = fake_github(b"setup".to_vec(), b"deb".to_vec(), true).await;
    let e = lanusb::updater::package_from_github_at(&bad, "o/r", next, PackageTarget::DebianAmd64, &dir.path().join("q.deb")).await.unwrap_err().to_string();
    assert!(e.contains("impronta diversa"), "{e}");
    // Versione che non esiste su GitHub.
    assert!(lanusb::updater::package_from_github_at(&base, "o/r", Version(9, 9, 9), PackageTarget::DebianAmd64, &file).await.is_err());
}

#[tokio::test]
async fn a_test_version_can_go_back_to_the_official_one() {
    let old = Version(0, 1, 0);
    let dir = tempfile::tempdir().unwrap();
    let base = fake_github_at(old, b"setup".to_vec(), b"deb".to_vec(), false).await;
    let up = Updater::new(dir.path(), Some(base)).unwrap();
    up.set_settings(UpdateSettings { repo: "o/r".into(), ..Default::default() }).unwrap();
    assert!(up.go_back().is_err(), "senza controllo non si sa a cosa tornare");
    assert_eq!(up.check().await.unwrap(), ServerDecision::UpToDate, "da sola non torna mai indietro");
    let st = up.status();
    assert_eq!((st.official, st.latest, st.installing), (Some(old), None, false));
    // Solo il pacchetto di questo sistema, verificato.
    if PackageTarget::current() == Some(PackageTarget::DebianAmd64) {
        up.fetch_version(old).await.unwrap();
        let d = dir.path().join("updates").join("0.1.0");
        assert_eq!(std::fs::read(d.join(PackageTarget::DebianAmd64.asset_name(old))).unwrap(), b"deb");
        assert_eq!(std::fs::read_dir(d).unwrap().count(), 1);
    }
}

/// Un server che alla prima richiesta manda solo metà file e poi cade.
async fn shaky(body: Vec<u8>, resumes: bool) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use axum::body::Body;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let a = asked.clone();
    let app = Router::new().route(
        "/f",
        get(move |h: HeaderMap| async move {
            let range = h.get(header::RANGE).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
            let first = { let mut a = a.lock().unwrap(); a.push(range.clone()); a.len() == 1 };
            let from: usize = range.strip_prefix("bytes=").and_then(|r| r.strip_suffix('-')).and_then(|n| n.parse().ok()).filter(|_| resumes).unwrap_or(0);
            let rest = body[from..].to_vec();
            let n = rest.len();
            let code = if from > 0 { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK };
            if first {
                let half: Vec<std::io::Result<Vec<u8>>> = vec![Ok(rest[..n / 2].to_vec()), Err(std::io::Error::other("cade"))];
                // Il primo pezzo deve arrivare prima della caduta.
                let s = futures_util::stream::unfold(half.into_iter(), |mut i| async move { let x = i.next()?; if x.is_err() { tokio::time::sleep(std::time::Duration::from_millis(200)).await; } Some((x, i)) });
                return (code, [(header::CONTENT_LENGTH, n.to_string())], Body::from_stream(s)).into_response();
            }
            (code, [(header::CONTENT_LENGTH, n.to_string())], rest).into_response()
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let u = format!("http://{}/f", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (u, asked)
}

async fn fetch(u: &str, path: &std::path::Path, want: &str) -> anyhow::Result<()> {
    let http = reqwest::Client::builder().no_proxy().build()?;
    lanusb::download::save(path, want, 0, |from| {
        let r = http.get(u);
        let r = if from > 0 { r.header("Range", format!("bytes={from}-")) } else { r };
        async move { Ok(r.send().await?) }
    }, |_| {}).await
}

#[tokio::test]
async fn a_download_cut_in_half_goes_on_from_there() {
    let body: Vec<u8> = (0..600_000u32).flat_map(|n| n.to_le_bytes()).collect();
    let want = sha256_hex(&body);
    for resumes in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.deb");
        let (u, asked) = shaky(body.clone(), resumes).await;
        fetch(&u, &path, &want).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), body);
        let a = asked.lock().unwrap().clone();
        assert!(a.len() == 2 && a[0].is_empty() && a[1].starts_with("bytes="), "{a:?}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "niente .part rimasti");
        // Già scaricato: non si richiede.
        fetch(&u, &path, &want).await.unwrap();
        assert_eq!(asked.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn a_leftover_of_another_file_is_thrown_away() {
    let body = vec![7u8; 50_000];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.deb");
    let (u, asked) = shaky(body.clone(), true).await;
    asked.lock().unwrap().push("non più la prima".into());
    std::fs::write(dir.path().join("p.deb.part"), vec![1u8; 1000]).unwrap();
    fetch(&u, &path, &sha256_hex(&body)).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), body);
    // File di là sbagliato davvero: si dice, e non resta niente.
    let bad = dir.path().join("q.deb");
    let e = fetch(&u, &bad, &sha256_hex(b"altro")).await.unwrap_err().to_string();
    assert!(e.contains("impronta diversa"), "{e}");
    assert!(!bad.exists() && !dir.path().join("q.deb.part").exists());
}

#[test]
fn old_packages_do_not_pile_up() {
    let d = tempfile::tempdir().unwrap();
    for n in ["LanUSB-Setup-0.4.9-x64.exe", "LanUSB-Setup-0.5.0-x64.exe", "LanUSB-Setup-0.4.9-x64.exe.part", "fidati.json", "altro.exe"] {
        std::fs::write(d.path().join(n), b"x").unwrap();
    }
    std::fs::create_dir(d.path().join("0.5.0")).unwrap();
    lanusb::download::tidy(d.path(), &[Version(0, 5, 0)]);
    let mut left: Vec<String> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["0.5.0", "LanUSB-Setup-0.5.0-x64.exe", "altro.exe", "fidati.json"]);
}

/// Repository rinominato su GitHub: i PC già installati chiedono ancora il
/// nome di prima e devono continuare ad aggiornarsi.
#[tokio::test]
async fn updates_keep_working_after_the_repository_is_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let base = fake_github(b"setup windows".to_vec(), b"pacchetto debian".to_vec(), false).await;
    let up = Updater::new(dir.path(), Some(base.clone())).unwrap();
    up.set_settings(UpdateSettings { repo: "o/vecchio".into(), ..Default::default() }).unwrap();
    let ServerDecision::Download(rel) = up.check().await.unwrap() else { panic!("nessun aggiornamento") };
    let file = dir.path().join("updates").join(rel.version.to_string()).join(PackageTarget::DebianAmd64.asset_name(rel.version));
    assert_eq!(std::fs::read(file).unwrap(), b"pacchetto debian");
    let p = dir.path().join("p.deb");
    lanusb::updater::package_from_github_at(&base, "o/vecchio", rel.version, PackageTarget::DebianAmd64, &p).await.unwrap();
    assert_eq!(std::fs::read(p).unwrap(), b"pacchetto debian");
}

/// Impostazioni salvate prima della rinomina: passano al nome nuovo.
#[test]
fn saved_old_repository_name_becomes_the_new_one() {
    use lanusb_core::update::{DEFAULT_REPO, OLD_REPO};
    let dir = tempfile::tempdir().unwrap();
    for (saved, want) in [(OLD_REPO, DEFAULT_REPO), ("altri/fork", "altri/fork")] {
        std::fs::write(dir.path().join("update.json"), serde_json::json!({ "repo": saved }).to_string()).unwrap();
        assert_eq!(Updater::new(dir.path(), None).unwrap().status().settings.unwrap().repo, want);
    }
}
