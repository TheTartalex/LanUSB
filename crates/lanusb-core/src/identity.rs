//! **Identità dei PC** e **approvazione delle postazioni**.
//!
//! Ogni installazione genera una volta sola una coppia di chiavi Ed25519.
//! L'identificativo del PC deriva dalla chiave pubblica: non dipende
//! dall'indirizzo IP né dal nome, quindi non cambia se il DHCP assegna un
//! indirizzo diverso. Se il PC viene reinstallato da zero cambia (è un PC
//! "nuovo" e va riapprovato).
//!
//! * `ABCD-EFGH-JKMN-PQRS`: 16 caratteri base32 (alfabeto di Crockford, senza
//!   I L O U) = primi 80 bit dello SHA-256 della chiave pubblica.
//! * Codice di abbinamento: 6 cifre calcolate da entrambe le chiavi, mostrate
//!   sia sulla postazione sia sul principale; se coincidono l'utente sa che
//!   sta approvando proprio quel PC.
//!
//! Il principale tiene l'elenco delle postazioni (in attesa, approvate,
//! rifiutate); la postazione tiene l'elenco dei principali conosciuti, con
//! la chiave fissata al primo abbinamento e l'ultimo indirizzo visto.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Identificativo di un PC derivato dalla sua chiave pubblica.
pub fn id_from_public(public: &[u8; 32]) -> String {
    let h = Sha256::digest(public);
    // 80 bit = 16 caratteri da 5 bit.
    let mut bits: u128 = 0;
    for b in &h[..10] {
        bits = (bits << 8) | *b as u128;
    }
    let mut s = String::with_capacity(19);
    for i in 0..16 {
        if i > 0 && i % 4 == 0 {
            s.push('-');
        }
        let shift = 5 * (15 - i);
        s.push(CROCKFORD[((bits >> shift) & 31) as usize] as char);
    }
    s
}

/// Forma canonica di un identificativo scritto a mano (minuscole, senza
/// trattini, O→0, I/L→1).
pub fn normalize_id(s: &str) -> String {
    let raw: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    raw.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// Codice di abbinamento a 6 cifre (uguale sui due PC), come lo facevano le
/// versioni prima della 0.5: dipende solo dalle chiavi, e chi ne prova tante
/// ne trova una con lo stesso codice. Resta per i PC non aggiornati.
pub fn pairing_code(server_public: &[u8; 32], client_public: &[u8; 32]) -> String {
    let mut h = Sha256::new();
    h.update(b"lanusb-pair-code-v1");
    h.update(server_public);
    h.update(client_public);
    let d = h.finalize();
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

/// Codice di abbinamento dalla 0.5. Il client sceglie un numero e ne manda
/// prima solo l'impronta ([`pair_commit`]), il server risponde con il suo,
/// poi il client svela il proprio: chi si mette in mezzo deve scegliere prima
/// di sapere che codice verrà, e lo indovina una volta su un milione.
pub fn pairing_code_v2(server_public: &[u8; 32], client_public: &[u8; 32], client_nonce: &str, server_nonce: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"lanusb-pair-code-v2");
    h.update(server_public);
    h.update(client_public);
    for n in [client_nonce, server_nonce] {
        h.update((n.len() as u64).to_be_bytes());
        h.update(n);
    }
    let d = h.finalize();
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

/// Impronta del numero del client, da mandare prima del numero.
pub fn pair_commit(client_nonce: &str) -> String {
    hex(&Sha256::digest(format!("lanusb-pair-commit-v2|{client_nonce}")))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

pub fn public_from_hex(s: &str) -> Option<[u8; 32]> {
    unhex(s)?.try_into().ok()
}

/// Numero casuale da usare come sfida (hex).
pub fn random_nonce() -> String {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("generatore casuale del sistema");
    hex(&b)
}

/// Verifica una firma (chiave e firma in hex).
pub fn verify(public: &[u8; 32], message: &str, signature_hex: &str) -> bool {
    unhex(signature_hex).is_some_and(|sig| verify_bytes(public, message.as_bytes(), &sig))
}

/// Come [`verify`], con i byte così come sono.
pub fn verify_bytes(public: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(public) else { return false };
    let Ok(sig) = <[u8; 64]>::try_from(signature) else { return false };
    key.verify_strict(message, &Signature::from_bytes(&sig)).is_ok()
}

/// Messaggi firmati: il prefisso impedisce di riusare una firma per
/// un'operazione diversa.
pub fn hello_message(server_id: &str, client_nonce: &str, challenge: &str) -> String {
    format!("lanusb-hello-v1|{server_id}|{client_nonce}|{challenge}")
}

pub fn pair_message(server_id: &str, client_id: &str, name: &str) -> String {
    format!("lanusb-pair-v1|{server_id}|{client_id}|{name}")
}

pub fn auth_message(server_id: &str, client_id: &str, challenge: &str) -> String {
    format!("lanusb-auth-v1|{server_id}|{client_id}|{challenge}")
}

pub fn discover_message(server_id: &str, nonce: &str, name: &str, port: u16) -> String {
    format!("lanusb-discover-v1|{server_id}|{nonce}|{name}|{port}")
}

/// Identità di questo PC.
#[derive(Clone)]
pub struct Identity {
    key: SigningKey,
}

#[derive(Serialize, Deserialize)]
struct IdentityFile {
    /// Chiave privata (seme Ed25519, hex).
    secret: String,
    /// Copia dell'identificativo, solo per chi legge il file.
    id: String,
}

impl Identity {
    pub fn generate() -> Self {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).expect("generatore casuale del sistema");
        Self { key: SigningKey::from_bytes(&seed) }
    }

    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("identity.json")
    }

    /// Legge l'identità, o la crea la prima volta.
    pub fn load_or_create(data_dir: &Path) -> std::io::Result<Self> {
        match Self::load(data_dir) {
            Ok(i) => Ok(i),
            // Rovinata senza rimedio: meglio un PC da riabbinare che un server
            // che non parte più. Chi non può toglierla riceve l'errore.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                std::fs::remove_file(Self::path(data_dir)).map_err(|_| e)?;
                tracing::error!("chiave di questo PC persa: se ne crea una nuova, gli altri PC vanno riabbinati");
                Self::load_or_create(data_dir)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let i = Self::generate();
                std::fs::create_dir_all(data_dir)?;
                let f = IdentityFile { secret: hex(&i.key.to_bytes()), id: i.id() };
                // Scrittura atomica: due processi che partono insieme non
                // devono lasciare un file a metà.
                let tmp = data_dir.join(format!("identity.json.{}", std::process::id()));
                std::fs::File::create(&tmp).and_then(|mut o| {
                    std::io::Write::write_all(&mut o, &serde_json::to_vec_pretty(&f)?)?;
                    o.sync_all()
                })?;
                restrict(&tmp);
                match std::fs::hard_link(&tmp, Self::path(data_dir)) {
                    Ok(()) => {
                        // Un file a parte, non un altro nome dello stesso:
                        // un guasto non li prende insieme.
                        let _ = std::fs::copy(&tmp, crate::fsutil::spare(&Self::path(data_dir)));
                        let _ = std::fs::remove_file(&tmp);
                        Ok(i)
                    }
                    Err(_) => {
                        // Un altro processo l'ha appena creata: si usa quella.
                        let _ = std::fs::remove_file(&tmp);
                        Self::load(data_dir)
                    }
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Butta l'identità di questo PC: la prossima lettura ne crea una nuova.
    /// Con lei gli abbinamenti, che erano legati a quella. Restituisce
    /// l'identificativo di prima.
    pub fn renew(data_dir: &Path) -> std::io::Result<Option<String>> {
        let old = Self::load(data_dir).ok().map(|i| i.id());
        match std::fs::remove_file(Self::path(data_dir)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let _ = std::fs::remove_file(crate::fsutil::spare(&Self::path(data_dir)));
        let mut k = KnownServers::load(data_dir);
        (k.servers, k.last_used, k.pairing) = Default::default();
        k.save()?;
        Ok(old)
    }

    pub fn load(data_dir: &Path) -> std::io::Result<Self> {
        let seed: [u8; 32] = crate::fsutil::read_kept(&Self::path(data_dir), |b| unhex(&serde_json::from_slice::<IdentityFile>(b).ok()?.secret)?.try_into().ok())?;
        Ok(Self { key: SigningKey::from_bytes(&seed) })
    }

    pub fn public(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    pub fn public_hex(&self) -> String {
        hex(&self.public())
    }

    pub fn id(&self) -> String {
        id_from_public(&self.public())
    }

    /// La chiave come la vogliono le librerie TLS (PKCS#8). Resta su questo PC.
    pub fn pkcs8(&self) -> Vec<u8> {
        const HEAD: [u8; 16] = [0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
        [&HEAD[..], &self.key.to_bytes()].concat()
    }

    /// Numero di questo client per il codice di abbinamento: uguale per il
    /// servizio e la finestra, diverso a ogni giro, segreto finché non si svela.
    pub fn pair_nonce(&self, server_id: &str, round: u64) -> String {
        hex(&Sha256::digest(self.sign(&format!("lanusb-pair-nonce-v2|{server_id}|{round}"))))
    }

    pub fn sign(&self, message: &str) -> String {
        hex(&self.key.sign(message.as_bytes()).to_bytes())
    }
}

/// Il file dell'identità è leggibile dagli utenti del PC (la riga di
/// comando e l'agente la usano), ma non modificabile.
pub(crate) fn restrict(p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644));
    }
    #[cfg(not(unix))]
    let _ = p;
}

// ------------------------------------------------------- lato principale

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientStatus {
    Pending,
    Approved,
    Rejected,
}

impl ClientStatus {
    pub fn label_it(self) -> &'static str {
        match self {
            Self::Pending => crate::tr!("in attesa di approvazione", "waiting for approval"),
            Self::Approved => "approvata",
            Self::Rejected => "rifiutata",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRecord {
    pub id: String,
    pub public_key: String,
    /// Nome della postazione: è quello usato nelle regole dei dispositivi
    /// (postazioni ammesse, priorità).
    pub name: String,
    pub status: ClientStatus,
    pub first_seen: String,
    pub last_seen: String,
    pub last_ip: String,
    /// Codice di abbinamento da confrontare con quello della postazione.
    /// Vuoto finché i due PC non si sono scambiati i numeri.
    pub code: String,
    /// Impronta del numero del client (vedi [`pairing_code_v2`]); vuota con i
    /// client prima della 0.5.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub commit: String,
    /// Numero del server per questo client.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nonce: String,
    /// Un altro client già accettato con lo stesso nome (calcolato, mai salvato).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<Twin>,
}

/// Il client già accettato che ha lo stesso nome di uno in attesa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Twin {
    pub id: String,
    pub last_seen: String,
    pub last_ip: String,
    /// Si è collegato da poco, da un altro indirizzo: è un altro PC acceso,
    /// non lo stesso reinstallato.
    pub alive: bool,
}

/// Quello che il client manda per il codice: impronta e poi numero.
#[derive(Debug, Clone, Copy, Default)]
pub struct Proof<'a> {
    pub commit: Option<&'a str>,
    pub nonce: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairOutcome {
    New(ClientRecord),
    Known(ClientRecord),
}

/// Elenco delle postazioni conosciute dal principale.
#[derive(Debug, Default)]
pub struct ClientRegistry {
    clients: BTreeMap<String, ClientRecord>,
    path: Option<PathBuf>,
    /// Numeri dati di recente a ogni client: chi ne chiede tanti sta
    /// provando a indovinare un codice.
    rounds: BTreeMap<String, Vec<std::time::Instant>>,
    /// Ultimo contatto in questa sessione del servizio.
    seen: BTreeMap<String, std::time::Instant>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PairError {
    #[error("{}", crate::tr!("la chiave non corrisponde all'identificativo", "the key does not match the identifier"))]
    BadId,
    #[error("{}", crate::tr!("firma non valida", "invalid signature"))]
    BadSignature,
    #[error("{}", crate::tr!("nome del client mancante o troppo lungo", "client name missing or too long"))]
    BadName,
    #[error("{}", crate::tr!("troppi client in attesa: approvare o rifiutare quelli presenti", "too many clients waiting: approve or refuse the ones in the list"))]
    TooManyPending,
    #[error("{}", crate::tr!("troppe richieste di abbinamento da questo PC: riprova tra un minuto", "too many pairing requests from this PC: try again in a minute"))]
    TooFast,
}

const MAX_PENDING: usize = 50;
/// Numeri nuovi che un client può farsi dare in un minuto.
const ROUNDS_A_MINUTE: usize = 3;
/// Richiesta lasciata a metà: dopo questo tempo libera il posto.
const HALF_DONE: std::time::Duration = std::time::Duration::from_secs(600);
/// Visto entro questo tempo: il PC è acceso.
const ALIVE: std::time::Duration = std::time::Duration::from_secs(1800);

impl ClientRegistry {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("clients.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = Self::path(data_dir);
        let list: Vec<ClientRecord> = crate::fsutil::read_kept(&path, |b| serde_json::from_slice(b).ok()).unwrap_or_default();
        Self { clients: list.into_iter().map(|c| (c.id.clone(), c)).collect(), path: Some(path), ..Self::default() }
    }

    pub fn in_memory() -> Self {
        Self::default()
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            let list: Vec<&ClientRecord> = self.clients.values().collect();
            // Con il disco pieno resta l'elenco di prima, intero.
            if let Err(e) = serde_json::to_vec_pretty(&list).map_err(std::io::Error::other).and_then(|b| crate::fsutil::write_kept(p, &b)) {
                tracing::warn!("elenco dei client non salvato: {e}");
            }
        }
    }

    pub fn list(&self) -> Vec<ClientRecord> {
        self.clients.values().map(|c| ClientRecord { twin: self.twin(c), ..c.clone() }).collect()
    }

    /// Il client accettato con lo stesso nome di uno che non lo è ancora.
    fn twin(&self, of: &ClientRecord) -> Option<Twin> {
        if of.status == ClientStatus::Approved {
            return None;
        }
        self.clients
            .values()
            .filter(|c| c.id != of.id && c.status == ClientStatus::Approved && c.name.eq_ignore_ascii_case(&of.name))
            .map(|c| Twin { id: c.id.clone(), last_seen: c.last_seen.clone(), last_ip: c.last_ip.clone(), alive: c.last_ip != of.last_ip && self.seen.get(&c.id).is_some_and(|t| t.elapsed() < ALIVE) })
            .max_by_key(|t| t.alive)
    }

    pub fn get(&self, id: &str) -> Option<&ClientRecord> {
        self.clients.get(id)
    }

    /// Richiesta di abbinamento (ripetibile: la postazione la rimanda finché
    /// non è approvata).
    #[allow(clippy::too_many_arguments)]
    pub fn pair(
        &mut self,
        server: &Identity,
        client_id: &str,
        public_hex: &str,
        name: &str,
        signature: &str,
        ip: &str,
        now: &str,
        proof: Proof<'_>,
    ) -> Result<PairOutcome, PairError> {
        let public = public_from_hex(public_hex).ok_or(PairError::BadId)?;
        if id_from_public(&public) != client_id {
            return Err(PairError::BadId);
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(PairError::BadName);
        }
        if !verify(&public, &pair_message(&server.id(), client_id, name), signature) {
            return Err(PairError::BadSignature);
        }
        if let Some(c) = self.clients.get_mut(client_id) {
            c.last_seen = now.to_string();
            c.last_ip = ip.to_string();
            // Il nome si aggiorna solo finché la postazione non è approvata:
            // dopo lo cambia solo il principale.
            if c.status == ClientStatus::Pending {
                c.name = name.to_string();
            }
            let told = Self::exchange(c, server, &public, proof, &mut self.rounds)?;
            let out = c.clone();
            self.save();
            return Ok(if told && out.status == ClientStatus::Pending { PairOutcome::New(out) } else { PairOutcome::Known(out) });
        }
        // Richieste lasciate a metà da tempo: non occupano il posto.
        let rounds = &self.rounds;
        self.clients.retain(|id, c| c.status != ClientStatus::Pending || !c.code.is_empty() || rounds.get(id).and_then(|r| r.last()).is_some_and(|t| t.elapsed() < HALF_DONE));
        if self.clients.values().filter(|c| c.status == ClientStatus::Pending).count() >= MAX_PENDING {
            return Err(PairError::TooManyPending);
        }
        let mut rec = ClientRecord {
            id: client_id.to_string(),
            public_key: public_hex.to_string(),
            name: name.to_string(),
            status: ClientStatus::Pending,
            first_seen: now.to_string(),
            last_seen: now.to_string(),
            last_ip: ip.to_string(),
            code: String::new(),
            commit: String::new(),
            nonce: String::new(),
            twin: None,
        };
        let told = Self::exchange(&mut rec, server, &public, proof, &mut self.rounds)?;
        self.clients.insert(client_id.to_string(), rec.clone());
        self.save();
        Ok(if told { PairOutcome::New(rec) } else { PairOutcome::Known(rec) })
    }

    /// Scambio dei numeri per il codice. Vero quando il codice è appena nato.
    fn exchange(c: &mut ClientRecord, server: &Identity, public: &[u8; 32], proof: Proof<'_>, rounds: &mut BTreeMap<String, Vec<std::time::Instant>>) -> Result<bool, PairError> {
        if c.status == ClientStatus::Rejected {
            return Ok(false);
        }
        match proof.commit {
            None => {
                // Client prima della 0.5.
                if c.code.is_empty() && c.commit.is_empty() {
                    c.code = pairing_code(&server.public(), public);
                    return Ok(true);
                }
                return Ok(false);
            }
            Some(h) if h != c.commit => {
                if h.len() != 64 {
                    return Err(PairError::BadSignature);
                }
                let r = rounds.entry(c.id.clone()).or_default();
                r.retain(|t| t.elapsed().as_secs() < 60);
                if r.len() >= ROUNDS_A_MINUTE {
                    return Err(PairError::TooFast);
                }
                r.push(std::time::Instant::now());
                (c.commit, c.nonce, c.code) = (h.to_string(), random_nonce(), String::new());
            }
            Some(_) => {}
        }
        if let Some(n) = proof.nonce.filter(|_| c.code.is_empty()) {
            if pair_commit(n) != c.commit {
                return Err(PairError::BadSignature);
            }
            c.code = pairing_code_v2(&server.public(), public, n, &c.nonce);
            return Ok(true);
        }
        Ok(false)
    }

    /// Trova una postazione per identificativo (anche scritto a mano o
    /// abbreviato all'inizio) o per nome.
    pub fn find(&self, query: &str) -> Option<&ClientRecord> {
        let n = normalize_id(query);
        if let Some(c) = self.clients.get(&n) {
            return Some(c);
        }
        let by_prefix: Vec<_> = self.clients.values().filter(|c| n.len() >= 4 && c.id.starts_with(&n)).collect();
        if by_prefix.len() == 1 {
            return Some(by_prefix[0]);
        }
        let by_name: Vec<_> = self.clients.values().filter(|c| c.name.eq_ignore_ascii_case(query.trim())).collect();
        (by_name.len() == 1).then(|| by_name[0])
    }

    /// Approva: le altre postazioni approvate con lo stesso nome (es. lo
    /// stesso PC prima di una reinstallazione) vengono tolte, perché le
    /// regole dei dispositivi usano il nome. Restituisce quelle tolte.
    ///
    /// Se però quella con lo stesso nome è accesa adesso sono due PC diversi:
    /// restano tutte e due, e quella nuova diventa «NOME 2», senza prendersi
    /// le regole dell'altra.
    pub fn approve(&mut self, id: &str) -> Option<Vec<ClientRecord>> {
        let rec = self.clients.get(id)?;
        if self.twin(rec).is_some_and(|t| t.alive) {
            let base = rec.name.clone();
            let name = (2..).map(|n| format!("{base} {n}")).find(|n| !self.clients.values().any(|c| c.name.eq_ignore_ascii_case(n)))?;
            let c = self.clients.get_mut(id)?;
            (c.name, c.status) = (name, ClientStatus::Approved);
            self.save();
            return Some(vec![]);
        }
        let name = rec.name.clone();
        let replaced: Vec<String> =
            self.clients.values().filter(|c| c.id != id && c.status == ClientStatus::Approved && c.name.eq_ignore_ascii_case(&name)).map(|c| c.id.clone()).collect();
        let removed = replaced.iter().filter_map(|r| self.clients.remove(r)).collect();
        self.clients.get_mut(id)?.status = ClientStatus::Approved;
        self.save();
        Some(removed)
    }

    pub fn reject(&mut self, id: &str) -> bool {
        let Some(c) = self.clients.get_mut(id) else { return false };
        c.status = ClientStatus::Rejected;
        self.save();
        true
    }

    /// Dimentica la postazione: per tornare dovrà chiedere di nuovo.
    pub fn remove(&mut self, id: &str) -> Option<ClientRecord> {
        let c = self.clients.remove(id);
        self.save();
        c
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(c) = self.clients.get_mut(id) else { return false };
        c.name = name.trim().to_string();
        self.save();
        true
    }

    pub fn touch(&mut self, id: &str, ip: &str, now: &str) {
        if let Some(c) = self.clients.get_mut(id) {
            self.seen.insert(id.to_string(), std::time::Instant::now());
            let changed = c.last_ip != ip;
            c.last_ip = ip.to_string();
            c.last_seen = now.to_string();
            // Si salva solo se cambia l'indirizzo (non a ogni richiesta).
            if changed {
                self.save();
            }
        }
    }
}

// ------------------------------------------------------- lato postazione

/// Un principale conosciuto dalla postazione.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownServer {
    pub id: String,
    /// Chiave pubblica fissata al primo abbinamento: se un PC risponde con
    /// lo stesso nome ma un'altra chiave non è lui.
    pub public_key: String,
    pub name: String,
    /// Ultimo indirizzo a cui ha risposto ("192.168.1.20:7340").
    pub last_addr: String,
    pub last_seen: String,
    /// Ha già parlato cifrato (dalla 0.5): da allora in chiaro non si
    /// accetta più, altrimenti basterebbe disturbare la rete per leggere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secure: bool,
    /// Il server, da un collegamento cifrato, ha detto che torna a una
    /// versione prima della 0.5: fino a quest'ora (secondi dal 1970) lo si
    /// accetta anche in chiaro.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plain_until: u64,
    /// Codice di abbinamento che nessuno ha ancora confrontato con quello sul
    /// server. Finché c'è, un aggiornamento da questo server vale solo se è
    /// uguale a quello ufficiale. Vuoto: confrontato (o server di prima della 0.5).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to_check: String,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl KnownServer {
    /// Si parla solo cifrato con questo server?
    pub fn only_secure(&self) -> bool {
        self.secure && self.plain_until < crate::time::now_secs()
    }
}

/// Abbinamento in corso con un server: quale numero si sta usando.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    pub round: u64,
    /// Numero del server a cui si è già svelato il proprio.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nonce: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct KnownServers {
    pub servers: Vec<KnownServer>,
    /// Principale usato per ultimo (quello predefinito per i comandi).
    pub last_used: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pairing: BTreeMap<String, Pairing>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl KnownServers {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("servers.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = Self::path(data_dir);
        let mut s: Self = crate::fsutil::read_kept(&path, |b| serde_json::from_slice(b).ok()).unwrap_or_default();
        s.path = Some(path);
        s
    }

    /// Salva; chi non ha i permessi (utente senza diritti di
    /// amministratore) riceve l'errore ma può proseguire: il servizio
    /// aggiorna comunque l'indirizzo per tutti.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(p) = &self.path else { return Ok(()) };
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let data = serde_json::to_vec_pretty(self)?;
        if p.exists() {
            // Riscritto sul posto: così restano i permessi dati dal servizio
            // (gli utenti abbinano i principali anche dall'interfaccia). Prima
            // però si prova che ci sia posto: a metà si perderebbe tutto.
            let probe = p.with_extension(format!("json.{}", std::process::id()));
            let room = std::fs::write(&probe, &data);
            let _ = std::fs::remove_file(&probe);
            if room.as_ref().is_err_and(|e| matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)) {
                return room;
            }
            return std::fs::write(p, data);
        }
        let tmp = p.with_extension(format!("json.{}", std::process::id()));
        std::fs::write(&tmp, data)?;
        restrict(&tmp);
        std::fs::rename(&tmp, p).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Il servizio rende l'elenco dei principali modificabile dagli utenti
    /// del PC (abbinamento dall'interfaccia, senza essere amministratori).
    pub fn share_with_users(data_dir: &Path) {
        let p = data_dir.join("servers.json");
        if !p.exists() {
            let _ = Self::load(data_dir).save();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o666));
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // S-1-5-32-545 = Utenti (qualunque lingua di Windows).
            let _ = std::process::Command::new("icacls").arg(&p).args(["/grant", "*S-1-5-32-545:M"]).creation_flags(0x0800_0000).output();
        }
    }

    pub fn get(&self, id: &str) -> Option<&KnownServer> {
        self.servers.iter().find(|s| s.id == id)
    }

    /// Cerca per identificativo (anche abbreviato), nome o indirizzo.
    pub fn find(&self, query: &str) -> Option<&KnownServer> {
        let q = query.trim();
        let n = normalize_id(q);
        if let Some(s) = self.get(&n) {
            return Some(s);
        }
        fn one(v: Vec<&KnownServer>) -> Option<&KnownServer> {
            if v.len() == 1 { Some(v[0]) } else { None }
        }
        one(self.servers.iter().filter(|s| n.len() >= 4 && s.id.starts_with(&n)).collect())
            .or_else(|| one(self.servers.iter().filter(|s| s.name.eq_ignore_ascii_case(q)).collect()))
            .or_else(|| one(self.servers.iter().filter(|s| s.last_addr == q || s.last_addr.split(':').next() == Some(q)).collect()))
    }

    /// Principale predefinito: l'ultimo usato, o l'unico conosciuto.
    pub fn default_server(&self) -> Option<&KnownServer> {
        self.last_used.as_deref().and_then(|id| self.get(id)).or(if self.servers.len() == 1 { self.servers.first() } else { None })
    }

    /// Aggiunge o aggiorna (indirizzo e nome); la chiave non cambia mai per
    /// lo stesso identificativo.
    pub fn upsert(&mut self, s: KnownServer) {
        match self.servers.iter_mut().find(|k| k.id == s.id) {
            Some(k) => {
                k.name = s.name;
                k.last_addr = s.last_addr;
                k.last_seen = s.last_seen;
                k.secure |= s.secure;
            }
            None => self.servers.push(s),
        }
    }

    /// Il server torna a una versione prima della 0.5: per un'ora si accetta
    /// anche in chiaro. Da chiamare solo se l'ha detto lui, cifrato.
    pub fn allow_plain(&mut self, id: &str) {
        if let Some(k) = self.servers.iter_mut().find(|k| k.id == id) {
            k.plain_until = crate::time::now_secs() + 3600;
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.servers.len();
        self.servers.retain(|s| s.id != id);
        if self.last_used.as_deref() == Some(id) {
            self.last_used = None;
        }
        before != self.servers.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_codes() {
        let a = Identity::generate();
        let b = Identity::generate();
        let id = a.id();
        assert_eq!(id.len(), 19);
        assert_eq!(id.matches('-').count(), 3);
        assert!(id.chars().all(|c| c == '-' || CROCKFORD.contains(&(c as u8))));
        assert_ne!(id, b.id());
        assert_eq!(normalize_id(&id.to_lowercase().replace('-', "")), id);
        assert_eq!(normalize_id("abcO-1iLx"), "ABC0-11 1X".replace(' ', ""));
        let code = pairing_code(&a.public(), &b.public());
        assert_eq!(code.len(), 7);
        assert_eq!(code, pairing_code(&a.public(), &b.public()));
        assert_ne!(code, pairing_code(&b.public(), &a.public()));

        let sig = a.sign("ciao");
        assert!(verify(&a.public(), "ciao", &sig));
        assert!(!verify(&a.public(), "ciaO", &sig));
        assert!(!verify(&b.public(), "ciao", &sig));
        assert!(!verify(&a.public(), "ciao", "zz"));
    }

    #[test]
    fn identity_is_stable() {
        let d = tempfile::tempdir().unwrap();
        let a = Identity::load_or_create(d.path()).unwrap();
        let b = Identity::load_or_create(d.path()).unwrap();
        assert_eq!(a.id(), b.id());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "niente file temporanei rimasti, oltre alla copia buona");
        // Chiave rovinata: torna la stessa, gli altri PC non se ne accorgono.
        std::fs::write(Identity::path(d.path()), b"").unwrap();
        assert_eq!(Identity::load_or_create(d.path()).unwrap().id(), a.id());
        // Persa del tutto: il PC riparte con una nuova.
        for f in [Identity::path(d.path()), crate::fsutil::spare(&Identity::path(d.path()))] {
            std::fs::write(f, b"???").unwrap();
        }
        assert_ne!(Identity::load_or_create(d.path()).unwrap().id(), a.id());
        // Buttata apposta: la copia non la fa risorgere.
        let old = Identity::renew(d.path()).unwrap().unwrap();
        assert_ne!(Identity::load_or_create(d.path()).unwrap().id(), old);
    }

    #[test]
    fn registry_flow() {
        let d = tempfile::tempdir().unwrap();
        let server = Identity::generate();
        let c1 = Identity::generate();
        let mut r = ClientRegistry::load(d.path());
        let sig = c1.sign(&pair_message(&server.id(), &c1.id(), "LAB-1"));

        // Firma di un'altra operazione o identificativo falso: rifiutati.
        assert_eq!(r.pair(&server, &c1.id(), &c1.public_hex(), "LAB-1", &c1.sign("altro"), "10.0.0.5", "t0", Proof::default()), Err(PairError::BadSignature));
        assert_eq!(r.pair(&server, &Identity::generate().id(), &c1.public_hex(), "LAB-1", &sig, "10.0.0.5", "t0", Proof::default()), Err(PairError::BadId));

        let PairOutcome::New(rec) = r.pair(&server, &c1.id(), &c1.public_hex(), "LAB-1", &sig, "10.0.0.5", "t0", Proof::default()).unwrap() else { panic!() };
        assert_eq!(rec.status, ClientStatus::Pending);
        assert_eq!(rec.code, pairing_code(&server.public(), &c1.public()));
        assert!(matches!(r.pair(&server, &c1.id(), &c1.public_hex(), "LAB-1", &sig, "10.0.0.9", "t1", Proof::default()), Ok(PairOutcome::Known(_))));
        assert_eq!(r.find("lab-1").unwrap().last_ip, "10.0.0.9");
        assert_eq!(r.find(&c1.id()[..4]).unwrap().id, c1.id());

        assert_eq!(r.approve(&c1.id()), Some(vec![]));
        // Persistente.
        let r2 = ClientRegistry::load(d.path());
        assert_eq!(r2.get(&c1.id()).unwrap().status, ClientStatus::Approved);

        // Stesso PC reinstallato (nuova chiave, stesso nome): approvandolo
        // sostituisce il vecchio.
        let c1b = Identity::generate();
        let sig = c1b.sign(&pair_message(&server.id(), &c1b.id(), "LAB-1"));
        r.pair(&server, &c1b.id(), &c1b.public_hex(), "LAB-1", &sig, "10.0.0.5", "t2", Proof::default()).unwrap();
        let removed = r.approve(&c1b.id()).unwrap();
        assert_eq!(removed.len(), 1);
        assert!(r.get(&c1.id()).is_none());

        assert!(r.reject(&c1b.id()));
        assert_eq!(r.get(&c1b.id()).unwrap().status, ClientStatus::Rejected);
        assert!(r.remove(&c1b.id()).is_some());
    }

    #[test]
    fn the_code_is_born_only_after_both_have_chosen() {
        let (server, c) = (Identity::generate(), Identity::generate());
        let mut r = ClientRegistry::in_memory();
        let sig = c.sign(&pair_message(&server.id(), &c.id(), "BANCO-1"));
        let mut ask = |commit: &str, nonce: Option<&str>| r.pair(&server, &c.id(), &c.public_hex(), "BANCO-1", &sig, "10.0.0.5", "t", Proof { commit: Some(commit), nonce });
        let mine = c.pair_nonce(&server.id(), 0);
        let h = pair_commit(&mine);
        let PairOutcome::Known(a) = ask(&h, None).unwrap() else { panic!("ancora niente da mostrare") };
        assert!(a.code.is_empty() && !a.nonce.is_empty());
        assert_eq!(ask(&h, Some("un altro numero")), Err(PairError::BadSignature));
        let PairOutcome::New(b) = ask(&h, Some(&mine)).unwrap() else { panic!() };
        assert_eq!(b.code, pairing_code_v2(&server.public(), &c.public(), &mine, &a.nonce));
        // Ripetuta: lo stesso codice, senza chiedere di nuovo.
        assert!(matches!(ask(&h, Some(&mine)).unwrap(), PairOutcome::Known(k) if k.code == b.code));
        // Chi continua a cambiare numero per avere il codice che vuole si ferma subito.
        let tries: Vec<_> = (1..5).map(|n| ask(&pair_commit(&c.pair_nonce(&server.id(), n)), None).is_ok()).collect();
        assert_eq!(tries, [true, true, false, false]);
    }

    #[test]
    fn two_pcs_with_the_same_name_stay_apart() {
        let server = Identity::generate();
        let mut r = ClientRegistry::in_memory();
        let add = |r: &mut ClientRegistry, ip: &str| {
            let c = Identity::generate();
            let sig = c.sign(&pair_message(&server.id(), &c.id(), "BANCO-1"));
            r.pair(&server, &c.id(), &c.public_hex(), "BANCO-1", &sig, ip, "t", Proof::default()).unwrap();
            c.id()
        };
        let one = add(&mut r, "10.0.0.5");
        r.approve(&one).unwrap();
        r.touch(&one, "10.0.0.5", "t1");
        let two = add(&mut r, "10.0.0.6");
        assert!(r.list().iter().find(|c| c.id == two).unwrap().twin.as_ref().unwrap().alive);
        assert_eq!(r.approve(&two), Some(vec![]));
        assert_eq!((r.get(&one).unwrap().name.as_str(), r.get(&two).unwrap().name.as_str()), ("BANCO-1", "BANCO-1 2"));
        // Lo stesso PC reinstallato torna con lo stesso indirizzo: prende il suo posto.
        let again = add(&mut r, "10.0.0.5");
        assert_eq!(r.approve(&again).unwrap().len(), 1);
        assert!(r.get(&one).is_none());
    }

    #[test]
    fn known_servers() {
        let d = tempfile::tempdir().unwrap();
        let mut k = KnownServers::load(d.path());
        assert!(k.default_server().is_none());
        let s = KnownServer { id: "ABCD-EFGH-JKMN-PQRS".into(), public_key: "00".into(), name: "PC-STAMPA".into(), last_addr: "192.168.1.20:7340".into(), last_seen: "t".into(), secure: false, plain_until: 0, to_check: String::new() };
        k.upsert(s.clone());
        assert_eq!(k.default_server().unwrap().id, s.id);
        k.upsert(KnownServer { last_addr: "192.168.1.33:7340".into(), public_key: "ff".into(), ..s.clone() });
        assert_eq!(k.servers.len(), 1);
        assert_eq!(k.servers[0].public_key, "00", "la chiave fissata non cambia");
        k.save().unwrap();
        let k = KnownServers::load(d.path());
        assert_eq!(k.find("pc-stampa").unwrap().last_addr, "192.168.1.33:7340");
        assert_eq!(k.find("192.168.1.33").unwrap().id, s.id);
        assert_eq!(k.find("abcd").unwrap().id, s.id);
        assert!(k.find("altro").is_none());
    }
}
