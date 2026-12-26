//! The connection, tested against the pretend mixer over real UDP.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;
use xr18_core::osc::{Message, Value};
use xr18_core::session::{Event, Link, SendEnd, Session, SessionError, Stage};
use xr18_sim::Sim;

const FADER: &str = "/ch/01/mix/fader";

struct Client {
    session: Session,
    events: Receiver<Event>,
    seen: HashMap<String, Value>,
}

impl Client {
    async fn to(sim: &Sim) -> Self {
        Self::at(sim.port()).await
    }

    async fn at(port: u16) -> Self {
        let (session, events) = Session::connect(Ipv4Addr::LOCALHOST, port).await.unwrap();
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

type Drops = Arc<Mutex<Box<dyn FnMut(&Message) -> bool + Send>>>;

/// Stands between a client and the mixer, and loses the packets that a test picks.
async fn losing(sim: &Sim, drops: impl FnMut(&Message) -> bool + Send + 'static) -> u16 {
    let drops: Drops = Arc::new(Mutex::new(Box::new(drops)));
    let front = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let back = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    back.connect((Ipv4Addr::LOCALHOST, sim.port())).await.unwrap();
    let port = front.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut there, mut here) = (vec![0; 65_536], vec![0; 65_536]);
        let mut client = None;
        let passes = |packet: &[u8]| !(drops.lock().unwrap())(&Message::decode(packet).unwrap());
        loop {
            tokio::select! {
                Ok((len, from)) = front.recv_from(&mut there) => {
                    client = Some(from);
                    if passes(&there[..len]) {
                        let _ = back.send(&there[..len]).await;
                    }
                }
                Ok(len) = back.recv(&mut here) => {
                    if let Some(client) = client {
                        let _ = front.send_to(&here[..len], client).await;
                    }
                }
            }
        }
    });
    port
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

/// The mixer then holds a value of our own, from the middle of the move.
#[tokio::test]
async fn a_lost_end_of_a_move_is_sent_again() {
    let sim = sim().await;
    let mut unmutes = 0;
    let port = losing(&sim, move |m| {
        let is_last = (m.address == "/ch/01/mix/on" && m.value() == Some(&Value::Int(1)))
            || (m.address == FADER && m.value() == Some(&Value::Float(0.0)));
        unmutes += usize::from(is_last);
        is_last && unmutes <= 2
    })
    .await;
    let mut client = Client::at(port).await;
    client.synced().await;
    client.session.set("/ch/01/mix/on", Value::Int(0)).unwrap();
    client.idle(Duration::from_millis(80)).await;
    client.session.set("/ch/01/mix/on", Value::Int(1)).unwrap();
    for position in [0.6, 0.45, 0.3, 0.15, 0.0] {
        client.session.set(FADER, Value::Float(position)).unwrap();
        client.idle(Duration::from_millis(16)).await;
    }
    client.idle(Duration::from_millis(1_500)).await;
    assert_eq!(sim.get("/ch/01/mix/on"), Some(Value::Int(1)));
    assert_eq!(sim.get(FADER), Some(Value::Float(0.0)));
}

#[tokio::test]
async fn a_snapshot_is_never_saved_under_the_last_songs_name() {
    let sim = sim().await;
    let mut lost = 0;
    let port = losing(&sim, move |m| {
        lost += usize::from(m.address == "/-snap/name" && !m.args.is_empty());
        m.address == "/-snap/name" && !m.args.is_empty() && lost == 1
    })
    .await;
    let mut client = Client::at(port).await;
    client.synced().await;
    client.session.set("/-snap/name", Value::Text("New Song".into())).unwrap();
    client.session.set("/-snap/save", Value::Int(20)).unwrap();
    client.param("/-snap/20/name", Value::Text("New Song".into())).await;
    assert_eq!(sim.get("/-snap/20/name"), Some(Value::Text("New Song".into())));
}

/// Loading right after saving must not load first.
#[tokio::test]
async fn a_save_goes_out_before_the_load_after_it() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    client.session.set(FADER, Value::Float(0.11)).unwrap();
    client.session.set("/-snap/name", Value::Text("New Song".into())).unwrap();
    client.session.set("/-snap/save", Value::Int(20)).unwrap();
    client.session.set("/-snap/load", Value::Int(4)).unwrap();
    client.idle(Duration::from_millis(600)).await;
    assert_ne!(sim.get(FADER), Some(Value::Float(0.11)));
    client.session.set("/-snap/load", Value::Int(20)).unwrap();
    client.idle(Duration::from_millis(600)).await;
    assert_eq!(sim.get(FADER), Some(Value::Float(0.11)));
}

#[tokio::test]
async fn a_stall_after_connecting_does_not_hide_the_inserts() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    sim.set_silent(true);
    client.idle(Duration::from_millis(1_500)).await;
    sim.set_silent(false);
    client.synced().await;
    assert!(client.seen.contains_key("/ch/01/insert/fxslot"));
}

/// It would ask everything two or three times, and slow the network further.
#[tokio::test]
async fn it_notices_that_a_fast_network_became_slow() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    sim.set_delay(300, 100);
    client.idle(Duration::from_millis(1_500)).await;
    let before = sim.received();
    client.session.resync().unwrap();
    client.idle(Duration::from_millis(50)).await;
    client.synced().await;
    let asked = sim.received() - before;
    assert!(asked < 1_100, "{asked} packets");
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

/// On the simulator. Whether a real mixer keeps the new name is on the hardware list.
#[tokio::test]
async fn renaming_a_snapshot_saves_and_loads_nothing() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    client.session.set(FADER, Value::Float(0.11)).unwrap();
    client.session.set("/-snap/04/name", Value::Text("Encore".into())).unwrap();
    client.idle(Duration::from_millis(400)).await;
    assert_eq!(sim.get("/-snap/04/name"), Some(Value::Text("Encore".into())));
    assert_eq!(sim.get("/-snap/index"), Some(Value::Int(2)));
    assert_eq!(client.seen["/-snap/index"], Value::Int(2));
    // Had it saved the present mix there, channel 2 would still be on after loading.
    client.session.set("/-snap/load", Value::Int(4)).unwrap();
    client.param("/-snap/index", Value::Int(4)).await;
    client.synced().await;
    assert_eq!(client.seen["/ch/02/mix/on"], Value::Int(0));
}

/// On the simulator. How a real mixer behaves here is on the hardware list.
#[tokio::test]
async fn another_effect_brings_its_own_settings() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let settings =
        |client: &Client| client.seen.iter().filter(|(a, _)| a.starts_with("/fx/1/par/")).count();
    client.seen.retain(|address, _| !address.starts_with("/fx/1/par/"));
    // From a sub octaver to a limiter. Moves meant for the old one go nowhere.
    client.session.set("/fx/1/type", Value::Int(38)).unwrap();
    client.session.set("/fx/1/par/03", Value::Float(0.3)).unwrap();
    client.idle(Duration::from_millis(900)).await;
    assert_eq!(settings(&client), 64);
    for n in 1..=64 {
        let address = format!("/fx/1/par/{n:02}");
        assert_eq!(client.seen.get(&address), sim.get(&address).as_ref(), "{address}");
    }
    // Stereo Link is a switch, although the interface sends a plain number.
    client.session.set("/fx/1/par/07", Value::Float(0.0)).unwrap();
    client.session.set("/fx/1/par/01", Value::Int(1)).unwrap();
    client.idle(Duration::from_millis(400)).await;
    assert_eq!(sim.get("/fx/1/par/07"), Some(Value::Int(0)));
    assert_eq!(sim.get("/fx/1/par/01"), Some(Value::Float(1.0)));
}

#[tokio::test]
async fn an_effect_changed_on_another_device_is_read_again() {
    let sim = sim().await;
    let (mut mine, theirs) = (Client::to(&sim).await, Client::to(&sim).await);
    mine.synced().await;
    mine.seen.clear();
    theirs.session.set("/fx/4/type", Value::Int(4)).unwrap();
    mine.idle(Duration::from_millis(900)).await;
    assert_eq!(mine.seen["/fx/4/type"], Value::Int(4));
    for n in 1..=64 {
        let address = format!("/fx/4/par/{n:02}");
        assert_eq!(mine.seen.get(&address), sim.get(&address).as_ref(), "{address}");
    }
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

const GAIN: &str = "/headamp/01/gain";
const MUTE: &str = "/ch/01/mix/on";

fn stage(must_arrive: bool, values: &[(&str, Value)]) -> Stage {
    let values = values.iter().map(|(a, v)| ((*a).to_owned(), v.clone())).collect();
    Stage { values, must_arrive }
}

/// Every fader, EQ gain and gate threshold of all channels: 96 values, each different
/// and none that the demo mixer already has.
fn many() -> Stage {
    let leaves = ["mix/fader", "eq/1/g", "eq/2/g", "eq/3/g", "eq/4/g", "gate/thr"];
    let values = (0..96).map(|i| {
        let address = format!("/ch/{:02}/{}", i / 6 + 1, leaves[i % 6]);
        (address, Value::Float(0.2013 + i as f32 / 200.0))
    });
    Stage { values: values.collect(), must_arrive: false }
}

fn all_arrived(sim: &Sim, stage: &Stage) -> bool {
    stage.values.iter().all(|(address, value)| sim.get(address).as_ref() == Some(value))
}

/// Collects events in the background, so that a test can wait for a report.
fn detached(client: Client) -> Session {
    let Client { session, mut events, .. } = client;
    tokio::spawn(async move { while events.recv().await.is_some() {} });
    session
}

#[tokio::test]
async fn a_file_arrives_even_when_a_fifth_of_packets_vanish() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    sim.set_drop_every(5);
    let first = stage(true, &[(MUTE, Value::Int(0))]);
    let report = session.send_stages(vec![first, many()]).await.unwrap();
    assert_eq!((report.end, report.confirmed, report.total), (SendEnd::Finished, 97, 97));
    assert_eq!(report.failed, Vec::<String>::new());
    assert!(all_arrived(&sim, &many()));
}

#[tokio::test]
async fn sending_is_reported_and_the_interface_learns_the_new_values() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    client.seen.clear();
    let started = std::time::Instant::now();
    let collect = async {
        while let Some(event) = client.events.recv().await {
            match event {
                Event::Params { values } => client.seen.extend(values),
                Event::Sending { done: 96, total: 96 } => return,
                _ => {}
            }
        }
    };
    let both = async { tokio::join!(client.session.send_stages(vec![many()]), collect) };
    let (report, ()) = timeout(Duration::from_secs(20), both).await.unwrap();
    println!("96 values took {:?}", started.elapsed());
    assert_eq!(report.unwrap().end, SendEnd::Finished);
    client.synced().await;
    for (address, value) in many().values {
        assert_eq!(client.seen.get(&address), Some(&value), "{address}");
    }
}

#[tokio::test]
async fn a_gain_does_not_rise_if_the_mute_before_it_never_arrived() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    let before = sim.get(GAIN);
    sim.refuse(MUTE);
    let stages =
        vec![stage(true, &[(MUTE, Value::Int(0))]), stage(false, &[(GAIN, Value::Float(0.9))])];
    let report = session.send_stages(stages).await.unwrap();
    assert_eq!(report.end, SendEnd::NotSafe);
    assert_eq!(report.failed, [MUTE]);
    assert_eq!(sim.get(GAIN), before);
}

#[tokio::test]
async fn one_refused_value_does_not_hold_up_the_others() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    sim.refuse("/ch/03/eq/1/g");
    let after = stage(false, &[(GAIN, Value::Float(0.4))]);
    let report = session.send_stages(vec![many(), after]).await.unwrap();
    assert_eq!((report.end, report.confirmed), (SendEnd::Finished, 96));
    assert_eq!(report.failed, ["/ch/03/eq/1/g"]);
    assert_eq!(sim.get(GAIN), Some(Value::Float(0.4)));
}

#[tokio::test]
async fn a_dropout_while_sending_drops_the_rest_for_good() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    let before = sim.get(GAIN);
    sim.set_silent(true);
    let stages =
        vec![stage(true, &[(MUTE, Value::Int(0))]), stage(false, &[(GAIN, Value::Float(0.9))])];
    let report = session.send_stages(stages).await.unwrap();
    assert_eq!((report.end, report.confirmed), (SendEnd::Lost, 0));

    sim.set_silent(false);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(sim.get(MUTE), Some(Value::Int(1)));
    assert_eq!(sim.get(GAIN), before);
}

#[tokio::test]
async fn a_control_moved_by_hand_wins_over_the_file() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    // The fader is in the last stage, so it is still to come when it is moved.
    let stages = vec![many(), stage(false, &[("/lr/mix/fader", Value::Float(0.75))])];
    let (report, ()) = tokio::join!(session.send_stages(stages), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        session.set("/lr/mix/fader", Value::Float(0.3)).unwrap();
    });
    let report = report.unwrap();
    assert_eq!((report.end, report.confirmed, report.total), (SendEnd::Finished, 96, 96));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(sim.get("/lr/mix/fader"), Some(Value::Float(0.3)));
}

#[tokio::test]
async fn sending_can_be_stopped_and_a_snapshot_stops_it_too() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let session = detached(client);
    let last = || stage(false, &[(GAIN, Value::Float(0.9))]);
    let before = sim.get(GAIN);

    let (report, ()) = tokio::join!(session.send_stages(vec![many(), last()]), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        // A second file, or saving a half-changed mix, has to wait.
        let second = session.send_stages(vec![last()]).await;
        assert!(matches!(second, Err(SessionError::Busy)));
        let save = session.set("/-snap/save", Value::Int(9));
        assert!(matches!(save, Err(SessionError::Busy)));
        session.stop_sending().unwrap();
    });
    assert_eq!(report.unwrap().end, SendEnd::Stopped);

    let (report, ()) = tokio::join!(session.send_stages(vec![many(), last()]), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        session.set("/-snap/load", Value::Int(3)).unwrap();
    });
    assert_eq!(report.unwrap().end, SendEnd::Stopped);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(sim.get("/-snap/index"), Some(Value::Int(3)));
    assert_eq!(sim.get(GAIN), before);
}

#[tokio::test]
async fn one_bad_value_means_nothing_is_sent() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let before = sim.get(FADER);
    for (address, value) in [
        ("/ch/01/eq/1/g", Value::Float(7.0)),
        ("/-action/initall", Value::Int(1)),
        ("/-snap/load", Value::Int(3)),
    ] {
        let first = stage(true, &[(FADER, Value::Float(0.1))]);
        let bad = stage(false, &[(address, value)]);
        assert!(client.session.send_stages(vec![first, bad]).await.is_err(), "{address}");
    }
    client.idle(Duration::from_millis(300)).await;
    assert_eq!(sim.get(FADER), before);
    // The way is free again afterwards.
    let report = client.session.send_stages(vec![]).await.unwrap();
    assert_eq!((report.end, report.total), (SendEnd::Finished, 0));
}

/// As the real one: `/ch/01/insert/fxslot` gets no answer, the line `/ch/01/insert` does.
#[tokio::test]
async fn an_insert_effect_is_told_and_taken_as_a_line() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    assert_eq!(client.seen["/ch/01/insert/fxslot"], Value::Int(1));
    // The switch beside it keeps its value, also if both change together.
    client.session.set("/ch/01/insert/fxslot", Value::Int(3)).unwrap();
    client.session.set("/ch/05/insert/on", Value::Int(1)).unwrap();
    client.session.set("/ch/05/insert/fxslot", Value::Int(4)).unwrap();
    client.idle(Duration::from_millis(600)).await;
    for (address, value) in [
        ("/ch/01/insert/on", 1),
        ("/ch/01/insert/fxslot", 3),
        ("/ch/05/insert/on", 1),
        ("/ch/05/insert/fxslot", 4),
    ] {
        assert_eq!(sim.get(address), Some(Value::Int(value)), "{address}");
    }
    let session = detached(client);
    let off = [("/ch/05/insert/on", Value::Int(0)), ("/ch/05/insert/fxslot", Value::Int(0))];
    let report = session.send_stages(vec![stage(false, &off)]).await.unwrap();
    assert_eq!((report.confirmed, report.failed.len()), (2, 0));
    assert_eq!(sim.get("/ch/05/insert/fxslot"), Some(Value::Int(0)));
}

#[tokio::test]
async fn a_mixer_that_knows_no_lines_is_read_one_by_one() {
    let sim = sim().await;
    sim.set_no_lines();
    let session = detached(Client::to(&sim).await);
    let read = async {
        while !session.state().await.unwrap().complete {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(Duration::from_secs(20), read).await.unwrap();
    let values = session.state().await.unwrap().values;
    let params = xr18_core::params::registry().iter();
    // Only the line tells these.
    for param in params.filter(|p| !p.address.ends_with("/insert/fxslot")) {
        let address = &param.address;
        assert_eq!(values.get(address), sim.get(address).as_ref(), "{address}");
    }
}

/// The names of snapshots are not read again, so a poor network is not asked for more than it has to be.
#[tokio::test]
async fn after_a_file_only_what_it_touched_is_read_again() {
    let sim = sim().await;
    let mut client = Client::to(&sim).await;
    client.synced().await;
    let before = sim.received();
    let session = detached(client);
    session.send_stages(vec![stage(false, &[(GAIN, Value::Float(0.4))])]).await.unwrap();
    while !session.state().await.unwrap().complete {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(sim.received() - before < 20, "{}", sim.received() - before);
}

#[tokio::test]
async fn the_quality_of_the_connection_is_reported() {
    let sim = sim().await;
    sim.set_delay(40, 0);
    let mut client = Client::to(&sim).await;
    let mut usual = None;
    client
        .until("health", |e| {
            if let Event::Health { health } = e {
                usual = health.usual;
            }
            usual.is_some()
        })
        .await;
    assert!(usual.is_some_and(|ms| (40..90).contains(&ms)), "{usual:?}");
}
