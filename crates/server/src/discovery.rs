//! LAN game discovery (UDP).
//!
//! The client broadcasts `MAGIC + '?'` on `DISCOVERY_PORT`; every discoverable
//! server answers in unicast with `MAGIC + '!' + DiscoveryInfo`.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use factory_shared::protocol::{DISCOVERY_MAGIC, DISCOVERY_PORT};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveryInfo {
    pub name: String,
    pub port: u16,
    pub players: u32,
}

pub struct Responder {
    stop: Arc<AtomicBool>,
}

impl Responder {
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn start_responder<F>(ws_port: u16, info: F) -> Option<Responder>
where
    F: Fn() -> (String, u32) + Send + 'static,
{
    let sock = match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("LAN discovery unavailable (port {DISCOVERY_PORT}): {e}");
            return None;
        }
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(300)));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("factory-discovery".into())
        .spawn(move || {
            let mut buf = [0u8; 64];
            while !flag.load(Ordering::Relaxed) {
                let Ok((n, from)) = sock.recv_from(&mut buf) else {
                    continue;
                };
                if n >= 9 && &buf[..8] == DISCOVERY_MAGIC && buf[8] == b'?' {
                    let (name, players) = info();
                    let mut reply = DISCOVERY_MAGIC.to_vec();
                    reply.push(b'!');
                    reply.extend(
                        postcard::to_stdvec(&DiscoveryInfo { name, port: ws_port, players }).unwrap_or_default(),
                    );
                    let _ = sock.send_to(&reply, from);
                }
            }
        })
        .ok()?;
    Some(Responder { stop })
}

/// Sends a discovery query and collects answers for `wait`.
pub fn probe(wait: Duration) -> Vec<(SocketAddr, DiscoveryInfo)> {
    let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return vec![];
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(100)));
    let mut query = DISCOVERY_MAGIC.to_vec();
    query.push(b'?');
    let mut targets = vec![Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST];
    if let Some(ip) = local_ipv4() {
        let o = ip.octets();
        targets.push(Ipv4Addr::new(o[0], o[1], o[2], 255));
    }
    for t in &targets {
        let _ = sock.send_to(&query, (*t, DISCOVERY_PORT));
    }
    let deadline = std::time::Instant::now() + wait;
    let mut found: Vec<(SocketAddr, DiscoveryInfo)> = Vec::new();
    let mut buf = [0u8; 512];
    while std::time::Instant::now() < deadline {
        let Ok((n, from)) = sock.recv_from(&mut buf) else {
            continue;
        };
        if n > 9
            && &buf[..8] == DISCOVERY_MAGIC
            && buf[8] == b'!'
            && let Ok(info) = postcard::from_bytes::<DiscoveryInfo>(&buf[9..n])
        {
            let addr = SocketAddr::new(from.ip(), info.port);
            if !found.iter().any(|(a, _)| *a == addr) {
                found.push((addr, info));
            }
        }
    }
    found
}

/// Local (LAN) IPv4 address of this machine, found without sending any packet.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(10, 254, 254, 254), 1)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}
