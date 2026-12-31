//! Pagina «Server»: impostazioni, avvisi ad altri programmi, backup e riavvio.

use super::*;

/// Solo dal server stesso (GUI di questo PC), mai da un client abbinato.
pub(super) fn admin_only(addr: &SocketAddr, who: &Option<axum::Extension<AuthClient>>) -> Result<(), ApiErr> {
    if who.is_some() || !addr.ip().is_loopback() {
        return Err(api_err(StatusCode::FORBIDDEN, lanusb_core::tr!("si cambia solo dal server", "can only be changed on the server")));
    }
    Ok(())
}

fn human_uptime(d: Duration) -> String {
    let m = d.as_secs() / 60;
    let (days, h, m) = (m / 1440, (m / 60) % 24, m % 60);
    if days > 0 {
        lanusb_core::tr!(format!("{days} g {h} h"), format!("{days} d {h} h"))
    } else if h > 0 {
        format!("{h} h {m} min")
    } else if m == 0 {
        lanusb_core::tr!("meno di un minuto", "less than a minute").to_string()
    } else {
        format!("{m} min")
    }
}

impl Server {
    pub(super) fn backup_manifest(&self, parts: &[String]) -> crate::server_admin::Manifest {
        crate::server_admin::Manifest {
            format: 1,
            server: self.cfg.name.clone(),
            id: self.identity.id(),
            version: lanusb_core::update::Version::current().to_string(),
            created: crate::logfile::local_now()[..16].to_string(),
            parts: parts.to_vec(),
        }
    }

    /// Comincia il pacchetto dei log (vedi [`crate::logpack`]).
    pub fn start_log_pack(self: &Arc<Self>, by: &str, by_uploads: bool, send: bool) -> Result<String, String> {
        let known = self.clients().into_iter().filter(|c| c.status == lanusb_core::identity::ClientStatus::Approved)
            // Questo stesso PC come client: i suoi log sono già quelli del server.
            .filter(|c| !c.name.eq_ignore_ascii_case(&self.cfg.name))
            .map(|c| (c.name, c.last_seen)).collect();
        self.logs.start(&self.cfg.name, crate::logpack::Ask { by, by_uploads, send, known }, crate::logpack::collect_here(self.cfg.gather_facts), &self.events)
    }

    pub fn log_packs(&self) -> &Arc<crate::logpack::LogPacks> {
        &self.logs
    }

    /// Invio automatico dei log (ogni giorno o settimana, se scelto).
    pub(super) fn spawn_auto_logs(self: &Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) {
        let s = self.clone();
        tokio::spawn(async move {
            // Il tempo ai client di ricollegarsi dopo l'accensione.
            tokio::time::sleep(Duration::from_secs(600)).await;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let now = unix_now().max(0) as u64;
                if s.logs.auto_due(now) {
                    if let Ok(id) = s.start_log_pack(&s.cfg.name, false, true) {
                        // Non riuscito (es. senza internet): si riprova fra un'ora.
                        if s.logs.finished(&id).await {
                            s.logs.auto_done(now);
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    /// Backup automatico (ogni giorno o settimana, se scelto).
    pub(super) fn spawn_auto_backup(self: &Arc<Self>, stop: Arc<std::sync::atomic::AtomicBool>) {
        let s = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(120)).await;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let s2 = s.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let all: Vec<String> = crate::server_admin::PARTS.iter().map(|(p, _)| p.to_string()).collect();
                    crate::server_admin::auto_backup_due(&s2.cfg.data_dir, || s2.backup_manifest(&all))
                })
                .await;
                s.post.tidy();
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }
}

pub(super) async fn admin_get(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    let st = crate::server_admin::ServerSettings::load(&s.cfg.data_dir);
    let cfg = crate::config::InstallConfig::load();
    let clients = {
        let a = s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = std::time::Instant::now();
        a.tokens.values().filter(|t| t.expires > now).map(|t| t.client_id.as_str()).collect::<std::collections::HashSet<_>>().len()
    };
    let ts = tokio::task::spawn_blocking(crate::server_admin::tailscale_ip).await.ok().flatten();
    let program = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.display().to_string())).unwrap_or_default();
    Ok(Json(serde_json::json!({
        "name": st.name,
        "running_name": s.cfg.name,
        "host": crate::client::default_client_name(),
        "addresses": crate::discovery::local_addresses().iter().map(ToString::to_string).collect::<Vec<_>>(),
        "id": s.identity.id(),
        "version": lanusb_core::update::Version::current().to_string(),
        "uptime": human_uptime(s.started.elapsed()),
        "clients": clients,
        "also_client": cfg.role.as_ref().is_some_and(|r| r.client()),
        "supervised": crate::supervise::is_worker(),
        "restart_pending": st.needs_restart(&s.settings),
        "clients_manage": st.clients_manage,
        "virtual_screen": cfg!(windows).then_some(st.virtual_screen),
        "hooks": st.hooks,
        "ports": { "control": st.ports.control, "tunnel": st.ports.tunnel, "internet": st.ports.internet, "discovery": st.ports.discovery, "portal": st.ports.portal, "usbip": lanusb_core::USBIP_PORT },
        "listen": st.listen,
        "services": st.services,
        "vpn": { "tailscale": { "active": ts.is_some(), "ip": ts }, "networks": cfg.vpn_networks },
        "proxy": { "share": s.internet.share_internal(), "upstream": st.upstream, "upstream_addr": st.upstream_addr },
        "dirs": { "program": program, "data": s.cfg.data_dir.display().to_string(), "logs": crate::logfile::Kind::Service.dir().display().to_string() },
        "logs": { "days": st.log_days, "max_mb": crate::logfile::MAX_FILE >> 20, "level": st.log_level },
        "backup": { "auto": st.auto_backup, "keep": crate::server_admin::KEEP_BACKUPS, "last": st.last_backup },
    })))
}

#[derive(serde::Deserialize)]
pub(super) struct AdminPut {
    #[serde(flatten)]
    settings: crate::server_admin::ServerSettings,
    /// Solo gli avvisi: il resto delle impostazioni non cambia.
    #[serde(default)]
    only_hooks: bool,
    vpn_networks: Option<Vec<String>>,
    share_internet: Option<bool>,
}

pub(super) async fn admin_put(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<AdminPut>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    let bad = |e: String| api_err(StatusCode::BAD_REQUEST, e);
    let old = crate::server_admin::ServerSettings::load(&s.cfg.data_dir);
    let mut new = if r.only_hooks { crate::server_admin::ServerSettings { hooks: r.settings.hooks, ..old.clone() } } else { crate::server_admin::ServerSettings { hooks: old.hooks.clone(), ..r.settings } };
    new.name = new.name.trim().to_string();
    new.last_backup = old.last_backup.clone();
    new.validate().map_err(bad)?;
    let mut cfg = crate::config::InstallConfig::load();
    let mut vpn_changed = false;
    if let Some(v) = r.vpn_networks {
        let v: Vec<String> = v.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        if let Some(n) = v.iter().find(|n| !lanusb_core::system_changes::valid_network(n)) {
            return Err(bad(lanusb_core::tr!(format!("rete VPN non valida: {n}"), format!("invalid VPN network: {n}"))));
        }
        if v != cfg.vpn_networks {
            cfg.vpn_networks = v;
            vpn_changed = true;
        }
    }
    let ise = |e: std::io::Error| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    new.save(&s.cfg.data_dir).map_err(ise)?;
    if vpn_changed && cfg.role.is_some() {
        cfg.save().map_err(ise)?;
    }
    if let Some(on) = r.share_internet {
        if on != s.internet.share_internal() {
            s.internet.set_share_internal(on).map_err(ise)?;
        }
    }
    crate::logfile::set_max_age_days(new.log_days);
    // Firewall subito (il servizio gira come amministratore).
    if vpn_changed || new.net_ports() != old.net_ports() {
        tokio::task::spawn_blocking(|| {
            for l in crate::server_admin::apply_firewall() {
                tracing::info!("firewall: {l}");
            }
        });
    }
    tracing::info!("impostazioni del server salvate");
    // Schermo virtuale: il servizio ha i permessi per spegnere il dispositivo.
    // Se non riesce, l'agente lo toglie comunque dal desktop.
    let mut warning = None;
    if cfg!(windows) && new.virtual_screen != old.virtual_screen {
        let on = new.virtual_screen;
        let r = tokio::task::spawn_blocking(move || lanusb_core::system_changes::set_virtual_display(&lanusb_core::system_changes::RealSys, on).map_err(|e| e.to_string())).await.unwrap_or_else(|e| Err(e.to_string()));
        tracing::info!("schermo virtuale {}: {r:?}", if on { "riattivato" } else { "disattivato" });
        warning = r.err().map(|e| lanusb_core::tr!(format!("Schermo virtuale: Windows non ha accettato il cambio ({e})"), format!("Virtual screen: Windows did not accept the change ({e})")));
    }
    Ok(Json(serde_json::json!({ "restart": new.needs_restart(&s.settings), "supervised": crate::supervise::is_worker(), "warning": warning })))
}

/// Prova di un avviso prima di salvarlo.
pub(super) async fn admin_hook_test(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(h): Json<crate::hooks::Hook>) -> Result<StatusCode, ApiErr> {
    admin_only(&addr, &who)?;
    crate::hooks::test(&h, &s.cfg.name).await.map(|()| StatusCode::NO_CONTENT).map_err(|e| api_err(StatusCode::BAD_GATEWAY, e))
}

#[derive(serde::Deserialize)]
pub(super) struct BackupReq {
    include: Vec<String>,
    password: Option<String>,
}

pub(super) async fn admin_backup(State(s): State<Arc<Server>>, ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>, Json(r): Json<BackupReq>) -> Result<axum::response::Response, ApiErr> {
    admin_only(&addr, &who)?;
    let parts: Vec<String> = r.include.into_iter().filter(|p| crate::server_admin::PARTS.iter().any(|(k, _)| k == p)).collect();
    if parts.is_empty() {
        return Err(api_err(StatusCode::BAD_REQUEST, lanusb_core::tr!("scegli cosa salvare", "choose what to save")));
    }
    let manifest = s.backup_manifest(&parts);
    let dir = s.cfg.data_dir.clone();
    let data = tokio::task::spawn_blocking(move || crate::server_admin::make_backup(&dir, &parts, r.password.as_deref(), manifest))
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    tracing::info!("backup delle impostazioni del server creato ({} KB)", data.len() / 1024);
    Ok(([(axum::http::header::CONTENT_TYPE, "application/octet-stream"), (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"lanusb.lanusb-backup\"")], data).into_response())
}

pub(super) async fn admin_restore(
    State(s): State<Arc<Server>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    who: Option<axum::Extension<AuthClient>>,
    Query(q): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    let dir = s.cfg.data_dir.clone();
    let pw = q.get("password").cloned();
    let parts = tokio::task::spawn_blocking(move || crate::server_admin::restore(&dir, &body, pw.as_deref()))
        .await
        .map_err(|e| api_err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| api_err(StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    let restarting = schedule_restart();
    Ok(Json(serde_json::json!({ "parts": parts, "restart": restarting })))
}

/// Riavvio del servizio: il processo esce e il supervisore lo rilancia
/// con le impostazioni nuove. Falso se non c'è un supervisore (prove).
fn schedule_restart() -> bool {
    if !crate::supervise::is_worker() {
        return false;
    }
    tracing::info!("riavvio del servizio chiesto dalle impostazioni del server");
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(600)).await;
        std::process::exit(0);
    });
    true
}

/// «Ferma il server» dall'icona: il supervisore non lo riapre. Riparte
/// aprendo LanUSB o alla prossima accensione.
pub(super) async fn admin_stop(ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    // systemd e launchd lo riaprirebbero comunque: lì si usa il loro comando.
    if !crate::supervise::is_worker() || !cfg!(windows) {
        return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("questo server non si può fermare da qui", "this server cannot be stopped from here")));
    }
    tracing::info!("arresto del servizio chiesto dall'icona di LanUSB");
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(600)).await;
        std::process::exit(crate::supervise::STOP_CODE);
    });
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(super) async fn admin_restart(ConnectInfo(addr): ConnectInfo<SocketAddr>, who: Option<axum::Extension<AuthClient>>) -> Result<Json<serde_json::Value>, ApiErr> {
    admin_only(&addr, &who)?;
    if !schedule_restart() {
        return Err(api_err(StatusCode::CONFLICT, lanusb_core::tr!("questo server non è il servizio di sistema: chiudilo e riavvialo a mano", "this server is not the system service: close and restart it by hand")));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}
