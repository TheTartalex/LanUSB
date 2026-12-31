//! Attacchi dalla rete, provati davvero: chi ascolta, chi si mette in mezzo,
//! chi prende il nome del server o di un client, chi rovina i file.

use lanusb::client::ApiClient;
use lanusb::net::Connector;
use lanusb::server::{self, Server, ServerConfig};
use lanusb_core::backend::mock::MockBackend;
use lanusb_core::backend::Result;
use lanusb_core::identity::KnownServers;
use lanusb_core::spooler::PrintSpooler;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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

struct Lab {
    srv: Arc<Server>,
    addr: String,
    _stop: tokio::sync::oneshot::Sender<()>,
    _dir: tempfile::TempDir,
}

async fn start(name: &str) -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let srv = Server::new(ServerConfig {
        name: name.into(),
        data_dir: dir.path().to_path_buf(),
        backend: Arc::new(MockBackend::sample_lab()),
        spooler: Arc::new(NoSpooler),
        share_keeps_local_access: true,
        tick: Duration::from_millis(50),
        refresh: Duration::from_millis(100),
        gather_facts: false,
        updates: false,
        launch_via_agent: false,
        trust_loopback: false,
        discovery_port: None,
        scanner: Arc::new(lanusb_core::autoshare::scan::MockScanner::default()),
        print_sink: Arc::new(lanusb_core::autoshare::print::MockSink::default()),
    })
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(server::serve(srv.clone(), listener, async move {
        let _ = rx.await;
    }));
    tokio::time::sleep(Duration::from_millis(200)).await;
    Lab { srv, addr, _stop: tx, _dir: dir }
}

struct Pc {
    c: Connector,
    dir: tempfile::TempDir,
}

fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let c = Connector { data_dir: dir.path().to_path_buf(), client_name: name.into(), discovery_port: 1, search_wait: Duration::from_millis(50), local_server: false, configured: vec![] };
    Pc { c, dir }
}

impl Pc {
    async fn pair(&self, l: &Lab) -> ApiClient {
        self.c.request_pairing(&l.addr).await.unwrap();
        let id = lanusb_core::identity::Identity::load(self.dir.path()).unwrap().id();
        l.srv.approve_client(&id).unwrap();
        self.c.request_pairing(&l.addr).await.unwrap();
        self.c.connect(None).await.unwrap()
    }

    fn known(&self) -> KnownServers {
        KnownServers::load(self.dir.path())
    }

    fn send_to(&self, addr: &str) {
        let mut k = self.known();
        k.servers[0].last_addr = addr.into();
        k.save().unwrap();
    }
}

/// Uno in mezzo: gira tutto al server e tiene copia. Con `plain` chiude in
/// faccia a chi prova a cifrare, sperando che si accontenti.
async fn middle(to: String, plain: bool) -> (String, Arc<Mutex<Vec<u8>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap().to_string();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut a, _)) = l.accept().await {
            let (to, log) = (to.clone(), log.clone());
            tokio::spawn(async move {
                let mut first = [0u8; 1];
                if plain && matches!(a.peek(&mut first).await, Ok(1)) && first[0] == 0x16 {
                    let _ = a.write_all(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\n\r\n").await;
                    return;
                }
                let Ok(mut b) = TcpStream::connect(&to).await else { return };
                let (mut x, mut y) = ([0u8; 4096], [0u8; 4096]);
                loop {
                    tokio::select! {
                        r = a.read(&mut x) => match r {
                            Ok(n) if n > 0 => { log.lock().unwrap().extend_from_slice(&x[..n]); if b.write_all(&x[..n]).await.is_err() { return; } }
                            _ => return,
                        },
                        r = b.read(&mut y) => match r {
                            Ok(n) if n > 0 => { log.lock().unwrap().extend_from_slice(&y[..n]); if a.write_all(&y[..n]).await.is_err() { return; } }
                            _ => return,
                        },
                    }
                }
            });
        }
    });
    (at, seen)
}

fn has(log: &Mutex<Vec<u8>>, what: &str) -> bool {
    log.lock().unwrap().windows(what.len()).any(|w| w == what.as_bytes())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_listens_on_the_network_reads_nothing() {
    let lab = start("PC-SERVER").await;
    let me = pc("BANCO-1");
    let api = me.pair(&lab).await;
    assert!(api.is_secure() && me.known().servers[0].secure);

    let (at, log) = middle(lab.addr.clone(), false).await;
    me.send_to(&at);
    let api = me.c.connect(None).await.unwrap();
    assert!(!api.devices().await.unwrap().is_empty(), "attraverso chi ascolta funziona");
    assert!(!log.lock().unwrap().is_empty());
    for secret in ["earer", "V700", "/api/v1", "BANCO-1"] {
        assert!(!has(&log, secret), "«{secret}» si legge in rete");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nobody_can_make_it_speak_in_clear_again() {
    let lab = start("PC-SERVER").await;
    let me = pc("BANCO-1");
    me.pair(&lab).await;
    let (at, log) = middle(lab.addr.clone(), true).await;
    me.send_to(&at);
    let e = format!("{:#}", me.c.connect(None).await.unwrap_err());
    assert!(!has(&log, "/auth"), "niente accesso in chiaro: {e}");

    // Nemmeno riabbinandolo, finché non lo si toglie dall'elenco.
    assert!(me.c.request_pairing(&at).await.is_err());

    // Se è lui, cifrato, a dire che torna a una versione vecchia, sì; e da
    // allora si ricorda che parla in chiaro.
    let mut k = me.known();
    let id = k.servers[0].id.clone();
    k.allow_plain(&id);
    k.save().unwrap();
    assert!(!me.c.connect(None).await.unwrap().is_secure());
    assert!(!me.known().servers[0].secure && me.known().servers[0].plain_until == 0);
    assert!(me.c.connect(None).await.is_ok());

    // Con un server prima della 0.5, mai sentito cifrato, si continua.
    let mut k = me.known();
    k.servers[0].secure = false;
    k.save().unwrap();
    let api = me.c.connect(None).await.unwrap();
    assert!(!api.is_secure() && !api.devices().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_with_the_same_name_and_address_is_not_the_server() {
    let (lab, fake) = (start("PC-SERVER").await, start("PC-SERVER").await);
    let me = pc("BANCO-1");
    me.pair(&lab).await;
    // Il falso ha preso il nome e l'indirizzo.
    me.send_to(&fake.addr);
    assert!(me.c.connect(None).await.is_err());
    assert!(fake.srv.clients().is_empty(), "al falso non si è detto chi siamo");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn both_screens_show_the_same_code_and_it_is_not_the_old_one() {
    let lab = start("PC-SERVER").await;
    let me = pc("BANCO-1");
    let (h, r) = me.c.request_pairing(&lab.addr).await.unwrap();
    let c = &lab.srv.clients()[0];
    assert_eq!((c.code.as_str(), c.code.len()), (r.code.as_str(), 7));
    let id = lanusb_core::identity::Identity::load(me.dir.path()).unwrap();
    let old = lanusb_core::identity::pairing_code(&lanusb_core::identity::public_from_hex(&h.public_key).unwrap(), &id.public());
    assert_ne!(c.code, old);
    // Il servizio e la finestra chiedono insieme: il codice resta quello.
    let again = Connector { data_dir: me.dir.path().into(), ..pc("BANCO-1").c };
    assert_eq!(again.request_pairing(&lab.addr).await.unwrap().1.code, r.code);
    // Accettato: resta da confrontare finché qualcuno non lo dice.
    lab.srv.approve_client(&c.id).unwrap();
    me.c.request_pairing(&lab.addr).await.unwrap();
    assert_eq!(me.known().servers[0].to_check, r.code);
    me.c.checked(&h.id).unwrap();
    assert!(me.known().servers[0].to_check.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_before_0_5_still_pairs() {
    // Le sue richieste non hanno impronta né numero.
    let lab = start("PC-SERVER").await;
    let me = lanusb_core::identity::Identity::generate();
    let sid = lab.srv.identity().id();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let body = serde_json::json!({ "client_id": me.id(), "public_key": me.public_hex(), "name": "VECCHIO", "signature": me.sign(&lanusb_core::identity::pair_message(&sid, &me.id(), "VECCHIO")) });
    let r: serde_json::Value = http.post(format!("http://{}/api/v1/pair", lab.addr)).json(&body).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["code"], lanusb_core::identity::pairing_code(&lab.srv.identity().public(), &me.public()));
    lab.srv.approve_client("VECCHIO").unwrap();
    let h: serde_json::Value = http.get(format!("http://{}/api/v1/hello?nonce=x", lab.addr)).send().await.unwrap().json().await.unwrap();
    let ch = h["challenge"].as_str().unwrap();
    let body = serde_json::json!({ "client_id": me.id(), "challenge": ch, "signature": me.sign(&lanusb_core::identity::auth_message(&sid, &me.id(), ch)) });
    let r = http.post(format!("http://{}/api/v1/auth", lab.addr)).json(&body).send().await.unwrap();
    assert!(r.status().is_success());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_pcs_with_the_same_name_do_not_swap() {
    let lab = start("PC-SERVER").await;
    let (a, b) = (pc("BANCO-1"), pc("BANCO-1"));
    let first = a.pair(&lab).await;
    b.pair(&lab).await;
    // Da questo PC gli indirizzi sono uguali: è come un PC reinstallato, che
    // prende il posto di prima. Il vecchio non entra più.
    assert_eq!(lab.srv.clients().len(), 1);
    assert!(first.devices().await.is_err());
    // Con due indirizzi diversi restano due: vedi le prove del registro.
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guessing_keys_gets_nowhere() {
    let lab = start("PC-SERVER").await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut last = 0;
    for i in 0..20 {
        let body = serde_json::json!({ "client_id": format!("X{i}"), "public_key": "00", "name": "X", "signature": "00" });
        last = http.post(format!("http://{}/api/v1/pair", lab.addr)).json(&body).send().await.unwrap().status().as_u16();
    }
    assert_eq!(last, 429);
}

/// Una copia di sicurezza, anche di file strani, non è un ransomware; otto
/// foto buone che diventano illeggibili sì.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_backup_is_fine_spoiling_files_is_not() {
    let lab = start("PC-SERVER").await;
    let me = pc("BANCO-1");
    me.pair(&lab).await;
    let api = me.c.connect(None).await.unwrap();
    let key = api.devices().await.unwrap().into_iter().find(|d| d.kind == lanusb_core::model::DeviceKind::Storage).unwrap().key.to_string();
    let f = me.dir.path().join("f");
    let put = async |path: String, bytes: Vec<u8>| {
        std::fs::write(&f, bytes).unwrap();
        api.file_put(&key, "BANCO-1", 0, &path, &f).await
    };
    let photo = |n: u8| [&b"\xff\xd8\xff\xe0"[..], &[n; 200]].concat();
    for i in 0..30u8 {
        put(format!("strano {i}.pdf"), vec![i + 1; 300]).await.unwrap();
        // Riscrivere un file che era già strano non lo rovina.
        put(format!("strano {i}.pdf"), vec![i + 2; 300]).await.unwrap();
        put(format!("foto {i}.jpg"), photo(i)).await.unwrap();
        // Ritoccata e salvata di nuovo: è ancora una foto.
        put(format!("foto {i}.jpg"), photo(i + 1)).await.unwrap();
    }
    let mut done = 0;
    let e = loop {
        match put(format!("foto {done}.jpg"), vec![0x91; 300]).await {
            Ok(_) => done += 1,
            Err(e) => break e.to_string(),
        }
        assert!(done < 30, "nessuno l'ha fermato");
    };
    assert!(done == 8 && e.contains("antivirus"), "{done} {e}");
    // Leggere si può ancora.
    api.file_get(&key, "BANCO-1", 0, "foto 20.jpg", &f).await.unwrap();
}
