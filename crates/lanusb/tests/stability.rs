//! Che cosa succede quando qualcosa va storto: client spariti, richieste
//! insieme, stampante staccata, server riavviato, disco pieno. Mai stampe
//! doppie, mai prestiti senza padrone.

use lanusb::client::{self, ApiClient, UseOptions};
use lanusb::server::{self, PrintQuery, Server, ServerConfig};
use lanusb_core::autoshare::jobs::JobState;
use lanusb_core::autoshare::print::{PrintCaps, PrintSettings, PrintSink};
use lanusb_core::autoshare::scan::MockScanner;
use lanusb_core::backend::client::ClientBackend;
use lanusb_core::backend::mock::{MockBackend, MockClient};
use lanusb_core::backend::Result;
use lanusb_core::model::Mode;
use lanusb_core::spooler::PrintSpooler;
use lanusb_core::time::Dur;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct NoSpooler;
impl PrintSpooler for NoSpooler {
    fn job_count(&self, _: &str) -> Result<usize> {
        Ok(0)
    }
    fn pause(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn resume(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn queues(&self) -> Result<Vec<String>> {
        Ok(vec![])
    }
}

/// Stampante finta: ricorda che cosa è uscito, e con `held` non finisce mai.
#[derive(Default)]
struct Sink {
    held: AtomicBool,
    got: Mutex<Vec<String>>,
}
impl Sink {
    fn count(&self, name: &str) -> usize {
        self.got.lock().unwrap().iter().filter(|n| n.ends_with(name)).count()
    }
}
impl PrintSink for Sink {
    fn name(&self) -> &'static str {
        "prova"
    }
    fn capabilities(&self, _: &str) -> Result<PrintCaps> {
        Ok(PrintCaps::default())
    }
    fn submit(&self, _: &str, _: &Path, title: &str, _: &PrintSettings) -> Result<String> {
        self.got.lock().unwrap().push(title.into());
        Ok(title.into())
    }
    fn is_done(&self, _: &str, _: &str) -> Result<bool> {
        Ok(!self.held.load(SeqCst))
    }
}
/// Se la prova fallisce la stampante finta finisce lo stesso.
struct Free(Arc<Sink>);
impl Drop for Free {
    fn drop(&mut self) {
        self.0.held.store(false, SeqCst);
    }
}

struct Lab {
    api: ApiClient,
    addr: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

async fn start(dir: &Path, sink: Arc<Sink>, backend: Arc<MockBackend>) -> Lab {
    let srv = Server::new(ServerConfig {
        name: "PC-SERVER".into(),
        data_dir: dir.to_path_buf(),
        backend,
        spooler: Arc::new(NoSpooler),
        share_keeps_local_access: true,
        tick: Duration::from_millis(50),
        refresh: Duration::from_millis(100),
        gather_facts: false,
        updates: false,
        launch_via_agent: false,
        trust_loopback: true,
        discovery_port: None,
        scanner: Arc::new(MockScanner::default()),
        print_sink: sink,
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(server::serve(srv, listener, async move {
        let _ = rx.await;
    }));
    let api = ApiClient::new(&addr).unwrap();
    until("l'elenco dei dispositivi", || async { api.devices().await.is_ok_and(|d| !d.is_empty()) }).await;
    Lab { api, addr, stop: Some(tx) }
}

/// Aspetta (al massimo dieci secondi) che `ok` sia vero.
async fn until<F: std::future::Future<Output = bool>>(what: &str, ok: impl Fn() -> F) {
    for _ in 0..200 {
        if ok().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("mai successo: {what}");
}

/// La DNP condivisa, con la sua coda di stampa.
async fn printer(api: &ApiClient) -> String {
    let key = client::find_device(&api.devices().await.unwrap(), "DS620").unwrap().key.0.clone();
    let mut s = api.settings(&key).await.unwrap();
    s.mode = Mode::AutoShare;
    s.printer_queue = Some("DNP".into());
    api.put_settings(&key, &s).await.unwrap();
    key
}

async fn send(api: &ApiClient, key: &str, name: &str) {
    api.print(key, "BANCO-1", name, &PrintSettings::default(), photo(100)).await.unwrap();
}

fn fast(name: &str) -> UseOptions {
    UseOptions { client_name: name.into(), urgent: false, poll_every: Duration::from_millis(50), heartbeat_every: Duration::from_millis(100), attach_attempts: 3, give_up: Duration::from_millis(500) }
}

/// Una «foto» di `n` byte: il server guarda solo che cominci come una foto.
fn photo(n: usize) -> Vec<u8> {
    let mut v = vec![7; n];
    v[..2].copy_from_slice(&[0xFF, 0xD8]);
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn prints_survive_a_server_restart_and_none_comes_out_twice() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(Sink::default());
    let _free = Free(sink.clone());
    let backend = Arc::new(MockBackend::sample_lab());
    let mut lab = start(dir.path(), sink.clone(), backend.clone()).await;
    let key = printer(&lab.api).await;
    sink.held.store(true, SeqCst);
    for n in ["prima.jpg", "seconda.jpg", "terza.jpg"] {
        send(&lab.api, &key, n).await;
    }
    until("la prima alla stampante", || async { sink.count("prima.jpg") == 1 }).await;

    // Il server cade: una copia dei dati com'erano in quel momento.
    let copy = tempfile::tempdir().unwrap();
    copy_dir(dir.path(), copy.path());
    drop(lab.stop.take());
    sink.held.store(false, SeqCst);
    until("fine della prima", || async { sink.count(".jpg") >= 1 && ApiClient::new(&lab.addr).unwrap().info().await.is_err() }).await;
    sink.got.lock().unwrap().clear();

    let lab = start(copy.path(), sink.clone(), backend).await;
    until("le due in attesa", || async { sink.count("seconda.jpg") == 1 && sink.count("terza.jpg") == 1 }).await;
    let jobs = lab.api.jobs(&key).await.unwrap();
    let first = jobs.iter().find(|j| j.title.starts_with("prima.jpg")).unwrap();
    assert!(matches!(&first.state, JobState::Failed { .. }), "{first:?}");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!((sink.count("prima.jpg"), sink.count("seconda.jpg"), sink.count("terza.jpg")), (0, 1, 1), "una volta sola, e quella in corso non si ripete");
    until("coda vuota anche su disco", || async { std::fs::read_to_string(copy.path().join("jobs/queue.json")).unwrap() == "[]" }).await;
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &p);
        } else {
            let _ = std::fs::copy(e.path(), p);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_request_twice_prints_once() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(Sink::default());
    let lab = start(dir.path(), sink.clone(), Arc::new(MockBackend::sample_lab())).await;
    let key = printer(&lab.api).await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("http://{}/api/v1/devices/{key}/print", lab.addr);
    let post = |once: Option<&str>| http.post(&url).query(&PrintQuery { client: "BANCO-1".into(), name: "foto.jpg".into(), settings: None, stay: None, once: once.map(String::from) }).body(photo(100)).send();
    // Otto insieme con lo stesso numero, e una più tardi: una stampa sola.
    let same = "0123456789abcdef";
    let all = futures_util::future::join_all((0..8).map(|_| post(Some(same)))).await;
    let mut ids = std::collections::HashSet::new();
    for r in all.into_iter().chain([post(Some(same)).await]) {
        let r = r.unwrap();
        assert!(r.status().is_success(), "{}", r.status());
        ids.insert(r.json::<serde_json::Value>().await.unwrap()["id"].to_string());
    }
    assert_eq!(ids.len(), 1, "{ids:?}");
    until("la stampa", || async { sink.count("foto.jpg") == 1 }).await;
    // Un altro numero, o nessuno: sono stampe nuove.
    post(Some("fedcba9876543210")).await.unwrap();
    post(None).await.unwrap();
    until("le altre due", || async { sink.count("foto.jpg") == 3 }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sink.count("foto.jpg"), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unplugged_printer_waits_and_then_prints_once() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(Sink::default());
    let backend = Arc::new(MockBackend::sample_lab());
    let lab = start(dir.path(), sink.clone(), backend.clone()).await;
    let key = printer(&lab.api).await;
    let info = lanusb_core::backend::HostBackend::list(&*backend).unwrap().into_iter().find(|d| d.description.contains("DS620")).unwrap();
    sink.held.store(true, SeqCst);
    let _free = Free(sink.clone());
    send(&lab.api, &key, "uno.jpg").await;
    send(&lab.api, &key, "due.jpg").await;
    until("la prima in corso", || async { sink.count("uno.jpg") == 1 }).await;
    backend.unplug(&info.busid);
    until("staccata", || async { lab.api.devices().await.unwrap().iter().find(|d| d.key.0 == key).is_none_or(|d| !d.online) }).await;
    sink.held.store(false, SeqCst);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(sink.count("due.jpg"), 0, "staccata: la seconda aspetta");
    backend.plug(info);
    until("riattaccata: esce", || async { sink.count("due.jpg") == 1 }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!((sink.count("uno.jpg"), sink.count("due.jpg")), (1, 1));
}

/// Client USB finto che conta quanti tengono il dispositivo insieme.
struct Counting {
    mine: MockClient,
    held: Arc<(AtomicUsize, AtomicUsize)>,
}
impl ClientBackend for Counting {
    fn attach(&self, host: &str, port: u16, busid: &str) -> Result<lanusb_core::backend::client::ImportedPort> {
        let n = self.held.0.fetch_add(1, SeqCst) + 1;
        self.held.1.fetch_max(n, SeqCst);
        self.mine.attach(host, port, busid)
    }
    fn detach(&self, port: u32) -> Result<()> {
        self.held.0.fetch_sub(1, SeqCst);
        self.mine.detach(port)
    }
    fn ports(&self) -> Result<Vec<lanusb_core::backend::client::ImportedPort>> {
        self.mine.ports()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn six_at_once_take_turns_and_leave_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let lab = start(dir.path(), Arc::new(Sink::default()), Arc::new(MockBackend::sample_lab())).await;
    let dev = client::find_device(&lab.api.devices().await.unwrap(), "V700").unwrap().clone();
    let held = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
    let served = Arc::new(AtomicUsize::new(0));
    let all = (0..6).map(|i| {
        let (api, dev, held, served) = (lab.api.clone(), dev.clone(), held.clone(), served.clone());
        tokio::spawn(async move {
            // Ognuno lo tiene un attimo appena collegato, poi lo lascia.
            let got = Arc::new(tokio::sync::Notify::new());
            let g2 = got.clone();
            let leave = async move {
                got.notified().await;
                tokio::time::sleep(Duration::from_millis(80)).await;
            };
            let on = move |e| {
                if matches!(e, client::UseEvent::Attached { .. }) {
                    served.fetch_add(1, SeqCst);
                    g2.notify_one();
                }
            };
            client::run_use(&api, &dev, &fast(&format!("PC-{i}")), Arc::new(Counting { mine: MockClient::default(), held }), Default::default(), on, leave).await
        })
    });
    for r in tokio::time::timeout(Duration::from_secs(60), futures_util::future::join_all(all)).await.expect("nessuno resta ad aspettare per sempre") {
        r.unwrap().unwrap();
    }
    assert_eq!(served.load(SeqCst), 6, "tutti serviti");
    assert_eq!(held.1.load(SeqCst), 1, "mai due insieme");
    assert_eq!(held.0.load(SeqCst), 0, "nessuno lo tiene ancora");
    until("di nuovo libero", || async { free(&lab.api, &dev.key.0).await }).await;
}

async fn free(api: &ApiClient, key: &str) -> bool {
    let d = api.devices().await.unwrap().into_iter().find(|d| d.key.0 == key).unwrap();
    d.state.holder.is_none() && d.state.queue.is_empty()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_vanishes_does_not_keep_the_device() {
    let dir = tempfile::tempdir().unwrap();
    let lab = start(dir.path(), Arc::new(Sink::default()), Arc::new(MockBackend::sample_lab())).await;
    let dev = client::find_device(&lab.api.devices().await.unwrap(), "V700").unwrap().clone();
    let mut s = lab.api.settings(&dev.key.0).await.unwrap();
    s.policy.heartbeat_timeout = Dur::secs(1);
    lab.api.put_settings(&dev.key.0, &s).await.unwrap();
    let using = |name: &'static str| {
        let (api, dev) = (lab.api.clone(), dev.clone());
        tokio::spawn(async move { client::run_use(&api, &dev, &fast(name), Arc::new(MockClient::default()), Default::default(), |_| {}, std::future::pending::<()>()).await })
    };
    let holds = |who: &'static str| {
        let (api, key) = (lab.api.clone(), dev.key.0.clone());
        async move { api.devices().await.unwrap().into_iter().find(|d| d.key.0 == key).unwrap().state.holder.is_some_and(|h| h.client == who) }
    };
    let a = using("PC-A");
    until("preso da A", || holds("PC-A")).await;
    let b = using("PC-B");
    // La spina di A: nessun rilascio, nessun saluto.
    a.abort();
    until("passa a B da solo", || holds("PC-B")).await;
    // Anche B sparisce, e nessuno aspetta: torna libero.
    b.abort();
    until("libero", || async { free(&lab.api, &dev.key.0).await }).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_vanishes_does_not_leave_the_client_in_use() {
    // Spento, o tornato con un altro indirizzo.
    let dir = tempfile::tempdir().unwrap();
    let mut lab = start(dir.path(), Arc::new(Sink::default()), Arc::new(MockBackend::sample_lab())).await;
    let dev = client::find_device(&lab.api.devices().await.unwrap(), "V700").unwrap().clone();
    let (api, d) = (lab.api.clone(), dev.clone());
    let mine = Arc::new(MockClient::default());
    let port = mine.clone();
    let using = tokio::spawn(async move { client::run_use(&api, &d, &fast("PC-A"), mine, Default::default(), |_| {}, std::future::pending::<()>()).await });
    until("preso", || async { !free(&lab.api, &dev.key.0).await }).await;
    until("collegato qui", || async { !port.ports().unwrap().is_empty() }).await;
    lab.stop.take().unwrap().send(()).unwrap();
    let end = tokio::time::timeout(Duration::from_secs(20), using).await.expect("non resta in uso").unwrap().unwrap();
    assert_eq!(end, client::UseEnd::Lost);
    assert!(port.ports().unwrap().is_empty(), "scollegato anche da questo PC");
    // Il server torna (altrove): il dispositivo è libero.
    let lab = start(dir.path(), Arc::new(Sink::default()), Arc::new(MockBackend::sample_lab())).await;
    assert!(free(&lab.api, &dev.key.0).await);
}

/// Disco del server davvero pieno (un disco da due mega; serve root, altrove
/// la prova si salta): lo dice, non rovina niente, e poi riprende.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_the_disk_really_full_nothing_is_lost() {
    struct Mounted(std::path::PathBuf);
    impl Drop for Mounted {
        fn drop(&mut self) {
            let _ = std::process::Command::new("umount").arg("-l").arg(&self.0).status();
        }
    }
    let t = tempfile::tempdir().unwrap();
    let ok = std::process::Command::new("mount").args(["-t", "tmpfs", "-o", "size=2m", "tmpfs"]).arg(t.path()).output().is_ok_and(|o| o.status.success());
    if !ok {
        return;
    }
    let _disk = Mounted(t.path().into());
    let sink = Arc::new(Sink::default());
    let mut lab = start(t.path(), sink.clone(), Arc::new(MockBackend::sample_lab())).await;
    let key = printer(&lab.api).await;
    send(&lab.api, &key, "prima.jpg").await;
    until("esce la prima", || async { sink.count("prima.jpg") == 1 }).await;
    // Una foto più grande del disco.
    let e = lab.api.print(&key, "BANCO-1", "enorme.jpg", &PrintSettings::default(), photo(3 << 20)).await.unwrap_err();
    let e = format!("{e:#}");
    assert!(!e.contains("os error") && !e.contains("No space") && (e.contains("pieno") || e.contains("spazio")), "{e}");
    // Pieno fino all'ultimo byte: le impostazioni restano quelle.
    let before = std::fs::read(t.path().join("clients.json")).ok();
    let ballast = t.path().join("zavorra");
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&ballast).unwrap();
        while f.write_all(&[1; 4096]).is_ok() {}
    }
    assert!(lab.api.print(&key, "BANCO-1", "piccola.jpg", &PrintSettings::default(), photo(9000)).await.is_err());
    let mut s = lab.api.settings(&key).await.unwrap();
    s.display_name = Some("Con il disco pieno".into());
    let _ = lab.api.put_settings(&key, &s).await;
    lab.stop.take().unwrap().send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Riavvio con il disco ancora pieno, poi si libera.
    let lab = start(t.path(), sink.clone(), Arc::new(MockBackend::sample_lab())).await;
    assert_eq!(lab.api.settings(&key).await.unwrap().printer_queue.as_deref(), Some("DNP"), "le impostazioni ci sono ancora");
    assert_eq!(std::fs::read(t.path().join("clients.json")).ok(), before);
    std::fs::remove_file(&ballast).unwrap();
    send(&lab.api, &key, "dopo.jpg").await;
    until("esce dopo", || async { sink.count("dopo.jpg") == 1 }).await;
    assert_eq!((sink.count("prima.jpg"), sink.count("piccola.jpg"), sink.count("enorme.jpg")), (1, 0, 0), "niente doppioni, niente mezze stampe");
}

/// Il disco pieno, dove Linux sa fingerlo.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_says_so() {
    use std::io::Write;
    let Ok(mut f) = std::fs::OpenOptions::new().write(true).open("/dev/full") else { return };
    let e = f.write_all(b"foto").unwrap_err();
    let api = serde_json::to_value(lanusb_core::api::ApiError { error: format!("file non salvato: {e}") }).unwrap();
    let t = api["error"].as_str().unwrap();
    assert!(t.starts_with("file non salvato: ") && !t.contains("os error") && !t.contains("No space"), "{t}");
}
