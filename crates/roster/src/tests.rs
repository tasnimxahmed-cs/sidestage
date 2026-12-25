#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

const SAMPLE: &[u8] = include_bytes!("../../xair-files/tests/samples/channel.chn");

fn strip(name: &str) -> Document {
    let text = String::from_utf8(SAMPLE.to_vec()).unwrap().replace("Beatbox", name);
    Document::parse(text.as_bytes()).unwrap()
}

fn place(role: &str, mic: &str) -> Place {
    Place { person: "Singer 1".into(), role: role.into(), mic: mic.into() }
}

fn roster() -> Roster {
    let mut roster = Roster::default();
    for edit in [
        Edit::AddMic { name: "Wireless".into() },
        Edit::AddMic { name: "Wired".into() },
        Edit::AddPerson { name: "Singer 1".into() },
        Edit::AddRole { person: "Singer 1".into(), name: "Solo".into() },
        Edit::AddRole { person: "Singer 1".into(), name: "Bass".into() },
        Edit::Assign { channel: 3, place: place("Solo", "Wireless") },
    ] {
        roster.apply(edit, 1).unwrap();
    }
    roster
}

fn name_in(strip: &Strip) -> String {
    let Some(xair_files::Value::Text(name)) = strip.document().unwrap().get("/config/name") else {
        panic!("no name")
    };
    name
}

fn used(roster: &Roster, place: &Place) -> String {
    name_in(roster.role(place).unwrap().strip_for(&place.mic).unwrap())
}

#[test]
fn a_roster_survives_being_saved_and_read() {
    let mut roster = roster();
    roster.save(&place("Solo", "Wireless"), &strip("One"), Some(6.0), false, 2).unwrap();
    roster.save(&place("Solo", "Wired"), &strip("Two"), Some(42.0), true, 3).unwrap();
    assert_eq!(Roster::parse(&roster.to_bytes()).unwrap(), roster);
    assert_eq!(roster.strip_count(), 2);
}

#[test]
fn a_mic_uses_its_own_strip_and_the_others_share_one() {
    let mut roster = roster();
    roster.save(&place("Solo", "Wireless"), &strip("Shared"), Some(6.0), false, 2).unwrap();
    assert_eq!(used(&roster, &place("Solo", "Wired")), "Shared");
    roster.save(&place("Solo", "Wired"), &strip("Own"), Some(42.0), true, 3).unwrap();
    assert_eq!(used(&roster, &place("Solo", "Wired")), "Own");
    assert_eq!(used(&roster, &place("Solo", "Wireless")), "Shared");

    // Saved for every mic again: what is heard now is what comes back, and nothing is lost.
    roster.save(&place("Solo", "Wired"), &strip("New"), Some(42.0), false, 4).unwrap();
    assert_eq!(used(&roster, &place("Solo", "Wired")), "New");
    assert_eq!(used(&roster, &place("Solo", "Wireless")), "New");
    let kept = &roster.role(&place("Solo", "")).unwrap().strip.as_ref().unwrap().earlier;
    assert_eq!(kept.len(), 2);
}

#[test]
fn a_gain_belongs_to_a_role_and_a_mic() {
    let mut roster = roster();
    roster.save(&place("Bass", "Wireless"), &strip("Bass"), Some(18.0), false, 2).unwrap();
    let role = roster.role(&place("Bass", "")).unwrap();
    assert_eq!(role.gain_for("Wireless").unwrap().db, 18.0);
    assert_eq!(role.gain_for("Wired"), None);
    // Another role's is only a hint, and never for another mic.
    assert!(roster.role(&place("Solo", "")).unwrap().gains.is_empty());
    assert_eq!(roster.gain_elsewhere(&place("Solo", "Wireless")), Some(("Bass", 18.0)));
    assert_eq!(roster.gain_elsewhere(&place("Solo", "Wired")), None);
}

#[test]
fn saving_keeps_the_last_versions_and_any_can_come_back() {
    let mut roster = roster();
    let solo = place("Solo", "Wireless");
    for n in 1..=8 {
        roster.save(&solo, &strip(&format!("V{n}")), None, false, n).unwrap();
    }
    // The same again is not a new version.
    roster.save(&solo, &strip("V8"), None, false, 9).unwrap();
    let earlier = |roster: &Roster| -> Vec<u64> {
        let strip = roster.role(&solo).unwrap().strip.as_ref().unwrap();
        strip.earlier.iter().map(|version| version.saved).collect()
    };
    assert_eq!(earlier(&roster), [3, 4, 5, 6, 7]);
    roster.apply(Edit::Restore { place: solo.clone(), version: 1 }, 10).unwrap();
    assert_eq!(used(&roster, &solo), "V4");
    assert_eq!(earlier(&roster), [3, 5, 6, 7, 8]);
    assert!(roster.apply(Edit::Restore { place: solo.clone(), version: 5 }, 11).is_err());
}

#[test]
fn renaming_reaches_everything_that_uses_the_name() {
    let mut roster = roster();
    roster.save(&place("Solo", "Wireless"), &strip("One"), Some(6.0), true, 2).unwrap();
    for (entry, name) in [
        (Entry::Role { person: "Singer 1".into(), role: "Solo".into() }, "Lead"),
        (Entry::Person { person: "Singer 1".into() }, "Singer 2"),
        (Entry::Mic { mic: "Wireless".into() }, "Handheld"),
    ] {
        roster.apply(Edit::Rename { entry, name: name.into() }, 3).unwrap();
    }
    let new = Place { person: "Singer 2".into(), role: "Lead".into(), mic: "Handheld".into() };
    assert_eq!(roster.lineup[2], new);
    assert_eq!(used(&roster, &new), "One");
    assert_eq!(roster.role(&new).unwrap().gain_for("Handheld").unwrap().db, 6.0);
}

#[test]
fn removing_clears_the_lineup_and_nothing_else() {
    let mut roster = roster();
    let entry = Entry::Role { person: "Singer 1".into(), role: "Solo".into() };
    roster.apply(Edit::Remove { entry }, 2).unwrap();
    let left = Place { person: "Singer 1".into(), role: String::new(), mic: "Wireless".into() };
    assert_eq!(roster.lineup[2], left);
    assert_eq!(roster.people[0].roles.len(), 1);
}

#[test]
fn bad_edits_change_nothing() {
    let mut roster = roster();
    let before = roster.clone();
    let gain = |db| Edit::SetGain { place: place("Solo", "Wired"), db: Some(db) };
    for edit in [
        Edit::AddPerson { name: "singer 1".into() },
        Edit::AddPerson { name: "  ".into() },
        Edit::AddMic { name: "x".repeat(33) },
        Edit::AddRole { person: "Nobody".into(), name: "Solo".into() },
        Edit::Assign { channel: 0, place: Place::default() },
        Edit::Assign { channel: 17, place: Place::default() },
        gain(60.5),
        gain(-13.0),
        gain(f64::NAN),
        Edit::SetGain { place: place("Solo", "Other"), db: Some(1.0) },
        Edit::Rename { entry: Entry::Mic { mic: "Wired".into() }, name: "WIRELESS".into() },
    ] {
        assert!(roster.apply(edit.clone(), 2).is_err(), "{edit:?}");
        assert_eq!(roster, before);
    }
    assert!(roster.save(&place("", "Wired"), &strip("One"), None, false, 2).is_err());
}

#[test]
fn a_damaged_file_is_refused_with_a_reason() {
    let mut roster = roster();
    roster.save(&place("Solo", "Wireless"), &strip("One"), Some(6.0), false, 2).unwrap();
    let text = String::from_utf8(roster.to_bytes()).unwrap();
    let refuse = |text: &str| Roster::parse(text.as_bytes()).unwrap_err();
    assert!(matches!(refuse(&text[..text.len() / 2]), RosterError::NotStrips));
    assert!(matches!(refuse("{}"), RosterError::NotStrips));
    assert!(matches!(refuse(r#"{"version":2,"new":[]}"#), RosterError::TooNew));
    assert!(matches!(refuse(&text.replace("6.0", "99.0")), RosterError::BadGain));
    assert!(matches!(refuse(&text.replace("/eq/1 PEQ", "/eq/1 XYZ")), RosterError::BadStrip(..)));
    assert!(matches!(refuse(&text.replace("\"Bass\"", "\"Solo\"")), RosterError::Taken(_)));
}
