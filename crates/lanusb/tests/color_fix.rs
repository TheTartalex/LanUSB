//! La correzione dei colori la applica il server, a ogni stampa di LanUSB,
//! solo se è accesa e solo se la ricerca è finita.

use base64::Engine as _;
use lanusb::client::{self, ApiClient};
use lanusb::server::{self, Server, ServerConfig};
use lanusb_core::autoshare::print::{PrintSettings, PrintSink};
use lanusb_core::autoshare::scan::MockScanner;
use lanusb_core::backend::mock::MockBackend;
use lanusb_core::model::Mode;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Una stampante che tiene quello che riceve.
#[derive(Default)]
struct Paper(Mutex<Vec<Vec<u8>>>);
impl PrintSink for Paper {
    fn name(&self) -> &'static str {
        "carta"
    }
    fn submit(&self, _: &str, file: &Path, _: &str, _: &PrintSettings) -> lanusb_core::backend::Result<String> {
        let mut g = self.0.lock().unwrap();
        g.push(std::fs::read(file)?);
        Ok(g.len().to_string())
    }
    fn is_done(&self, _: &str, _: &str) -> lanusb_core::backend::Result<bool> {
        Ok(true)
    }
}

fn png_of(p: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 4, 4);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&p.repeat(16)).unwrap();
    out
}

fn first(b: &[u8]) -> [u8; 3] {
    let mut r = png::Decoder::new(std::io::Cursor::new(b)).read_info().unwrap();
    let mut px = vec![0; r.output_buffer_size().unwrap()];
    r.next_frame(&mut px).unwrap();
    [px[0], px[1], px[2]]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_print_is_corrected_when_it_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let paper = Arc::new(Paper::default());
    let srv = Server::new(ServerConfig {
        name: "PC-SERVER".into(),
        data_dir: dir.path().to_path_buf(),
        backend: Arc::new(MockBackend::sample_lab()),
        spooler: lanusb_core::spooler::system_spooler().into(),
        share_keeps_local_access: true,
        tick: Duration::from_millis(50),
        refresh: Duration::from_millis(100),
        gather_facts: false,
        updates: false,
        launch_via_agent: false,
        trust_loopback: true,
        discovery_port: None,
        scanner: Arc::new(MockScanner { delay: Duration::from_millis(10) }),
        print_sink: paper.clone(),
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(server::serve(srv, listener, std::future::pending()));
    let api = ApiClient::new(&addr.to_string()).unwrap();
    let mut devs = vec![];
    for _ in 0..100 {
        devs = api.devices().await.unwrap_or_default();
        if !devs.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let dnp = client::find_device(&devs, "DS620").unwrap().key.0.clone();
    let mut s = api.settings(&dnp).await.unwrap();
    s.mode = Mode::AutoShare;
    s.printer_queue = Some("Prova".into());
    api.put_settings(&dnp, &s).await.unwrap();

    // Una correzione che dimezza tutto.
    let half: Vec<u8> = (0..17 * 17 * 17).flat_map(|i: usize| [i / 289, i / 17 % 17, i % 17].map(|v| (v * 255 / 32) as u8)).collect();
    let lut = base64::engine::general_purpose::STANDARD.encode(half);
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{addr}/api/v1/devices/{dnp}/colors?paper=any");
    let put = |v: serde_json::Value| http.put(&url).json(&v).send();
    assert_eq!(put(serde_json::json!({ "lut": "AAAA" })).await.unwrap().status(), 400);
    assert_eq!(put(serde_json::json!({ "trial": { "n": 1, "lut": 5 } })).await.unwrap().status(), 400);

    let n = Mutex::new(0);
    let print = async |fix: Option<bool>| {
        let want = {
            let mut n = n.lock().unwrap();
            *n += 1;
            *n
        };
        api.print(&dnp, "BANCO-1", "a.png", &PrintSettings { color_fix: fix, ..Default::default() }, png_of([200, 100, 50])).await.unwrap();
        for _ in 0..200 {
            if paper.0.lock().unwrap().len() == want {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        first(&paper.0.lock().unwrap()[want - 1])
    };
    let plain = [200, 100, 50];
    let is_half = |c: [u8; 3]| c.iter().zip([100u8, 50, 25]).all(|(a, b)| a.abs_diff(b) <= 1);
    // Ricerca non finita: anche se è chiesta non si applica.
    assert!(put(serde_json::json!({ "lut": lut, "done": false })).await.unwrap().status().is_success());
    assert_eq!(print(Some(true)).await, plain);
    assert!(put(serde_json::json!({ "lut": lut, "done": true })).await.unwrap().status().is_success());
    // Spenta nelle impostazioni: solo per chi la chiede.
    assert_eq!(print(None).await, plain);
    assert!(is_half(print(Some(true)).await));
    // Accesa: tutte le stampe, tranne chi la toglie.
    s = api.settings(&dnp).await.unwrap();
    s.color_fix = true;
    api.put_settings(&dnp, &s).await.unwrap();
    assert!(is_half(print(None).await));
    assert_eq!(print(Some(false)).await, plain);
    let left = std::fs::read_dir(dir.path().join("jobs")).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains("colori")).count();
    assert_eq!(left, 0, "le copie corrette si cancellano");
}
