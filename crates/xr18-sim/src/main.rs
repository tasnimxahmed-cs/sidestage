//! Runs the pretend mixer on the real port, so any X AIR app can connect to it.

use std::net::Ipv4Addr;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let sim = xr18_sim::Sim::start(Ipv4Addr::UNSPECIFIED, xr18_core::MIXER_PORT).await?;
    // For trying the app on a poor network: how late answers are in ms, how uneven, and which packets are lost.
    let numbers: Vec<u32> = std::env::args().skip(1).filter_map(|n| n.parse().ok()).collect();
    if let [delay, jitter, drop_every] = numbers[..] {
        sim.set_delay(delay, jitter);
        sim.set_drop_every(drop_every);
    }
    println!("Pretend XR18 listening on UDP port {}. Ctrl+C stops it.", sim.port());
    tokio::signal::ctrl_c().await
}
