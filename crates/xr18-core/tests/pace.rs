//! How long things take on a good and on a poor network. The numbers are printed, the limits are generous.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use xr18_core::osc::Value;
use xr18_core::params::registry;
use xr18_core::session::{SendEnd, Session, Stage};
use xr18_sim::Sim;

async fn complete(session: &Session) -> Duration {
    let started = Instant::now();
    while !session.state().await.unwrap().complete {
        assert!(started.elapsed() < Duration::from_secs(90), "never finished reading");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    started.elapsed()
}

/// What a show's scenes did on the real mixer: 147 ordinary values and the 23 insert effects.
fn like_a_scene() -> Vec<Stage> {
    let ordinary = registry().iter().filter(|p| {
        p.address.ends_with("/g")
            || p.address.ends_with("/gate/thr")
            || p.address.contains("/mix/0")
    });
    let mut values: Vec<(String, Value)> = ordinary
        .filter(|p| !p.address.ends_with("/tap") && !p.address.ends_with("/grpon"))
        .take(147)
        .map(|p| (p.address.clone(), Value::Float(0.8)))
        .collect();
    let inserts = registry().iter().filter(|p| p.address.ends_with("/insert/fxslot"));
    values.extend(inserts.map(|p| (p.address.clone(), Value::Int(3))));
    assert_eq!(values.len(), 170);
    vec![Stage { values, must_arrive: false }]
}

async fn measure(name: &str, delay: u32, jitter: u32, drop_every: u32) -> (Duration, Duration) {
    let sim = Sim::start(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let (session, mut events) = Session::connect(Ipv4Addr::LOCALHOST, sim.port()).await.unwrap();
    tokio::spawn(async move { while events.recv().await.is_some() {} });
    sim.set_delay(delay, jitter);
    sim.set_drop_every(drop_every);
    let read = complete(&session).await;
    let started = Instant::now();
    let report = session.send_stages(like_a_scene()).await.unwrap();
    let sent = started.elapsed();
    let again = complete(&session).await;
    let failed = report.failed.len();
    println!("{name}: read {read:.1?}, sent {sent:.1?} ({failed} failed), read again {again:.1?}");
    assert_eq!((report.end, failed), (SendEnd::Finished, 0));
    (read, sent + again)
}

#[tokio::test]
async fn a_cable() {
    let (read, sent) = measure("cable", 1, 1, 0).await;
    assert!(read < Duration::from_secs(4) && sent < Duration::from_secs(3));
}

#[tokio::test]
async fn a_slow_access_point() {
    let (read, sent) = measure("slow Wi-Fi", 60, 60, 30).await;
    assert!(read < Duration::from_secs(12) && sent < Duration::from_secs(8));
}

#[tokio::test]
async fn a_very_poor_access_point() {
    let (read, sent) = measure("very poor Wi-Fi", 200, 200, 15).await;
    assert!(read < Duration::from_secs(30) && sent < Duration::from_secs(20));
}
