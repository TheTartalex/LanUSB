//! Prova della rete chiesta dal PC server. Verso se stesso non direbbe
//! niente: la fa un client scelto, con il suo agente, e i numeri tornano al
//! server man mano che arrivano.

use crate::client::ApiClient;
use crate::lan::{Link, Ping};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Un agente in ascolto rinnova la richiesta ogni 25 secondi.
const LISTENING: Duration = Duration::from_secs(80);
/// Una prova dura una decina di secondi: dopo tanto i numeri si buttano.
const KEEP: Duration = Duration::from_secs(600);

/// Quello che il client manda, un pezzo alla volta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "phase", content = "value", rename_all = "lowercase")]
pub enum Step {
    Started,
    Link(Link),
    Ping(Ping),
    Down(f64),
    Up(f64),
    Error(String),
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Run {
    pub client: String,
    pub started: bool,
    pub link: Option<Link>,
    pub ping: Option<Ping>,
    pub down: Option<f64>,
    pub up: Option<f64>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct NetTests {
    agents: Mutex<HashMap<String, Instant>>,
    runs: Mutex<HashMap<String, (Instant, Run)>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl NetTests {
    pub fn listening(&self, client: &str) {
        lock(&self.agents).insert(client.to_string(), Instant::now());
    }

    /// I client accesi che sanno fare la prova.
    pub fn ready(&self) -> Vec<String> {
        let mut g = lock(&self.agents);
        g.retain(|_, t| t.elapsed() < LISTENING);
        let mut v: Vec<String> = g.keys().cloned().collect();
        v.sort();
        v
    }

    pub fn start(&self, id: &str, client: &str) {
        let mut g = lock(&self.runs);
        g.retain(|_, (t, _)| t.elapsed() < KEEP);
        g.insert(id.to_string(), (Instant::now(), Run { client: client.into(), ..Default::default() }));
    }

    /// Un risultato: solo dal client a cui la prova è stata chiesta.
    pub fn put(&self, id: &str, from: &str, step: Step) -> bool {
        let mut g = lock(&self.runs);
        let Some((_, r)) = g.get_mut(id).filter(|(_, r)| r.client.eq_ignore_ascii_case(from)) else { return false };
        r.started = true;
        match step {
            Step::Started => {}
            Step::Link(l) => r.link = Some(l),
            Step::Ping(p) => r.ping = Some(p),
            Step::Down(v) => r.down = Some(v),
            Step::Up(v) => r.up = Some(v),
            Step::Error(e) => r.error = Some(e.chars().take(300).collect()),
        }
        true
    }

    pub fn get(&self, id: &str) -> Option<Run> {
        lock(&self.runs).get(id).map(|(_, r)| r.clone())
    }
}

/// Sul client: fa la prova e ne manda i risultati al server.
pub async fn run_here(api: &ApiClient, id: &str, client: &str) {
    // Due insieme si toglierebbero la banda a vicenda.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let r = async {
        api.nettest_put(id, client, &Step::Started).await?;
        api.nettest_put(id, client, &Step::Link(crate::lan::link_with(api.host()).await)).await?;
        api.nettest_put(id, client, &Step::Ping(crate::lan::ping(api, 60).await)).await?;
        api.nettest_put(id, client, &Step::Down(crate::lan::down(api, 3.0).await?)).await?;
        api.nettest_put(id, client, &Step::Up(crate::lan::up(api, 3.0).await?)).await
    };
    match r.await {
        Ok(()) => tracing::info!("prova della rete chiesta dal server: fatta"),
        Err(e) => {
            tracing::warn!("prova della rete chiesta dal server: {e:#}");
            let _ = api.nettest_put(id, client, &Step::Error(format!("{e:#}"))).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_chosen_client_answers() {
        let t = NetTests::default();
        t.listening("BANCO-1");
        assert_eq!(t.ready(), ["BANCO-1"]);
        t.start("a", "BANCO-1");
        assert!(!t.get("a").unwrap().started);
        assert!(!t.put("a", "RECEPTION", Step::Down(1.0)));
        assert!(!t.put("b", "BANCO-1", Step::Down(1.0)));
        let sent = serde_json::to_string(&Step::Down(940.0)).unwrap();
        assert_eq!(sent, r#"{"phase":"down","value":940.0}"#);
        assert!(t.put("a", "banco-1", serde_json::from_str(&sent).unwrap()));
        let r = t.get("a").unwrap();
        assert!(r.started && r.down == Some(940.0) && r.up.is_none());
    }
}
