//! The connection, tested against the pretend mixer over real UDP.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;
use xr18_core::osc::Value;
use xr18_core::session::{Event, Link, Session, SessionError};
use xr18_sim::Sim;

const FADER: &str = "/ch/01/mix/fader";

struct Client {
    session: Session,
    events: Receiver<Event>,
    seen: HashMap<String, Value>,
}

impl Client {
    async fn to(sim: &Sim) -> Self {
        let (session, events) = Session::connect(Ipv4Addr::LOCALHOST, sim.port()).await.unwrap();
        Self { session, events, seen: HashMap::new() }
    }

    /// Waits for an event that satisfies `wanted`, noting values on the way.
    async fn until(&mut self, what: &str, mut wanted: impl FnMut(&Event) -> bool) {
        let search = async {
            loop {
                let event = self.events.recv().await.expect("session ended");
                if let Event::Params { values } = &event {
                    self.seen.extend(values.iter().cloned());
                }
                if wanted(&event) {
                    return;
                }
            }
        };
        timeout(Duration::from_secs(20), search)
            .await
            .unwrap_or_else(|_| panic!("never saw {what}"));
    }

    async fn synced(&mut self) {
        self.until("a full sync", |e| matches!(e, Event::Sync { done, total } if done == total))
            .await;
    }

    async fn param(&mut self, address: &str, value: Value) {
        let target = (address.to_owned(), value);
        self.until(address, |e| matches!(e, Event::Params { values } if values.contains(&target)))
            .await;
    }

    async fn idle(&mut self, time: Duration) {
        let _ = timeout(time, self.until("nothing", |_| false)).await;
    }
}

async fn sim() -> Sim {
    Sim::start(Ipv4Addr::LOCALHOST, 0).await.unwrap()
}

#[tokio::test]
async fn reads_the_whole_mixer() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    assert_eq!(client.session.info.model, "XR18");
    let started = std::time::Instant::now();
    client.synced().await;
    println!("full sync took {:?}", started.elapsed());
    assert_eq!(client.seen["/ch/01/config/name"], Value::Text("Beatbox".into()));
    for param in xr18_core::params::registry().iter() {
        assert_eq!(
            client.seen.get(&param.address),
            sim.get(&param.address).as_ref(),
            "{}",
            param.address
        );
    }
}

#[tokio::test]
async fn reads_everything_even_when_a_fifth_of_packets_vanish() {
    let sim = sim().await;
    sim.set_drop_every(5);
    let mut client = Client::to(&sim).await;
    client.synced().await;
    for param in xr18_core::params::registry().iter() {
        assert_eq!(
            client.seen.get(&param.address),
            sim.get(&param.address).as_ref(),
            "{}",
            param.address
        );
    }
}

#[tokio::test]
async fn a_lost_write_is_sent_again() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;

    // Lose everything, move the fader, then let packets through again.
    sim.set_drop_every(1);
    client.session.set(FADER, Value::Float(0.25)).unwrap();
    client.idle(Duration::from_millis(100)).await;
    assert_ne!(sim.get(FADER), Some(Value::Float(0.25)));
    sim.set_drop_every(0);
    client.idle(Duration::from_millis(1_200)).await;
    assert_eq!(sim.get(FADER), Some(Value::Float(0.25)));
}

#[tokio::test]
async fn a_fast_drag_ends_on_the_last_value_without_jitter() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    client.seen.clear();
    for step in 0..=200 {
        client.session.set(FADER, Value::Float(step as f32 / 200.0)).unwrap();
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    client.idle(Duration::from_millis(900)).await;
    assert_eq!(sim.get(FADER), Some(Value::Float(1.0)));
    // Nothing should have been echoed back at the interface.
    assert_eq!(client.seen.get(FADER), None);
}

#[tokio::test]
async fn changes_made_on_another_device_arrive() {
    let sim = sim().await;
    let mut ours = Client::to(&sim).await;
    let mut theirs = Client::to(&sim).await;
    ours.synced().await;
    theirs.synced().await;
    theirs.session.set("/ch/05/mix/on", Value::Int(0)).unwrap();
    ours.param("/ch/05/mix/on", Value::Int(0)).await;
}

#[tokio::test]
async fn recovers_from_a_dropout_without_replaying_old_moves() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let before = sim.get(FADER);

    sim.set_silent(true);
    client.session.set(FADER, Value::Float(0.11)).unwrap();
    client.until("the link dropping", |e| matches!(e, Event::Link { link: Link::Lost })).await;
    assert!(matches!(client.session.set(FADER, Value::Float(0.2)), Err(SessionError::Offline)));

    sim.set_silent(false);
    client.until("the link returning", |e| matches!(e, Event::Link { link: Link::Online })).await;
    client.synced().await;
    assert_eq!(sim.get(FADER), before);
    // The interface was showing 0.11 and must be told the truth.
    assert_eq!(client.seen.get(FADER), before.as_ref());
}

#[tokio::test]
async fn recalling_a_snapshot_updates_everything() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    client.session.set("/-snap/load", Value::Int(4)).unwrap();
    client.param("/-snap/index", Value::Int(4)).await;
    client.synced().await;
    assert_eq!(client.seen["/ch/02/mix/on"], Value::Int(0));
    assert_eq!(client.seen["/ch/01/mix/on"], Value::Int(1));
}

#[tokio::test]
async fn meters_keep_flowing_past_the_mixers_ten_second_limit() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.idle(Duration::from_secs(11)).await;
    for wanted in [1, 6] {
        client.until("meters", |e| matches!(e, Event::Meters { id, .. } if *id == wanted)).await;
    }
}

#[tokio::test]
async fn connecting_to_nothing_fails_clearly() {
    let result = Session::connect(Ipv4Addr::LOCALHOST, 9).await;
    assert!(matches!(result, Err(SessionError::NoAnswer(_))));
}
