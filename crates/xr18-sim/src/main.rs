//! Runs the pretend mixer on the real port, so any X AIR app can connect to it.

use std::net::Ipv4Addr;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let sim = xr18_sim::Sim::start(Ipv4Addr::UNSPECIFIED, xr18_core::MIXER_PORT).await?;
    println!("Pretend XR18 listening on UDP port {}. Ctrl+C stops it.", sim.port());
    tokio::signal::ctrl_c().await
}
