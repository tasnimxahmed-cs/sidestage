#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use roster::Edit;
use xr18_core::osc;

use super::*;
use crate::strips::{Load, save};

fn place(person: &str, role: &str, mic: &str) -> Place {
    Place { person: person.into(), role: role.into(), mic: mic.into() }
}

fn put(state: &mut MixerState, address: &str, value: osc::Value) {
    assert!(state.values.insert(address.into(), value).is_some(), "{address}");
}

fn set_gain(state: &mut MixerState, input: usize, db: f64) {
    #[allow(clippy::cast_possible_truncation)]
    let position = ((db + 12.0) / 72.0) as f32;
    put(state, &format!("/headamp/{input:02}/gain"), osc::Value::Float(position));
}

fn set_name(state: &mut MixerState, channel: usize, name: &str) {
    put(state, &format!("/ch/{channel:02}/config/name"), osc::Value::Text(name.into()));
}

/// Changes this many settings of a channel.
fn tweak(state: &mut MixerState, channel: usize, settings: usize) {
    for (band, leaf) in (1..=4).flat_map(|band| [(band, "g"), (band, "f")]).take(settings) {
        put(state, &format!("/ch/{channel:02}/eq/{band}/{leaf}"), osc::Value::Float(0.123));
    }
}

/// Two people. One's Solo and Loud differ only in gain, and their Bass has other settings.
/// Two's Bass has the same settings as One's.
fn songs() -> (Roster, MixerState) {
    let mut state = MixerState { values: xr18_sim::opening_state(), complete: true };
    let mut roster = Roster::default();
    let mut edit = |edit| roster.apply(edit, 1).unwrap();
    edit(Edit::AddMic { name: "Wireless".into() });
    edit(Edit::AddMic { name: "Wired".into() });
    for person in ["One", "Two"] {
        edit(Edit::AddPerson { name: person.into() });
        for role in ["Solo", "Loud", "Bass"] {
            edit(Edit::AddRole { person: person.into(), name: role.into() });
        }
    }
    let mut keep = |person, role, name, gain, settings| {
        let mut channel = state.clone();
        set_name(&mut channel, 1, name);
        set_gain(&mut channel, 1, gain);
        tweak(&mut channel, 1, settings);
        let load = Load { channel: 1, place: place(person, role, "Wireless") };
        save(&mut roster, &load, false, &channel, 2).unwrap();
        channel
    };
    keep("One", "Loud", "SOLO 1", 24.0, 0);
    keep("One", "Bass", "BASS 1", 12.0, 8);
    keep("Two", "Bass", "BASS 2", 18.0, 8);
    let solo = keep("One", "Solo", "SOLO 1", 6.0, 0);
    state = solo;
    (roster, state)
}

/// Who is found on channel 1 if this was there before.
fn found(roster: &mut Roster, before: Place, state: &MixerState) -> Place {
    roster.lineup[0] = before;
    lineup(roster, &[1], state).unwrap().remove(0)
}

#[test]
fn the_role_of_the_song_is_picked_whoever_was_there() {
    let (mut roster, state) = songs();
    for before in [Place::default(), place("One", "Bass", "Wireless"), place("Two", "Bass", "")] {
        assert_eq!(found(&mut roster, before, &state), place("One", "Solo", "Wireless"));
    }
}

#[test]
fn only_the_gain_tells_some_roles_apart_and_without_it_nothing_is_guessed() {
    let (mut roster, mut state) = songs();
    set_gain(&mut state, 1, 24.0);
    let solo = place("One", "Solo", "Wireless");
    assert_eq!(found(&mut roster, solo.clone(), &state).role, "Loud");
    set_gain(&mut state, 1, 10.0);
    // It can still be what it was.
    assert_eq!(found(&mut roster, solo.clone(), &state), solo);
    let open = found(&mut roster, place("One", "Bass", "Wireless"), &state);
    assert_eq!(open, place("One", "", "Wireless"));
}

#[test]
fn the_same_strip_for_two_people_is_told_apart_by_name_then_by_who_was_there() {
    let (mut roster, mut state) = songs();
    tweak(&mut state, 1, 8);
    set_name(&mut state, 1, "BASS 2");
    let one = place("One", "Solo", "Wireless");
    assert_eq!(found(&mut roster, one.clone(), &state).person, "Two");
    set_name(&mut state, 1, "Another");
    assert_eq!(found(&mut roster, one, &state), place("One", "Bass", "Wireless"));
    // A stranger with the settings of two people.
    set_gain(&mut state, 1, 0.0);
    assert_eq!(found(&mut roster, Place::default(), &state), Place::default());
}

#[test]
fn a_microphone_in_someones_hand_stays() {
    let (mut roster, state) = songs();
    // The song has the gain for the wireless one, so comparing then shows what is wrong.
    let wired = place("One", "Bass", "Wired");
    assert_eq!(found(&mut roster, wired, &state), place("One", "Solo", "Wired"));
}

#[test]
fn a_few_settings_changed_for_one_song_are_still_the_same_strip() {
    let (mut roster, mut state) = songs();
    set_name(&mut state, 1, "Another");
    tweak(&mut state, 1, NEARLY);
    let before = place("One", "Bass", "Wireless");
    assert_eq!(found(&mut roster, before.clone(), &state).role, "Solo");
    assert_eq!(found(&mut roster, Place::default(), &state), Place::default());
    let (_, mut state) = songs();
    set_name(&mut state, 1, "Another");
    tweak(&mut state, 1, NEARLY + 1);
    assert_eq!(found(&mut roster, before, &state).role, "");
}

#[test]
fn other_channels_are_left_alone() {
    let (mut roster, state) = songs();
    roster.lineup[4] = place("Two", "Bass", "Wired");
    let after = lineup(&roster, &[1], &state).unwrap();
    assert_eq!(after[4], roster.lineup[4]);
    // Nobody's strip is there.
    assert_eq!(lineup(&roster, &[5], &state).unwrap()[4], place("Two", "", "Wired"));
}
