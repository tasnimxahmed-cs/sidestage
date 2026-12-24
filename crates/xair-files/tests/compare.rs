//! What a file would change, and the warnings that go with it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use xair_files::compare::{Change, Listeners, Part, Warning, changes, part_of, warnings};
use xair_files::{Document, Value, layout};
use xr18_core::osc;
use xr18_core::session::Session;
use xr18_sim::Sim;

const SCENE: &[u8] = include_bytes!("samples/scene.scn");
const PRESET: &[u8] = include_bytes!("samples/channel.chn");

fn scene() -> Document {
    Document::parse(SCENE).unwrap()
}

/// The sample scene with some lines replaced.
fn scene_with(lines: &[&str]) -> Document {
    let mut text = String::from_utf8(SCENE.to_vec()).unwrap();
    for line in lines {
        let path = line.split(' ').next().unwrap();
        let old = text.lines().find(|l| l.split(' ').next() == Some(path)).unwrap().to_owned();
        text = text.replacen(&format!("{old}\n"), &format!("{line}\n"), 1);
    }
    Document::parse(text.as_bytes()).unwrap()
}

fn compared(before: &Document, after: &Document) -> (Vec<Change>, Vec<Warning>) {
    let read = |address: &str| before.get(address);
    let list = changes(after, "", read);
    let warnings = warnings(&list, read);
    (list, warnings)
}

fn heard_on(channels: &[usize], any_open: bool) -> Listeners {
    Listeners { channels: channels.to_vec(), any_open }
}

#[test]
fn a_file_equal_to_the_mixer_changes_nothing() {
    assert_eq!(compared(&scene(), &scene()), (vec![], vec![]));
}

#[test]
fn a_change_says_what_it_was_and_will_be() {
    let before = scene_with(&["/ch/02/mix ON  -6.0 ON +0"]);
    let after = scene_with(&["/ch/02/mix OFF  +3.0 ON +0"]);
    let (list, warnings) = compared(&before, &after);
    let summary: Vec<_> = list
        .iter()
        .map(|c| (c.part, &*c.address, c.before_text.as_deref().unwrap(), &*c.after_text))
        .collect();
    assert_eq!(
        summary,
        [
            (Part::Mutes, "/ch/02/mix/on", "ON", "OFF"),
            (Part::Faders, "/ch/02/mix/fader", "-6.0", "+3.0"),
        ]
    );
    assert!(warnings.is_empty());
}

#[test]
fn values_between_two_steps_are_not_a_change() {
    // Typed by hand. The mixer can only hold 990.9.
    let typed = scene_with(&["/ch/01/eq/2 PEQ 1k00 -1.00 2.0"]);
    let exact = scene_with(&["/ch/01/eq/2 PEQ 990.9 -1.00 2.0"]);
    assert_eq!(compared(&exact, &typed).0, vec![]);
    // The mixer's own numbers can be a hair off.
    let nearly = |address: &str| match exact.get(address) {
        Some(Value::Float(v)) => Some(Value::Float((v + 0.000_01).min(1.0))),
        other => other,
    };
    assert_eq!(changes(&exact, "", nearly), vec![]);
}

#[test]
fn only_a_rise_of_more_than_6_db_is_a_warning() {
    let before = scene_with(&["/headamp/03 +12.0 OFF"]);
    let rise = |gain: &str| compared(&before, &scene_with(&[&format!("/headamp/03 {gain} OFF")])).1;
    assert_eq!(rise("+0.0"), vec![]);
    assert_eq!(rise("+18.0"), vec![]);
    let expected =
        Warning::GainRises { input: 3, from: Some(12.0), to: 18.5, heard_on: heard_on(&[3], true) };
    assert_eq!(rise("+18.5"), [expected]);
}

/// One microphone can feed several channels, each with its own processing.
#[test]
fn a_warning_names_every_channel_that_hears_the_input() {
    let split = [
        "/ch/02/config \"\" 0 In01 U02",
        "/ch/03/config \"\" 0 In01 U03",
        "/ch/01/mix OFF   0.0 ON +0",
        "/ch/02/mix OFF   0.0 ON +0",
    ];
    let before = scene_with(&[&split[..], &["/headamp/01 +9.0 OFF"]].concat());
    let after = scene_with(&[&split[..], &["/headamp/01 +36.0 OFF"]].concat());
    let expected = Warning::GainRises {
        input: 1,
        from: Some(9.0),
        to: 36.0,
        heard_on: heard_on(&[1, 2, 3], true),
    };
    assert_eq!(compared(&before, &after).1, [expected]);
}

#[test]
fn listening_to_a_louder_input_is_a_warning_too() {
    let gains = ["/headamp/14 +0.0 OFF", "/headamp/16 +24.0 OFF"];
    let after = scene_with(&[&gains[..], &["/ch/14/config \"\" 0 In16 U14"]].concat());
    let expected =
        Warning::LouderInput { channel: 14, from_input: 14, to_input: 16, from: 0.0, to: 24.0 };
    assert_eq!(compared(&scene_with(&gains), &after).1, [expected]);
}

#[test]
fn turning_on_48_v_is_a_warning_and_turning_it_off_is_not() {
    let off = scene_with(&["/headamp/05 +0.0 OFF"]);
    let on = scene_with(&["/headamp/05 +0.0 ON"]);
    let expected = Warning::PhantomTurnsOn { input: 5, heard_on: heard_on(&[5], true) };
    assert_eq!(compared(&off, &on).1, [expected]);
    assert_eq!(compared(&on, &off).1, vec![]);
}

#[test]
fn a_gain_the_mixer_has_not_reported_is_a_warning() {
    let scene = scene();
    let read = |address: &str| scene.get(address).filter(|_| address != "/headamp/02/gain");
    let list = changes(&scene, "", read);
    assert_eq!(list.len(), 1);
    assert_eq!((&list[0].before, &list[0].before_text), (&None, &None));
    assert!(matches!(warnings(&list, read)[..], [Warning::GainRises { input: 2, from: None, .. }]));
}

#[test]
fn parts_left_out_cause_no_warnings() {
    let before = scene_with(&["/headamp/01 +0.0 OFF"]);
    let after = scene_with(&["/headamp/01 +40.0 ON", "/ch/01/mix ON  +3.0 ON +0"]);
    let read = |address: &str| before.get(address);
    let mut list = changes(&after, "", read);
    assert_eq!(warnings(&list, read).len(), 2);
    list.retain(|change| !matches!(change.part, Part::Gain | Part::Phantom));
    assert_eq!(list.len(), 1);
    assert_eq!(warnings(&list, read), vec![]);
}

#[test]
fn a_preset_only_touches_its_own_channel_and_never_the_gain() {
    let preset = Document::parse(PRESET).unwrap();
    let scene = scene();
    let read = |address: &str| scene.get(address);
    let list = changes(&preset, "/ch/04", read);
    assert!(list.len() > 10);
    assert!(list.iter().all(|c| c.address.starts_with("/ch/04/") && c.before.is_some()));
    assert!(!list.iter().any(|c| matches!(c.part, Part::Gain | Part::Faders | Part::Sends)));
    assert_eq!(warnings(&list, read), vec![]);
}

#[test]
fn settings_of_another_effect_are_not_compared() {
    let line = "/fx/4 DIMC OFF";
    assert!(SCENE.windows(line.len()).any(|w| w == line.as_bytes()));
    let scene = scene();
    // Slot 4 holds something else on the mixer.
    let read = |address: &str| match address {
        "/fx/4/type" => Some(Value::Int(0)),
        _ => scene.get(address),
    };
    let list = changes(&scene, "", read);
    // The type, and all seven settings of the effect in the file.
    assert_eq!(list.len(), 8);
    assert!(list.iter().all(|c| c.part == Part::Effects));
    assert!(list[1..].iter().all(|c| c.before.is_none()));
}

#[test]
fn every_parameter_belongs_to_the_right_part() {
    for (address, part) in [
        ("/ch/01/config/name", Part::Names),
        ("/lr/config/color", Part::Names),
        ("/ch/01/config/insrc", Part::Routing),
        ("/rtn/aux/preamp/rtntrim", Part::Gain),
        ("/ch/01/preamp/hpf", Part::LowCut),
        ("/ch/01/gate/filter/f", Part::Gate),
        ("/lr/dyn/thr", Part::Compressor),
        ("/bus/1/geq/1k25", Part::Eq),
        ("/lr/mix/fader", Part::Faders),
        ("/dca/1/fader", Part::Faders),
        ("/dca/1/on", Part::Mutes),
        ("/config/mute/1", Part::Mutes),
        ("/ch/01/mix/01/pan", Part::Sends),
        ("/bus/1/grp/dca", Part::Groups),
        ("/bus/1/insert/on", Part::Effects),
        ("/routing/usb/01/src", Part::Routing),
        ("/ch/01/automix/weight", Part::Settings),
        ("/config/chlink/1-2", Part::Settings),
    ] {
        assert_eq!(part_of(address), part, "{address}");
    }
    let mut count: HashMap<Part, usize> = HashMap::new();
    for field in layout::scene().nodes.iter().flat_map(|node| &node.fields) {
        *count.entry(part_of(&field.address)).or_default() += 1;
    }
    // 16 channels, 5 returns, 6 buses, 4 FX sends, main and 4 DCAs.
    assert_eq!(count[&Part::Names], 2 * 36);
    assert_eq!(count[&Part::Gain], 24 + 21);
    assert_eq!(count[&Part::Phantom], 16);
    assert_eq!(count[&Part::Mutes], 36 + 4);
    assert_eq!(count[&Part::Groups], 2 * 31);
    assert_eq!(count.len(), 14);
}

/// The whole way: a mixer over the network, its state, and a file.
#[tokio::test]
async fn a_scene_is_compared_with_a_live_mixer() {
    let sim = Sim::start(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let (session, mut events) = Session::connect(Ipv4Addr::LOCALHOST, sim.port()).await.unwrap();
    // The session waits for its events to be collected.
    tokio::spawn(async move { while events.recv().await.is_some() {} });
    assert!(!session.state().await.unwrap().complete);
    let state = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let state = session.state().await.unwrap();
            if state.complete {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();

    let read = |address: &str| {
        state.values.get(address).map(|value| match value.clone() {
            osc::Value::Float(v) => Value::Float(v),
            osc::Value::Int(v) => Value::Int(v),
            osc::Value::Text(v) => Value::Text(v),
        })
    };
    let on_the_mixer = Document::build(xair_files::Kind::Scene, read).unwrap();
    assert_eq!(changes(&on_the_mixer, "", read), vec![]);

    let list = changes(&scene(), "", read);
    assert!(list.len() > 100);
    assert!(list.iter().all(|c| c.before.is_some() || c.part == Part::Effects));
}
