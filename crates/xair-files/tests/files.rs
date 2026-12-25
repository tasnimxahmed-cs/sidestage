//! Whole files, and their agreement with the mixer's parameter list.
//!
//! `samples/scene.scn` was written by a real XR18. Only its names were replaced.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};

use xair_files::format::Format;
use xair_files::{
    BuildError, Document, EditError, FileError, Kind, LineProblem, Value, effects, layout,
};
use xr18_core::osc;
use xr18_core::params::{Tier, registry};

const SCENE: &[u8] = include_bytes!("samples/scene.scn");
const PRESET: &[u8] = include_bytes!("samples/channel.chn");

fn scene() -> Document {
    Document::parse(SCENE).unwrap()
}

/// The sample scene with one piece of text replaced.
fn altered(from: &str, to: &str) -> Vec<u8> {
    let text = std::str::from_utf8(SCENE).unwrap();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).into_bytes()
}

fn problem(bytes: &[u8]) -> String {
    Document::parse(bytes).unwrap_err().to_string()
}

fn to_osc(value: &Value) -> osc::Value {
    match value.clone() {
        Value::Float(v) => osc::Value::Float(v),
        Value::Int(v) => osc::Value::Int(v),
        Value::Text(v) => osc::Value::Text(v),
    }
}

fn from_osc(value: osc::Value) -> Value {
    match value {
        osc::Value::Float(v) => Value::Float(v),
        osc::Value::Int(v) => Value::Int(v),
        osc::Value::Text(v) => Value::Text(v),
    }
}

#[test]
fn unedited_files_keep_their_exact_bytes() {
    assert_eq!(scene().to_bytes(), SCENE);
    assert_eq!(Document::parse(PRESET).unwrap().to_bytes(), PRESET);

    let windows = String::from_utf8(SCENE.to_vec()).unwrap().replace('\n', "\r\n");
    assert_eq!(Document::parse(windows.as_bytes()).unwrap().to_bytes(), windows.as_bytes());
    let unfinished = SCENE.trim_ascii_end();
    assert_eq!(Document::parse(unfinished).unwrap().to_bytes(), unfinished);
}

#[test]
fn the_layout_matches_a_real_scene_line_for_line() {
    let text = std::str::from_utf8(SCENE).unwrap();
    let real: Vec<&str> = text.lines().map(|l| l.split(' ').next().unwrap()).collect();
    let ours: Vec<&str> = layout::scene().nodes.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(real.len(), 693);
    assert_eq!(ours, real);
    assert!(scene().missing_lines().is_empty());
}

#[test]
fn a_scene_rebuilt_from_its_values_is_identical() {
    let original = scene();
    let rebuilt = Document::build(Kind::Scene, |address| original.get(address)).unwrap();
    assert_eq!(
        String::from_utf8(rebuilt.to_bytes()).unwrap(),
        String::from_utf8(SCENE.to_vec()).unwrap()
    );
}

#[test]
fn the_mixer_accepts_every_value_in_a_scene() {
    let scene = scene();
    let values = scene.values();
    assert!(values.len() > 2_600, "{}", values.len());
    for (address, value) in values {
        assert_eq!(scene.get(address).as_ref(), Some(&value), "{address}");
        let sent = registry().check(address, to_osc(&value));
        assert_eq!(sent, Ok(to_osc(&value)), "{address}");
    }
}

#[test]
fn files_and_the_parameter_list_cover_the_same_ground() {
    let in_files: HashSet<&str> = layout::scene()
        .nodes
        .iter()
        .flat_map(|node| node.fields.iter().map(|field| field.address.as_str()))
        .collect();
    for address in &in_files {
        assert!(registry().get(address).is_some(), "{address} is not a mixer parameter");
    }
    for param in registry().iter().filter(|p| !p.address.starts_with("/-")) {
        assert!(in_files.contains(param.address.as_str()), "{} is not in files", param.address);
    }
    assert_eq!(registry().iter().filter(|p| p.tier == Tier::Files).count(), 968);
}

/// Tries the ends of every value's range, so that the two lists cannot disagree
/// about a type or a limit.
#[test]
fn every_limit_agrees_with_the_parameter_list() {
    for field in layout::scene().nodes.iter().flat_map(|node| &node.fields) {
        let highest = match field.format {
            Format::Number { .. } => Value::Float(1.0),
            Format::Choice(options) => Value::Int(options.len() as i32 - 1),
            Format::Whole { max } => Value::Int(max),
            Format::Groups => Value::Int(15),
            Format::Name { max_len } => Value::Text("x".repeat(max_len)),
            Format::EffectSetting(_) => continue,
        };
        let beyond = match &highest {
            Value::Float(_) => osc::Value::Float(1.1),
            Value::Int(v) => osc::Value::Int(v + 1),
            Value::Text(t) => osc::Value::Text(format!("{t}x")),
        };
        let address = &field.address;
        assert!(registry().check(address, to_osc(&highest)).is_ok(), "{address}");
        assert!(registry().check(address, beyond).is_err(), "{address}");
        let text = field.format.write(&highest).unwrap();
        assert_eq!(field.format.parse(text.trim_start()), Some(highest), "{address}: {text}");
    }
}

#[test]
fn the_mixers_state_can_be_written_to_a_file() {
    let state: HashMap<String, Value> =
        xr18_sim::opening_state().into_iter().map(|(a, v)| (a, from_osc(v))).collect();
    let built = Document::build(Kind::Scene, |address| state.get(address).cloned()).unwrap();
    let read = Document::parse(&built.to_bytes()).unwrap();
    assert!(read.missing_lines().is_empty());
    assert!(read.unread_effects().is_empty());
    for (address, value) in read.values() {
        match (&value, &state[address]) {
            // Rounded to the nearest step. The coarsest value has six.
            (Value::Float(a), Value::Float(b)) => assert!((a - b).abs() <= 0.1, "{address}"),
            (a, b) => assert_eq!(a, b, "{address}"),
        }
    }

    let missing = Document::build(Kind::Scene, |a| {
        (a != "/lr/mix/fader").then(|| state.get(a).cloned()).flatten()
    });
    assert_eq!(missing.unwrap_err(), BuildError::Missing("/lr/mix/fader".into()));
}

#[test]
fn editing_changes_one_value_and_nothing_else() {
    let mut scene = scene();
    scene.set("/ch/02/mix/fader", &Value::Float(0.75)).unwrap();
    scene.set("/ch/02/config/name", &Value::Text("New name".into())).unwrap();
    assert_eq!(scene.get("/ch/02/config/name"), Some(Value::Text("New name".into())));
    let (before, after) = (String::from_utf8_lossy(SCENE), scene.to_bytes());
    let after = String::from_utf8(after).unwrap();
    let changed: Vec<&str> = before
        .lines()
        .zip(after.lines())
        .filter_map(|(old, new)| (old != new).then_some(new))
        .collect();
    assert_eq!(changed.len(), 2);
    assert!(changed[0].starts_with("/ch/02/config \"New name\" "));
    assert!(changed[1].starts_with("/ch/02/mix ") && changed[1].contains("   0.0 "));
    assert!(Document::parse(after.as_bytes()).is_ok());

    // Values typed by hand survive an edit elsewhere on their line.
    let mut preset = Document::parse(PRESET).unwrap();
    preset.set("/eq/3/g", &Value::Float(0.5)).unwrap();
    let text = String::from_utf8(preset.to_bytes()).unwrap();
    assert!(text.contains("\n/eq/3 PEQ 3k15 +0.00 2.0\n"));
}

#[test]
fn edits_that_make_no_sense_are_refused() {
    let mut scene = scene();
    for (address, value, error) in [
        ("/ch/17/mix/fader", Value::Float(0.5), EditError::NotInFile("/ch/17/mix/fader".into())),
        ("/ch/01/mix/fader", Value::Int(1), EditError::BadValue("/ch/01/mix/fader".into())),
        ("/ch/01/mix/fader", Value::Float(2.0), EditError::BadValue("/ch/01/mix/fader".into())),
    ] {
        assert_eq!(scene.set(address, &value), Err(error));
    }
    let name = Value::Text("two\nlines".into());
    assert!(scene.set("/ch/01/config/name", &name).is_err());
    assert_eq!(scene.to_bytes(), SCENE);
}

#[test]
fn an_effect_with_an_unknown_word_is_kept_but_not_converted() {
    let text = String::from_utf8(SCENE.to_vec()).unwrap();
    let line = text.lines().find(|l| l.starts_with("/fx/2 ")).unwrap();
    // A hall's settings do not fit an equalizer.
    let odd = altered(line, "/fx/2 P1A OFF");
    let scene = Document::parse(&odd).unwrap();
    assert_eq!(scene.to_bytes(), odd);
    assert_eq!(scene.unread_effects(), [("2", "Stereo Xtec EQ1")]);
    assert_eq!(scene.get("/fx/2/par/01"), None);
    let names: HashSet<&str> = scene.values().into_iter().map(|(address, _)| address).collect();
    assert!(!names.iter().any(|a| a.starts_with("/fx/2/par")));
    assert!(names.contains("/fx/1/par/01"));
    let rebuilt = Document::build(Kind::Scene, |address| scene.get(address));
    assert!(matches!(rebuilt, Err(BuildError::Missing(_))));
}

#[test]
fn presets_may_contain_x_air_edits_extra_lines() {
    let mut full = PRESET.to_vec();
    full.extend(b"/mix ON  -3.0 ON +0\n/mix/01   -oo OFF PRE +0\n/insert OFF OFF\n");
    let preset = Document::parse(&full).unwrap();
    assert_eq!(preset.kind(), Kind::ChannelPreset);
    assert!(preset.missing_lines().is_empty());
    assert_eq!(preset.get("/mix/01/level"), Some(Value::Float(0.0)));
    // Ours never contain them, so loading one cannot move a fader.
    let built = Document::build(Kind::ChannelPreset, |address| preset.get(address)).unwrap();
    assert!(!String::from_utf8(built.to_bytes()).unwrap().contains("/mix"));
    // With a channel in front, every address is one the mixer has.
    for (address, value) in preset.values() {
        assert!(registry().check(&format!("/ch/01{address}"), to_osc(&value)).is_ok());
    }
}

#[test]
fn problems_name_the_line_and_what_was_expected() {
    assert_eq!(
        problem(&altered("/config/linkcfg ON", "/config/linkcfg YES")),
        "Line 3: \"YES\" is not valid for /config/linkcfg/preamp. It should be one of OFF, ON."
    );
    assert_eq!(
        problem(&altered("/config/buslink OFF OFF OFF", "/config/buslink OFF OFF")),
        "Line 2: /config/buslink should have 3 values but has 2."
    );
    assert_eq!(
        problem(&altered("/config/amixlock", "/config/amixlocks")),
        "Line 6: \"/config/amixlocks\" is not something an XR18 file can contain."
    );
    assert_eq!(
        Document::parse(&altered("/config/buslink OFF OFF OFF\n", "/config/chlink\n")).unwrap_err(),
        FileError::Line {
            line: 2,
            problem: LineProblem::Repeated { path: "/config/chlink".into(), first: 1 }
        }
    );
    assert!(problem(b"/ch/01/mix ON +12.0 ON +0\n").contains("a level from -oo to +10"));
    assert_eq!(Document::parse(b"").unwrap_err(), FileError::Empty);
    assert_eq!(Document::parse(b"\n \n").unwrap_err(), FileError::Empty);
    assert_eq!(Document::parse(b"\xff\xfe\x00").unwrap_err(), FileError::NotText);
    assert_eq!(Document::parse(b"\0\x05\x16\x07\0\x02").unwrap_err(), FileError::MacCompanion);
    assert_eq!(Document::parse(&vec![b'/'; 2_000_000]).unwrap_err(), FileError::TooLarge);
}

#[test]
fn a_file_with_missing_lines_says_which() {
    let scene = Document::parse(&altered("/config/buslink OFF OFF OFF\n", "")).unwrap();
    assert_eq!(scene.missing_lines(), ["/config/buslink"]);
    assert_eq!(scene.get("/config/buslink/1-2"), None);
}

#[test]
fn names_with_quotes_and_spaces_are_read_whole() {
    let text = String::from_utf8(SCENE.to_vec()).unwrap();
    let line = text.lines().find(|l| l.starts_with("/ch/01/config ")).unwrap();
    for name in ["a b  c", "", "6\" mic", "\"", "ON OFF"] {
        let bytes = altered(line, &format!("/ch/01/config \"{name}\" 2 In01 U01"));
        let scene = Document::parse(&bytes).unwrap();
        assert_eq!(scene.get("/ch/01/config/name"), Some(Value::Text(name.into())));
        assert_eq!(scene.get("/ch/01/config/insrc"), Some(Value::Int(0)));
    }
}

/// Damaged files must give an error or a document, never a crash.
#[test]
fn damaged_files_never_panic() {
    const JUNK: &[u8] = b" \"/%\n\r\0k-+.0\xc3\xa9";
    let start = &SCENE[..3_000];
    for end in 0..start.len() {
        let _ = Document::parse(&start[..end]);
    }
    let mut seed = 1_u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize
    };
    for _ in 0..3_000 {
        let mut bytes = start.to_vec();
        for _ in 0..3 {
            let at = random() % bytes.len();
            bytes[at] = JUNK[random() % JUNK.len()];
        }
        if let Ok(mut document) = Document::parse(&bytes) {
            assert_eq!(document.to_bytes(), bytes);
            for (address, value) in document.values() {
                let _ = document.set(address, &value);
            }
        }
    }
}

#[test]
fn another_type_of_effect_starts_with_its_own_settings() {
    let mut scene = scene();
    let before = scene.to_bytes();
    scene.set("/fx/4/type", &Value::Int(5)).unwrap();
    let text = String::from_utf8(scene.to_bytes()).unwrap();
    let line = |text: &str, path: &str| {
        text.lines().find(|line| line.starts_with(path)).unwrap().to_owned()
    };
    assert_eq!(line(&text, "/fx/4 "), "/fx/4 PLAT OFF");
    let settings = line(&text, "/fx/4/par ");
    assert!(
        settings.starts_with("/fx/4/par 32 2.11 60 6k50 30 0.0 60 7k2 1.09 211 20 20 0 "),
        "{settings}"
    );
    assert_eq!(settings.split(' ').count(), 65);
    // Only those two lines changed, and the file can be read again.
    let old = String::from_utf8(before).unwrap();
    assert_eq!(old.lines().zip(text.lines()).filter(|(a, b)| a != b).count(), 2);
    let again = Document::parse(text.as_bytes()).unwrap();
    assert!(again.unread_effects().is_empty());
    assert_eq!(again.get("/fx/4/par/01"), scene.get("/fx/4/par/01"));
    scene.set("/fx/4/par/01", &Value::Float(0.0)).unwrap();
    assert_eq!(scene.get("/fx/4/par/01"), Some(Value::Float(0.0)));
}

/// Any effect can be saved from a mixer and read back.
#[test]
fn every_type_of_effect_survives_a_file() {
    for kind in 0..effects::TYPES.len() as i32 {
        let mut scene = scene();
        scene.set("/fx/2/type", &Value::Int(kind)).unwrap();
        let built = Document::build(Kind::Scene, |address| {
            scene.get(address).or_else(|| address.contains("/par/").then_some(Value::Float(0.0)))
        });
        let read = Document::parse(&built.unwrap().to_bytes()).unwrap();
        assert!(read.unread_effects().is_empty());
        assert_eq!(read.values(), scene.values(), "{}", effects::TYPES[kind as usize]);
    }
}

/// Learned by letting X AIR Edit 1.8.1 read a pretend mixer and save what it saw.
#[test]
fn places_and_words_match_x_air_edit() {
    let mut scene = scene();
    let line = |scene: &Document, path: &str| {
        let text = String::from_utf8(scene.to_bytes()).unwrap();
        text.lines().find(|line| line.starts_with(path)).unwrap().to_owned()
    };
    for (place, word) in ["EXP2", "EXP3", "EXP4", "GATE", "DUCK"].iter().enumerate() {
        scene.set("/ch/01/gate/mode", &Value::Int(place as i32)).unwrap();
        assert_eq!(line(&scene, "/ch/01/gate ").split(' ').nth(2), Some(*word));
    }
    // A subgroup is a bus. For an FX send the word is read, but never written.
    scene.set("/ch/01/mix/06/tap", &Value::Int(5)).unwrap();
    assert!(line(&scene, "/ch/01/mix/06 ").contains(" GRP"));
    assert!(scene.set("/ch/01/mix/07/tap", &Value::Int(5)).is_err());
    let fx = line(&scene, "/ch/01/mix/07 ");
    let text = String::from_utf8(scene.to_bytes()).unwrap();
    let grouped = text.replace(&fx, &fx.replace(" POST", " GRP"));
    assert_ne!(text, grouped);
    let read = Document::parse(grouped.as_bytes()).unwrap();
    assert_eq!(read.get("/ch/01/mix/07/tap"), Some(Value::Int(4)));
    // Solo trim goes up to +18 dB.
    scene.set("/config/solo/sourcetrim", &Value::Float(1.0)).unwrap();
    assert!(line(&scene, "/config/solo ").contains(" 18.0 "), "{}", line(&scene, "/config/solo "));
}

/// The mixer tells and takes whole lines, so the order of their values has to be right. X AIR Edit read
/// a pretend mixer that answered in the order of these files.
#[test]
fn the_mixers_lines_are_the_lines_of_a_scene() {
    let registry = xr18_core::params::registry();
    let mut count = 0;
    for node in &xair_files::layout::scene().nodes {
        let addresses: Vec<&String> = node.fields.iter().map(|field| &field.address).collect();
        if let [_, _, ..] = addresses[..] {
            let line = registry.line(&node.path).unwrap_or_else(|| panic!("{}", node.path));
            assert_eq!(line.params.iter().collect::<Vec<_>>(), addresses, "{}", node.path);
            count += 1;
        }
    }
    assert!(count > 500, "{count}");
}
