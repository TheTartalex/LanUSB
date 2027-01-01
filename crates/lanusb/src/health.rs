//! Il servizio di questo PC risponde? Lo chiede chi installa: se la versione
//! nuova non risponde si rimette quella di prima.

use lanusb_core::update::Version;
use std::path::Path;
use std::time::{Duration, Instant};

/// Cosa si è visto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Risponde, con questa versione.
    Up(Version),
    Silent,
    /// Qui non c'è niente da chiedere (server tenuto spento, nessun ruolo).
    Unknown,
}

pub async fn look(data_dir: &Path) -> Seen {
    let c = crate::config::InstallConfig::load();
    let Some(role) = c.role.clone() else { return Seen::Unknown };
    if role.server() {
        if !c.starts_server() {
            return Seen::Unknown;
        }
        return server(crate::server_admin::local_control_port()).await;
    }
    match crate::follow::ask(data_dir, false, false).await.ok().and_then(|s| Version::parse(&s.own)) {
        Some(v) => Seen::Up(v),
        None => Seen::Silent,
    }
}

async fn server(port: u16) -> Seen {
    let ask = async {
        let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build()?;
        let t = http.get(format!("http://127.0.0.1:{port}/api/v1/hello?nonce=installazione")).send().await?.error_for_status()?.text().await?;
        anyhow::Ok(serde_json::from_str::<serde_json::Value>(&t)?["version"].as_str().and_then(Version::parse))
    };
    match ask.await {
        Ok(Some(v)) => Seen::Up(v),
        _ => Seen::Silent,
    }
}

/// Aspetta al massimo `limit` che risponda la versione `want` (o una
/// qualunque, con None).
pub async fn wait(data_dir: &Path, want: Option<Version>, limit: Duration) -> Seen {
    let end = Instant::now() + limit;
    loop {
        let s = look(data_dir).await;
        let good = match s {
            Seen::Up(v) => want.is_none_or(|w| w == v),
            Seen::Unknown => true,
            Seen::Silent => false,
        };
        if good || Instant::now() >= end {
            return s;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_server_is_recognised_by_its_answer() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let app = axum::Router::new().route("/api/v1/hello", axum::routing::get(|| async { r#"{"version":"0.5.1"}"# }));
        let t = tokio::spawn(async move { axum::serve(l, app).await });
        assert_eq!(server(port).await, Seen::Up(Version(0, 5, 1)));
        t.abort();
        let _ = t.await;
        assert_eq!(server(port).await, Seen::Silent);
    }
}
