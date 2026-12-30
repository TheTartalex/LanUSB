//! Smistamento della coda: due stampanti uguali lavorano come una sola.

use lanusb::client::ApiClient;
use lanusb::server::{self, Server, ServerConfig};
use lanusb_core::autoshare::jobs::JobState;
use lanusb_core::autoshare::print::{PrintSettings, PrintSink};
use lanusb_core::autoshare::scan::MockScanner;
use lanusb_core::backend::mock::MockBackend;
use lanusb_core::backend::Result;
use lanusb_core::model::{Mode, UsbDeviceInfo};
use lanusb_core::spooler::PrintSpooler;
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

/// Le code in `busy` non finiscono finché non le si libera.
#[derive(Default)]
struct Sink {
    busy: Mutex<Vec<String>>,
    got: Mutex<Vec<(String, String, u32)>>,
}
impl PrintSink for Sink {
    fn name(&self) -> &'static str {
        "prova"
    }
    fn submit(&self, queue: &str, _: &std::path::Path, title: &str, s: &PrintSettings) -> Result<String> {
        // «LanUSB 1a2b3c4d nome.jpg» → «nome.jpg».
        self.got.lock().unwrap().push((queue.into(), title.splitn(3, ' ').last().unwrap_or_default().into(), s.copies));
        Ok(title.into())
    }
    fn is_done(&self, queue: &str, _: &str) -> Result<bool> {
        Ok(!self.busy.lock().unwrap().iter().any(|q| q == queue))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_equal_printers_work_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(Sink::default());
    let usb = |busid: &str, pid: u16, serial: &str| UsbDeviceInfo { busid: busid.into(), vid: Some(0x04b8), pid: Some(pid), serial: Some(serial.into()), description: "EPSON SureLab SL-D800".into(), interface_classes: vec![7], ..Default::default() };
    let srv = Server::new(ServerConfig {
        name: "PC-SERVER".into(),
        data_dir: dir.path().to_path_buf(),
        backend: Arc::new(MockBackend::new(vec![usb("1-1", 1, "A"), usb("1-2", 1, "B"), usb("1-3", 2, "C")])),
        spooler: Arc::new(NoSpooler),
        share_keeps_local_access: true,
        tick: Duration::from_millis(50),
        refresh: Duration::from_millis(100),
        gather_facts: false,
        updates: false,
        launch_via_agent: false,
        trust_loopback: true,
        discovery_port: None,
        scanner: Arc::new(MockScanner { delay: Duration::from_millis(50) }),
        print_sink: sink.clone(),
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (_tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(server::serve(srv, listener, async move {
        let _ = rx.await;
    }));
    let api = ApiClient::new(&addr.to_string()).unwrap();
    let mut devs = vec![];
    for _ in 0..50 {
        devs = api.devices().await.unwrap_or_default();
        if devs.len() == 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let key = |s: &str| devs.iter().find(|d| d.serial.as_deref() == Some(s)).unwrap().key.0.clone();
    let (a, b, c) = (key("A"), key("B"), key("C"));
    let set = |k: String, queue: &'static str, roll: u32, pool: bool| {
        let api = &api;
        async move {
            let mut p = api.settings(&k).await.unwrap();
            (p.mode, p.printer_queue, p.pool, p.pool_roll) = (Mode::AutoShare, Some(queue.into()), pool, Some(roll));
            api.put_settings(&k, &p).await.unwrap();
        }
    };
    set(a.clone(), "A", 102, false).await;
    set(b.clone(), "B", 152, true).await;
    set(c.clone(), "C", 152, true).await;
    let print = |k: &str, name: &str, media: &str, copies: u32| {
        let (api, k, name, st) = (&api, k.to_string(), name.to_string(), PrintSettings { copies, media: Some(media.into()), ..Default::default() });
        async move { api.print(&k, "BANCO-1", &name, &st, vec![1, 2, 3]).await.unwrap() }
    };
    let done = |id| {
        let api = &api;
        async move {
            for _ in 0..100 {
                let j = api.job(id).await.unwrap();
                if j.state == JobState::Done {
                    return j;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("la stampa non finisce: {:?}", api.job(id).await.unwrap());
        }
    };
    let names = |q: &str| sink.got.lock().unwrap().iter().filter(|g| g.0 == q).map(|g| g.1.clone()).collect::<Vec<_>>();

    // Spento su una delle due: ognuna fa le sue, anche col formato sbagliato.
    assert_eq!(print(&a, "spento.jpg", "mm:152x203", 1).await.device, a);
    set(a.clone(), "A", 102, true).await;
    assert!(api.devices().await.unwrap().iter().all(|d| d.pool));

    // Un ordine con due formati, mandato tutto alla stessa: va a chi ha la carta.
    assert_eq!(print(&a, "10x15.jpg", "mm:102x152", 2).await.device, a);
    let j = print(&a, "15x20.jpg", "mm:152x203", 2).await;
    assert_eq!(j.device, b);
    done(j.id).await;
    assert_eq!(names("B"), ["15x20.jpg"]);
    // Un modello diverso non entra nel gruppo, neanche se ha la stessa carta.
    assert!(names("C").is_empty());

    // Stessa carta: tante copie si dividono, e una risposta sola lo dice.
    set(a.clone(), "A", 152, true).await;
    let j = print(&a, "tante.jpg", "mm:152x203", 20).await;
    assert_eq!(j.parts.iter().map(|p| p.1).collect::<Vec<_>>(), [10, 10]);
    done(j.id).await;

    // A è occupata: quello che aspetta lo prende B, appena è libera.
    tokio::time::sleep(Duration::from_millis(500)).await;
    sink.busy.lock().unwrap().extend(["A".to_string(), "B".to_string()]);
    let mut all = vec![];
    for i in 0..6 {
        all.push(print(&a, &format!("serie{i}.jpg"), "mm:152x102", 1).await);
    }
    assert_eq!(all.iter().filter(|j| j.device == a).count(), 3, "una per una");
    sink.busy.lock().unwrap().retain(|q| q != "B");
    for (i, j) in all.iter().enumerate().skip(1) {
        assert_eq!(done(j.id).await.device, b, "serie{i}: finita da B");
    }
    assert_eq!(names("A").iter().filter(|n| n.starts_with("serie")).count(), 1);
    sink.busy.lock().unwrap().clear();
    done(all[0].id).await;
}
