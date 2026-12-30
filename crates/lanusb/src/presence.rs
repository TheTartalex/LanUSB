//! C'è qualcuno ai PC? Se nessuno tocca mouse o tastiera da qualche minuto,
//! né sul server né sui client, le stampanti si interrogano molto più di rado.
//!
//! L'agente di ogni PC dice ai suoi server solo «fermo» o «in uso»: quando
//! cambia, e ogni due minuti per conferma. Nient'altro lascia il PC.

use crate::client::ApiClient;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Dopo quanto un PC è «fermo».
pub const AWAY: Duration = Duration::from_secs(4 * 60);
/// Ogni quanto si interroga una stampante con qualcuno ai PC, e senza nessuno.
pub const PACE: Duration = Duration::from_secs(60);
pub const SLOW: Duration = Duration::from_secs(5 * 60);
/// Un PC che non si fa sentire da tanto è spento o in sospensione.
const GONE: Duration = Duration::from_secs(300);

#[derive(Default)]
struct Pc {
    /// Ultima volta che si è fatto sentire.
    heard: Option<Instant>,
    /// Detto dall'agente, e quando. `None`: versione che non lo dice.
    away: Option<(Instant, bool)>,
}

/// Quello che il server sa dei PC.
pub struct Presence {
    started: Instant,
    pcs: Mutex<HashMap<String, Pc>>,
}

impl Default for Presence {
    fn default() -> Self {
        Self { started: Instant::now(), pcs: Mutex::default() }
    }
}

impl Presence {
    fn pc<T>(&self, name: &str, f: impl FnOnce(&mut Pc) -> T) -> T {
        let mut g = self.pcs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        g.retain(|_, p| p.heard.is_some_and(|t| t.elapsed() < Duration::from_secs(3600)));
        f(g.entry(name.trim().to_lowercase()).or_default())
    }

    /// Un PC è acceso, con l'agente in funzione.
    pub fn heard(&self, name: &str) {
        self.pc(name, |p| p.heard = Some(Instant::now()));
    }

    /// Un PC dice se è fermo.
    pub fn tell(&self, name: &str, away: bool) {
        self.pc(name, |p| {
            p.heard = Some(Instant::now());
            p.away = Some((Instant::now(), away));
        });
    }

    /// Nessuno ai PC accesi. Nel dubbio (versione vecchia, server appena
    /// avviato) si fa conto che qualcuno ci sia.
    pub fn nobody(&self) -> bool {
        self.nobody_at(Instant::now())
    }

    fn nobody_at(&self, now: Instant) -> bool {
        let old = |t: Instant| now.saturating_duration_since(t) >= GONE;
        let g = self.pcs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        now.saturating_duration_since(self.started) >= AWAY && g.values().filter(|p| p.heard.is_some_and(|t| !old(t))).all(|p| p.away.is_some_and(|(t, a)| a && !old(t)))
    }
}

/// Dice ai server se questo PC è fermo (nell'agente, sessione dell'utente).
/// `serve`: il server è anche su questo PC.
pub async fn run(name: String, serve: bool) {
    const LOCAL: &str = "";
    let mut apis: HashMap<String, ApiClient> = HashMap::new();
    let mut retry: HashMap<String, Instant> = HashMap::new();
    let (mut last, mut sent) = (None, Instant::now());
    loop {
        let away = tokio::task::spawn_blocking(idle).await.ok().flatten().is_some_and(|t| t >= AWAY);
        let changed = last != Some(away);
        if changed || sent.elapsed() >= Duration::from_secs(120) {
            (last, sent) = (Some(away), Instant::now());
            let mut to: Vec<String> = crate::net::Connector::system().known().servers.into_iter().map(|k| k.id).collect();
            if serve {
                to.push(LOCAL.into());
            }
            apis.retain(|id, _| to.contains(id));
            for id in to {
                if !apis.contains_key(&id) {
                    if retry.get(&id).is_some_and(|t| t.elapsed() < Duration::from_secs(50)) {
                        continue;
                    }
                    let api = if id == LOCAL { ApiClient::new("127.0.0.1") } else { crate::net::Connector::system().connect(Some(&id)).await };
                    match api {
                        Ok(a) => {
                            apis.insert(id.clone(), a);
                        }
                        Err(_) => {
                            retry.insert(id, Instant::now());
                            continue;
                        }
                    }
                }
                if apis[&id].put_presence(&name, away).await.is_err() {
                    apis.remove(&id);
                }
            }
        }
        // Su Linux la domanda può costare un programma: meno spesso.
        tokio::time::sleep(Duration::from_secs(if cfg!(target_os = "linux") { 10 } else { 3 })).await;
    }
}

/// Da quanto nessuno tocca mouse o tastiera di questa sessione. `None`: non si sa.
#[cfg(windows)]
pub fn idle() -> Option<Duration> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: struttura nostra con la sua dimensione.
    let (ok, now) = unsafe { (GetLastInputInfo(&mut li), GetTickCount()) };
    (ok != 0).then(|| Duration::from_millis(now.wrapping_sub(li.dwTime).into()))
}

#[cfg(target_os = "macos")]
pub fn idle() -> Option<Duration> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
    }
    // SAFETY: nessun puntatore; 0 = sessione dell'utente, !0 = qualunque evento.
    let s = unsafe { CGEventSourceSecondsSinceLastEventType(0, !0) };
    Duration::try_from_secs_f64(s).ok()
}

#[cfg(target_os = "linux")]
pub fn idle() -> Option<Duration> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // Con Wayland lo sa solo l'ambiente grafico (GNOME).
        let o = std::process::Command::new("busctl")
            .args(["--user", "--timeout=2", "call", "org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core", "org.gnome.Mutter.IdleMonitor", "GetIdletime"])
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        return String::from_utf8_lossy(&o.stdout).trim().strip_prefix("t ")?.parse().ok().map(Duration::from_millis);
    }
    use x11rb::connection::Connection as _;
    use x11rb::protocol::screensaver::ConnectionExt as _;
    let (c, n) = x11rb::connect(None).ok()?;
    let root = c.setup().roots.get(n)?.root;
    let r = c.screensaver_query_info(root).ok()?.reply().ok()?;
    Some(Duration::from_millis(r.ms_since_user_input.into()))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn idle() -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Su un vero schermo: `DISPLAY=:77 cargo test idle_on_this_pc -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn idle_on_this_pc() {
        let a = idle().expect("fermo da quanto?");
        std::thread::sleep(Duration::from_secs(3));
        let b = idle().unwrap();
        println!("{a:?} → {b:?}");
        assert!(b >= a + Duration::from_secs(2));
    }

    #[test]
    fn slow_only_when_every_pc_is_still() {
        let p = Presence::default();
        let (now, later) = (Instant::now(), Instant::now() + AWAY);
        assert!(!p.nobody_at(now), "server appena avviato");
        assert!(p.nobody_at(later), "nessun PC acceso");
        // I PC si fanno sentire adesso: si guarda poco dopo, con il server già avviato da un po'.
        let p = Presence { started: now.checked_sub(AWAY).unwrap_or(now), ..Presence::default() };
        let soon = now + AWAY.min(Duration::from_secs(30));
        let started = p.started + AWAY <= soon;
        p.tell("BANCO-1", true);
        p.tell("RECEPTION", true);
        assert_eq!(p.nobody_at(soon), started);
        p.tell("reception ", false);
        assert!(!p.nobody_at(soon), "un PC in uso basta");
        p.tell("RECEPTION", true);
        assert_eq!(p.nobody_at(soon), started);
        p.heard("VECCHIO");
        assert!(!p.nobody_at(soon), "una versione che non lo dice conta come in uso");
        assert!(p.nobody_at(now + GONE + AWAY), "PC spenti: non contano");
    }
}
