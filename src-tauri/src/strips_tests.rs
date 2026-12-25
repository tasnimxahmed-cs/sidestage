#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicU32, Ordering};

use roster::Entry;
use xr18_core::osc;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("sidestage-strips-{}-{n}", std::process::id())))
    }

    fn copies(&self) -> usize {
        fs::read_dir(self.0.join(BACKUPS)).map_or(0, Iterator::count)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mixer() -> MixerState {
    MixerState { values: xr18_sim::opening_state(), complete: true }
}

fn set_gain(state: &mut MixerState, input: usize, db: f64) {
    let position = (db + 12.0) / 72.0;
    #[allow(clippy::cast_possible_truncation)]
    state.values.insert(format!("/headamp/{input:02}/gain"), osc::Value::Float(position as f32));
}

fn set(state: &mut MixerState, address: &str, value: i32) {
    assert!(state.values.insert(address.into(), osc::Value::Int(value)).is_some(), "{address}");
}

fn load(channel: u8, role: &str, mic: &str) -> Load {
    Load { channel, place: Place { person: "One".into(), role: role.into(), mic: mic.into() } }
}

/// A library with what is on channel 1 as `Solo` and channel 2 as `Bass`.
fn library(state: &MixerState) -> Roster {
    let mut roster = Roster::default();
    for edit in [
        Edit::AddMic { name: "Wireless".into() },
        Edit::AddMic { name: "Wired".into() },
        Edit::AddPerson { name: "One".into() },
        Edit::AddRole { person: "One".into(), name: "Solo".into() },
        Edit::AddRole { person: "One".into(), name: "Bass".into() },
    ] {
        roster.apply(edit, 1).unwrap();
    }
    save(&mut roster, &load(1, "Solo", "Wireless"), false, state, 2).unwrap();
    save(&mut roster, &load(2, "Bass", "Wireless"), false, state, 3).unwrap();
    roster
}

/// The same as the mixer after everything has arrived.
fn arrive(state: &mut MixerState, stages: Vec<Stage>) {
    state.values.extend(stages.into_iter().flat_map(|stage| stage.values));
}

#[test]
fn what_was_saved_comes_back_on_another_channel() {
    let mut state = mixer();
    set_gain(&mut state, 1, 6.0);
    let roster = library(&state);
    let loads = [load(5, "Solo", "Wireless")];
    let before = state.values.clone();
    let seen = check(&roster, &loads, &state).unwrap();
    assert!(!seen.channels[0].changes.is_empty());
    let sent = stages(&roster, &loads, &seen.seen, &state).unwrap();

    // Only the processing, the name and the gain of the input that channel 5 listens to.
    for (address, _) in sent.iter().flat_map(|stage| &stage.values) {
        let own = address.strip_prefix("/ch/05/");
        let known = own.is_some_and(|own| {
            ["config/name", "config/color", "preamp/", "gate/", "eq/", "dyn/"]
                .iter()
                .any(|start| own.starts_with(start))
                && !own.starts_with("preamp/rtn")
        });
        assert!(known || address == "/headamp/05/gain", "{address}");
    }
    arrive(&mut state, sent);
    let after = check(&roster, &loads, &state).unwrap();
    assert!(after.channels[0].changes.is_empty() && after.channels[0].kept);
    for leaf in ["mix/fader", "mix/on", "mix/01/level", "grp/dca", "config/insrc"] {
        let address = format!("/ch/05/{leaf}");
        assert_eq!(state.values.get(&address), before.get(&address), "{address}");
    }
}

#[test]
fn a_gain_goes_to_the_input_the_channel_listens_to() {
    let mut state = mixer();
    set_gain(&mut state, 1, 6.0);
    let roster = library(&state);
    set(&mut state, "/ch/05/config/insrc", 15);
    set_gain(&mut state, 16, 0.0);
    let gain = check(&roster, &[load(5, "Solo", "Wireless")], &state).unwrap();
    let gain = gain.channels[0].gain.clone().unwrap();
    assert_eq!((gain.input, gain.now, gain.target), (16, Some(0.0), 6.0));

    // From USB or a line input there is no microphone gain to set.
    for (address, value) in [("/ch/05/preamp/rtnsw", 1), ("/ch/05/config/insrc", 16)] {
        let mut state = state.clone();
        set(&mut state, address, value);
        let check = check(&roster, &[load(5, "Solo", "Wireless")], &state).unwrap();
        assert_eq!(check.channels[0].gain, None);
        assert!(check.channels[0].changes.iter().all(|c| !c.address.starts_with("/headamp")));
    }
}

#[test]
fn without_a_saved_gain_it_goes_all_the_way_down() {
    let mut state = mixer();
    set_gain(&mut state, 5, 30.0);
    let roster = library(&state);
    let check = check(&roster, &[load(5, "Solo", "Wired")], &state).unwrap();
    let gain = check.channels[0].gain.clone().unwrap();
    assert_eq!((gain.target, gain.saved, gain.elsewhere), (NO_GAIN_DB, None, None));
    let sent = stages(&roster, &[load(5, "Solo", "Wired")], &check.seen, &state).unwrap();
    // Down before anything else.
    assert!(sent[0].must_arrive && sent[0].values[0].0 == "/headamp/05/gain");
}

#[test]
fn a_gain_that_jumps_is_warned_about_and_must_have_been_seen() {
    let mut state = mixer();
    set_gain(&mut state, 1, 24.0);
    set_gain(&mut state, 5, 0.0);
    let roster = library(&state);
    let loads = [load(5, "Solo", "Wireless")];
    let check = check(&roster, &loads, &state).unwrap();
    assert!(matches!(check.warnings[..], [Warning::GainRises { input: 5, .. }]));
    assert!(matches!(stages(&roster, &loads, "", &state), Err(StripProblem::MixerChanged)));
    assert!(stages(&roster, &loads, &check.seen, &state).is_ok());
}

#[test]
fn two_channels_on_one_input_get_the_lower_gain_once() {
    let mut state = mixer();
    set_gain(&mut state, 1, 6.0);
    set_gain(&mut state, 2, 18.0);
    set_gain(&mut state, 7, -12.0);
    let roster = library(&state);
    set(&mut state, "/ch/08/config/insrc", 6);
    let loads = [load(7, "Bass", "Wireless"), load(8, "Solo", "Wireless")];
    let check = check(&roster, &loads, &state).unwrap();
    let targets: Vec<f64> =
        check.channels.iter().map(|c| c.gain.as_ref().unwrap().target).collect();
    assert_eq!(targets, [6.0, 6.0]);
    let sent = stages(&roster, &loads, &check.seen, &state).unwrap();
    let gains = sent.iter().flat_map(|s| &s.values).filter(|(a, _)| a.starts_with("/headamp"));
    assert_eq!(gains.count(), 1);
}

#[test]
fn it_says_when_the_channel_has_something_that_is_not_saved() {
    let mut state = mixer();
    set_gain(&mut state, 1, 6.0);
    let roster = library(&state);
    let kept = |state: &MixerState| {
        check(&roster, &[load(1, "Bass", "Wireless")], state).unwrap().channels[0].kept
    };
    assert!(kept(&state));
    let mut other = state.clone();
    other.values.insert("/ch/01/config/name".into(), osc::Value::Text("Other".into()));
    assert!(kept(&other));
    let mut other = state.clone();
    set_gain(&mut other, 1, 9.0);
    assert!(!kept(&other));
    let mut other = state.clone();
    other.values.insert("/ch/01/eq/2/g".into(), osc::Value::Float(0.123));
    assert!(!kept(&other));
}

#[test]
fn a_place_without_a_strip_cannot_be_loaded() {
    let state = mixer();
    let mut roster = library(&state);
    let edit = Edit::AddRole { person: "One".into(), name: "New".into() };
    roster.apply(edit, 4).unwrap();
    for load in [load(1, "New", "Wireless"), load(1, "Solo", ""), load(1, "", "Wireless")] {
        let check = check(&roster, std::slice::from_ref(&load), &state).unwrap();
        assert!(!check.channels[0].found && check.channels[0].changes.is_empty());
        let refused = stages(&roster, &[load], &check.seen, &state);
        assert!(matches!(refused, Err(StripProblem::NoStrip(..))));
    }
}

#[test]
fn the_library_is_saved_with_a_copy_a_day_and_before_anything_is_removed() {
    let folder = Folder::new();
    let library = Library::new(folder.0.clone());
    assert_eq!(library.read().unwrap(), Roster::default());
    let add = |name: &str| Edit::AddPerson { name: name.into() };
    library.edit(add("One"), 10).unwrap();
    library.edit(add("Two"), 11).unwrap();
    library.edit(add("Three"), 12).unwrap();
    assert_eq!(folder.copies(), 1);
    library.edit(add("Four"), DAY + 1).unwrap();
    assert_eq!(folder.copies(), 2);
    let entry = Entry::Person { person: "One".into() };
    library.edit(Edit::Remove { entry }, DAY + 2).unwrap();
    assert_eq!(folder.copies(), 3);
    assert_eq!(library.read().unwrap().people.len(), 3);
    // Refused, so nothing is written.
    assert!(library.edit(add("Two"), DAY * 5).is_err());
    assert_eq!(folder.copies(), 3);
}

#[test]
fn a_damaged_library_is_never_saved_over_but_can_be_replaced() {
    let folder = Folder::new();
    let library = Library::new(folder.0.clone());
    fs::create_dir_all(&folder.0).unwrap();
    fs::write(library.path(), b"{ half").unwrap();
    let edit = Edit::AddPerson { name: "One".into() };
    assert!(matches!(library.edit(edit, 10), Err(StripProblem::Damaged(..))));
    assert_eq!(fs::read(library.path()).unwrap(), b"{ half");
    library.replace(Roster::default(), 10).unwrap();
    assert!(library.read().is_ok());
    assert_eq!(folder.copies(), 1);
}

#[test]
fn dates_are_right() {
    assert_eq!(date(0), (1970, 1, 1));
    assert_eq!(date(951_782_400), (2000, 2, 29));
    assert_eq!(date(1_795_305_600), (2026, 11, 22));
    assert_eq!(date(1_798_761_599), (2026, 12, 31));
}
