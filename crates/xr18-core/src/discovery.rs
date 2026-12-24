//! Finds mixers by asking the whole local network "who are you?".

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use serde::Serialize;
use tokio::net::UdpSocket;
use tokio::time::{Instant, timeout_at};

use crate::MIXER_PORT;
use crate::osc::Message;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MixerInfo {
    /// Where the reply really came from, not what the mixer claims.
    pub ip: Ipv4Addr,
    pub name: String,
    pub model: String,
    pub firmware: String,
}

impl MixerInfo {
    /// Reads an `/xinfo` reply: ip, name, model, firmware.
    pub fn from_reply(message: &Message, from: SocketAddr) -> Option<Self> {
        let IpAddr::V4(ip) = from.ip() else { return None };
        if message.address != "/xinfo" {
            return None;
        }
        let field = |i| message.text(i).map(|t| t.chars().take(64).collect::<String>());
        Some(Self { ip, name: field(1)?, model: field(2)?, firmware: field(3)? })
    }
}

/// Listens for `window` and returns every mixer that answered, sorted by address.
pub async fn discover(window: Duration) -> std::io::Result<Vec<MixerInfo>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.set_broadcast(true)?;
    let hello = Message::query("/xinfo").encode();
    let targets = broadcast_targets();

    let end = Instant::now() + window;
    let mut found = BTreeMap::new();
    let mut buffer = [0_u8; 1024];
    // Ask twice, because either packet could be lost.
    for round_end in [Instant::now() + window / 2, end] {
        for target in &targets {
            // An interface that cannot broadcast must not stop the others.
            let _ = socket.send_to(&hello, SocketAddrV4::new(*target, MIXER_PORT)).await;
        }
        while let Ok(received) = timeout_at(round_end, socket.recv_from(&mut buffer)).await {
            // Windows reports unreachable hosts as receive errors. Keep listening.
            let Ok((len, from)) = received else { continue };
            if let Some(info) =
                Message::decode(&buffer[..len]).ok().and_then(|m| MixerInfo::from_reply(&m, from))
            {
                found.insert(info.ip, info);
            }
        }
    }
    Ok(found.into_values().collect())
}

/// Each network's own broadcast address as well as the global one, since with
/// Wi-Fi and Ethernet both up the global one leaves through only one of them.
fn broadcast_targets() -> Vec<Ipv4Addr> {
    let mut targets = vec![Ipv4Addr::BROADCAST];
    for interface in if_addrs::get_if_addrs().unwrap_or_default() {
        if let if_addrs::IfAddr::V4(v4) = interface.addr
            && !v4.ip.is_loopback()
            && let Some(broadcast) = v4.broadcast
        {
            targets.push(broadcast);
        }
    }
    targets.sort_unstable();
    targets.dedup();
    targets
}
