//! Collegamento cifrato tra i PC (dalla 0.5), sulla porta di sempre.
//!
//! Il server parla TLS 1.3 con la **sua chiave d'identità**, quella che il
//! client ha fissato all'abbinamento: niente autorità, niente nomi. Chi prende
//! il nome o l'indirizzo del server non ha quella chiave, quindi non può
//! rispondere al suo posto né leggere quello che passa.
//!
//! Sulla stessa porta restano le richieste in chiaro di chi non può fare
//! altro: client più vecchi, telefoni con il browser, programmi di questo PC.
//! Il primo byte dice chi è: un saluto TLS comincia sempre con 0x16.

use lanusb_core::identity::{public_from_hex, Identity};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

/// Tempo per il primo byte e per la stretta di mano.
const GREETING: Duration = Duration::from_secs(60);
const HANDSHAKE: Duration = Duration::from_secs(10);
/// Collegamenti che stanno ancora salutando: oltre, i nuovi aspettano. Chi
/// ne apre a migliaia senza dire niente non consuma tutta la memoria.
const GREETING_AT_ONCE: usize = 2048;
/// Collegamenti aperti da uno stesso indirizzo: un PC guasto o infetto che ne
/// apre a raffica non toglie il posto agli altri. Largo, perché dietro un solo
/// indirizzo può esserci una VPN con tutti i client di una sede.
pub const PER_ADDRESS: usize = 384;

/// Conta i collegamenti di ogni indirizzo. Questo stesso PC non ha limite.
#[derive(Clone)]
pub struct Seats {
    max: usize,
    taken: Arc<std::sync::Mutex<std::collections::HashMap<std::net::IpAddr, usize>>>,
}

/// Un posto preso: si libera quando il collegamento finisce.
pub struct Seat(Option<(Seats, std::net::IpAddr)>);

impl Seats {
    pub fn new(max: usize) -> Self {
        Self { max, taken: Arc::default() }
    }

    /// `None`: da quell'indirizzo ce ne sono già troppi.
    pub fn take(&self, ip: std::net::IpAddr) -> Option<Seat> {
        let ip = ip.to_canonical();
        if ip.is_loopback() {
            return Some(Seat(None));
        }
        let mut g = self.taken.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let n = g.entry(ip).or_insert(0);
        if *n >= self.max {
            return None;
        }
        *n += 1;
        Some(Seat(Some((self.clone(), ip))))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let Some((s, ip)) = self.0.take() else { return };
        let mut g = s.taken.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(n) = g.get_mut(&ip) {
            *n -= 1;
            if *n == 0 {
                g.remove(&ip);
            }
        }
    }
}

/// La richiesta è arrivata cifrata (estensione della richiesta).
#[derive(Debug, Clone, Copy)]
pub struct Secure;

/// Chi è dall'altra parte, e come parla.
#[derive(Debug, Clone, Copy)]
pub struct Peer {
    pub addr: SocketAddr,
    pub secure: bool,
}

/// Cifrari: AES dove il processore lo fa da solo, altrimenti ChaCha20, che
/// sui Raspberry e sui PC vecchi è molto più veloce.
// Niente chiavi post-quantistiche: qui passano dati di casa, non segreti da
// tenere per decenni, e l'altra libreria non si compila per tutti i sistemi.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    use rustls::crypto::ring::{cipher_suite as c, default_provider};
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let aes = std::arch::is_x86_feature_detected!("aes");
    #[cfg(target_arch = "aarch64")]
    let aes = std::arch::is_aarch64_feature_detected!("aes");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
    let aes = false;
    let cipher_suites = if aes { vec![c::TLS13_AES_128_GCM_SHA256, c::TLS13_CHACHA20_POLY1305_SHA256] } else { vec![c::TLS13_CHACHA20_POLY1305_SHA256, c::TLS13_AES_128_GCM_SHA256] };
    Arc::new(rustls::crypto::CryptoProvider { cipher_suites, ..default_provider() })
}

// ------------------------------------------------------------ client

/// Accetta solo chi firma la stretta di mano con la chiave fissata. Il
/// certificato non conta: conta chi possiede la chiave.
#[derive(Debug)]
struct Pinned([u8; 32]);

/// Testo dell'errore quando risponde un altro PC (vedi [`is_impostor`]).
const IMPOSTOR: &str = "lanusb: chiave del server diversa";

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3".into()))
    }

    fn verify_tls13_signature(&self, message: &[u8], _: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        if dss.scheme == SignatureScheme::ED25519 && lanusb_core::identity::verify_bytes(&self.0, message, dss.signature()) {
            Ok(HandshakeSignatureValid::assertion())
        } else {
            Err(rustls::Error::General(IMPOSTOR.into()))
        }
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

/// Configurazione per parlare con il server che ha questa chiave pubblica.
pub fn client_config(server_key_hex: &str) -> Option<rustls::ClientConfig> {
    let key = public_from_hex(server_key_hex)?;
    let mut c = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned(key)))
        .with_no_client_auth();
    // I nomi non servono a niente qui: non si dicono in giro.
    c.enable_sni = false;
    Some(c)
}

/// Dall'altra parte c'è un PC con un'altra chiave.
pub fn is_impostor(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut at = Some(e);
    while let Some(x) = at {
        if x.to_string().contains(IMPOSTOR) {
            return true;
        }
        at = x.source();
    }
    false
}

// ------------------------------------------------------------ server

fn server_config(me: &Identity) -> anyhow::Result<Arc<rustls::ServerConfig>> {
    let der = PrivatePkcs8KeyDer::from(me.pkcs8());
    let key = rcgen::KeyPair::from_pkcs8_der_and_sign_algo(&der, &rcgen::PKCS_ED25519)?;
    let mut p = rcgen::CertificateParams::default();
    let mut dn = rcgen::DistinguishedName::new();
    dn.push(rcgen::DnType::CommonName, format!("LanUSB {}", me.id()));
    p.distinguished_name = dn;
    let cert = p.self_signed(&key)?;
    let mut c = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(cert.der().to_vec())], PrivateKeyDer::Pkcs8(der))?;
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(c))
}

/// Un collegamento, cifrato o no.
pub enum Io {
    Plain(TcpStream, Seat),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>, Seat),
}

impl AsyncRead for Io {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Io::Plain(s, _) => Pin::new(s).poll_read(cx, buf),
            Io::Tls(s, _) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Io {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Io::Plain(s, _) => Pin::new(s).poll_write(cx, buf),
            Io::Tls(s, _) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Io::Plain(s, _) => Pin::new(s).poll_flush(cx),
            Io::Tls(s, _) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Io::Plain(s, _) => Pin::new(s).poll_shutdown(cx),
            Io::Tls(s, _) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }

    fn poll_write_vectored(self: Pin<&mut Self>, cx: &mut Context<'_>, bufs: &[std::io::IoSlice<'_>]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Io::Plain(s, _) => Pin::new(s).poll_write_vectored(cx, bufs),
            Io::Tls(s, _) => Pin::new(s.as_mut()).poll_write_vectored(cx, bufs),
        }
    }

    fn is_write_vectored(&self) -> bool {
        match self {
            Io::Plain(s, _) => s.is_write_vectored(),
            Io::Tls(s, _) => s.is_write_vectored(),
        }
    }
}

/// Ascolto sulla porta di controllo: cifrato e in chiaro insieme. Ogni
/// saluto va per conto suo, così uno lento non ferma gli altri.
pub struct Door {
    rx: tokio::sync::mpsc::Receiver<(Io, SocketAddr)>,
    local: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Door {
    fn drop(&mut self) {
        // La porta si libera subito, anche per un server che riparte.
        self.task.abort();
    }
}

impl Door {
    /// `near` dice se da un indirizzo si può bussare.
    pub fn new(tcp: tokio::net::TcpListener, me: &Identity, near: impl Fn(std::net::IpAddr) -> bool + Send + 'static) -> anyhow::Result<Self> {
        let local = tcp.local_addr()?;
        let acceptor = tokio_rustls::TlsAcceptor::from(server_config(me)?);
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        let room = Arc::new(tokio::sync::Semaphore::new(GREETING_AT_ONCE));
        let seats = Seats::new(PER_ADDRESS);
        let task = tokio::spawn(async move {
            loop {
                let Ok(seat) = room.clone().acquire_owned().await else { return };
                let (sock, peer) = match tcp.accept().await {
                    Ok(x) => x,
                    Err(e) => {
                        tracing::debug!("porta di controllo: accept: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                if !near(peer.ip()) {
                    continue;
                }
                let Some(mine) = seats.take(peer.ip()) else {
                    tracing::debug!("porta di controllo: troppi collegamenti da {peer}, chiuso");
                    continue;
                };
                let (acceptor, tx) = (acceptor.clone(), tx.clone());
                tokio::spawn(async move {
                    let _seat = seat;
                    let _ = sock.set_nodelay(true);
                    let mut first = [0u8; 1];
                    let tls = match tokio::time::timeout(GREETING, sock.peek(&mut first)).await {
                        Ok(Ok(1)) => first[0] == 0x16,
                        _ => return,
                    };
                    let io = if tls {
                        match tokio::time::timeout(HANDSHAKE, acceptor.accept(sock)).await {
                            Ok(Ok(s)) => Io::Tls(Box::new(s), mine),
                            Ok(Err(e)) => return tracing::debug!("collegamento cifrato da {peer} non riuscito: {e}"),
                            Err(_) => return,
                        }
                    } else {
                        Io::Plain(sock, mine)
                    };
                    let _ = tx.send((io, peer)).await;
                });
            }
        });
        Ok(Self { rx, local, task })
    }
}

impl axum::serve::Listener for Door {
    type Io = Io;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.rx.recv().await {
            Some(x) => x,
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local)
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, Door>> for Peer {
    fn connect_info(s: axum::serve::IncomingStream<'_, Door>) -> Self {
        Self { addr: *s.remote_addr(), secure: matches!(s.io(), Io::Tls(..)) }
    }
}

/// Dal collegamento alla richiesta: l'indirizzo dove tutti lo cercano, e il
/// segno [`Secure`] se è cifrata.
pub async fn label(axum::extract::ConnectInfo(p): axum::extract::ConnectInfo<Peer>, mut req: axum::extract::Request) -> axum::extract::Request {
    req.extensions_mut().insert(axum::extract::ConnectInfo(p.addr));
    if p.secure {
        req.extensions_mut().insert(Secure);
    }
    req
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;

    async fn door(me: &Identity) -> SocketAddr {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let d = Door::new(l, me, |_| true).unwrap();
        let at = d.local;
        let app = axum::Router::new()
            .route("/", get(|a: axum::extract::ConnectInfo<SocketAddr>, s: Option<axum::Extension<Secure>>| async move { format!("{} {}", a.0.ip(), s.is_some()) }))
            .layer(axum::middleware::map_request(label));
        tokio::spawn(async move { axum::serve(d, app.into_make_service_with_connect_info::<Peer>()).await.unwrap() });
        at
    }

    fn http(key: &Identity) -> reqwest::Client {
        reqwest::Client::builder().no_proxy().use_preconfigured_tls(client_config(&key.public_hex()).unwrap()).build().unwrap()
    }

    #[tokio::test]
    async fn one_port_speaks_both_and_only_the_right_key_passes() {
        let (me, other) = (Identity::generate(), Identity::generate());
        let at = door(&me).await;
        let ask = |c: reqwest::Client, s: &'static str| async move { c.get(format!("{s}://{at}/")).send().await };
        assert_eq!(ask(http(&me), "https").await.unwrap().text().await.unwrap(), "127.0.0.1 true");
        assert_eq!(ask(http(&me), "http").await.unwrap().text().await.unwrap(), "127.0.0.1 false");
        let e = ask(http(&other), "https").await.unwrap_err();
        assert!(is_impostor(&e), "{e:?}");
    }

    #[tokio::test]
    async fn silent_callers_do_not_block_the_others() {
        let me = Identity::generate();
        let at = door(&me).await;
        let mut quiet = Vec::new();
        for _ in 0..100 {
            quiet.push(TcpStream::connect(at).await.unwrap());
        }
        let r = tokio::time::timeout(Duration::from_secs(5), http(&me).get(format!("https://{at}/")).send()).await.unwrap().unwrap();
        assert!(r.status().is_success());
    }

    #[test]
    fn one_address_cannot_take_every_seat() {
        let s = Seats::new(2);
        let (bad, good) = ("192.0.2.66".parse().unwrap(), "192.0.2.10".parse().unwrap());
        let a = s.take(bad).unwrap();
        let _b = s.take(bad).unwrap();
        // Lo stesso indirizzo scritto in IPv6 è lo stesso PC.
        assert!(s.take(bad).is_none() && s.take("::ffff:192.0.2.66".parse().unwrap()).is_none());
        assert!(s.take(good).is_some(), "gli altri entrano");
        drop(a);
        assert!(s.take(bad).is_some(), "chi chiude libera il posto");
        assert!((0..50).map(|_| s.take("127.0.0.1".parse().unwrap())).collect::<Vec<_>>().iter().all(Option::is_some));
        assert_eq!(s.taken.lock().unwrap().len(), 1, "chi se n'è andato non resta in memoria");
    }

    #[tokio::test]
    async fn an_old_server_is_not_an_impostor() {
        // Un server prima della 0.5 risponde in chiaro a un saluto TLS.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, axum::Router::new().route("/", get(|| async { "ok" }))).await.unwrap() });
        let e = http(&Identity::generate()).get(format!("https://{at}/")).send().await.unwrap_err();
        assert!(!is_impostor(&e), "{e:?}");
    }
}
