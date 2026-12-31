//! Tunnel USB/IP cifrato: chi può passare e verso quale dispositivo.

use super::*;

impl Server {
    pub(super) fn locals(&self) -> std::collections::HashSet<String> {
        self.local_clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// Finisce quando il server si sta chiudendo.
    pub(super) async fn leaving(&self) {
        let _ = self.closing.subscribe().wait_for(|c| *c).await;
    }

    pub(crate) fn someone_asks(&self) {
        self.asking.notify_waiters();
    }

    /// Qualcuno tiene un dispositivo in prestito.
    pub(super) fn anyone_holding(&self) -> bool {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).devices.values().any(|e| e.arbiter.holder_client().is_some())
    }

    pub(super) fn tunnel_port(&self) -> Option<u16> {
        Some(self.tunnel_port.load(std::sync::atomic::Ordering::Relaxed)).filter(|p| *p != 0)
    }
}

/// Accetta i tunnel USB/IP cifrati delle postazioni abbinate.
pub async fn serve_tunnel(server: Arc<Server>, listener: tokio::net::TcpListener) {
    if let Ok(a) = listener.local_addr() {
        server.tunnel_port.store(a.port(), std::sync::atomic::Ordering::Relaxed);
        tracing::info!("tunnel USB/IP cifrato sulla porta {}", a.port());
    }
    crate::tunnel::serve(Arc::new(TunnelGate(server)), listener).await
}

struct TunnelGate(Arc<Server>);

impl TunnelGate {
    /// Nome della postazione, se è approvata e la firma è sua.
    pub(super) fn approved(&self, p: &crate::tunnel::ClientProof, hash: &[u8]) -> Result<String, String> {
        let s = &self.0;
        let a = s.auth.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let rec = a.registry.get(&p.id).filter(|r| r.status == ClientStatus::Approved).ok_or_else(|| lanusb_core::tr!("client non abbinato o non approvato", "client not paired or not approved").to_string())?;
        let key = identity::public_from_hex(&rec.public_key).ok_or(lanusb_core::tr!("chiave del client non valida", "invalid client key"))?;
        let msg = crate::tunnel::client_message(&s.identity.id(), &p.id, &p.session, &p.busid, hash);
        if !identity::verify(&key, &msg, &p.sig) {
            return Err(lanusb_core::tr!("firma del client non valida", "invalid client signature").into());
        }
        Ok(rec.name.clone())
    }
}

struct TunnelGuard {
    server: Arc<Server>,
    busid: String,
    id: u64,
}

impl Drop for TunnelGuard {
    fn drop(&mut self) {
        let mut g = self.server.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(v) = g.tunnels.get_mut(&self.busid) {
            v.retain(|t| t.id != self.id);
            if v.is_empty() {
                g.tunnels.remove(&self.busid);
            }
        }
    }
}

impl crate::tunnel::Gate for TunnelGate {
    fn identity(&self) -> &Identity {
        &self.0.identity
    }

    fn near(&self, peer: IpAddr) -> bool {
        self.0.near(peer)
    }

    fn clip(&self, p: &crate::tunnel::ClientProof, hash: &[u8], peer: IpAddr) -> Result<(Arc<crate::clip::hub::Hub>, String, String), String> {
        let s = &self.0;
        if let Some(n) = p.busid.strip_prefix(crate::tunnel::CLIP_LOCAL) {
            // Agente di questo PC (chi è qui può già comandare il server).
            if !peer.is_loopback() || n.is_empty() || n.len() > 64 {
                return Err(lanusb_core::tr!("solo da questo PC", "only from this PC").into());
            }
            return Ok((s.clip.clone(), String::new(), n.into()));
        }
        Ok((s.clip.clone(), p.id.clone(), self.approved(p, hash)?))
    }

    fn desk(&self, p: &crate::tunnel::ClientProof, hash: &[u8], peer: IpAddr) -> Result<(Arc<crate::desk::hub::Hub>, String, String), String> {
        let s = &self.0;
        if let Some(n) = p.busid.strip_prefix(crate::desk::BUSID_LOCAL) {
            if !peer.is_loopback() || n.is_empty() || n.len() > 64 {
                return Err(lanusb_core::tr!("solo da questo PC", "only from this PC").into());
            }
            return Ok((s.desk.clone(), String::new(), n.into()));
        }
        Ok((s.desk.clone(), p.id.clone(), self.approved(p, hash)?))
    }

    fn cast(&self, p: &crate::tunnel::ClientProof, hash: &[u8], peer: IpAddr) -> Result<(Arc<crate::cast::Hub>, String, String), String> {
        let s = &self.0;
        if let Some(n) = p.busid.strip_prefix(crate::cast::BUSID_LOCAL) {
            if !peer.is_loopback() || n.is_empty() || n.len() > 64 {
                return Err(lanusb_core::tr!("solo da questo PC", "only from this PC").into());
            }
            return Ok((s.cast.clone(), String::new(), n.into()));
        }
        Ok((s.cast.clone(), p.id.clone(), self.approved(p, hash)?))
    }

    fn admit(&self, p: &crate::tunnel::ClientProof, hash: &[u8], peer: IpAddr) -> Result<crate::tunnel::Admission, String> {
        let s = &self.0;
        // Chi è: postazione approvata, firma con la chiave dell'abbinamento.
        let name = self.approved(p, hash)?;
        // Cosa: il dispositivo deve essere suo in questo momento.
        let mut g = s.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let inner = &mut *g;
        let e = inner.devices.values().find(|e| e.info.busid == p.busid && e.online).ok_or_else(|| lanusb_core::tr!("dispositivo non collegato al server", "device not plugged into the server").to_string())?;
        if e.arbiter.holder_session() != Some(p.session) || e.arbiter.holder_client() != Some(name.as_str()) {
            return Err(lanusb_core::tr!(format!("{} non è assegnato a {name} in questo momento", e.info.description), format!("{} is not assigned to {name} right now", e.info.description)));
        }
        inner.client_ips.insert(name.clone(), peer);
        inner.next_tunnel += 1;
        let id = inner.next_tunnel;
        let stop = tokio_util::sync::CancellationToken::new();
        inner.tunnels.entry(p.busid.clone()).or_default().push(TunnelEntry { id, client: name, session: p.session, stop: stop.clone() });
        Ok(crate::tunnel::Admission {
            usbip: SocketAddr::from(([127, 0, 0, 1], USBIP_PORT)),
            stop,
            guard: Box::new(TunnelGuard { server: s.clone(), busid: p.busid.clone(), id }),
        })
    }
}
