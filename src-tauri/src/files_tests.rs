#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const SCENE: &[u8] = include_bytes!("../../crates/xair-files/tests/samples/scene.scn");
const PRESET: &[u8] = include_bytes!("../../crates/xair-files/tests/samples/channel.chn");

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("sidestage-test-{}-{n}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn with(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(&self.0).unwrap().map(|e| name_of(&e.unwrap().path())).collect();
        names.sort();
        names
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

fn all(comparison: &Comparison) -> Vec<String> {
    comparison.changes.iter().map(|change| change.address.clone()).collect()
}

#[test]
fn saving_without_changes_keeps_every_byte() {
    let folder = Folder::new();
    let path = folder.with("Song.scn", SCENE);
    let mut file = OpenFile::read(&path).unwrap();
    assert!(!file.info().changed);
    file.save().unwrap();
    assert_eq!(fs::read(&path).unwrap(), SCENE);
    assert_eq!(folder.names(), ["Song.scn"]);
}

#[test]
fn an_edit_is_saved_and_nothing_else_moves() {
    let folder = Folder::new();
    let path = folder.with("Song.scn", SCENE);
    let mut file = OpenFile::read(&path).unwrap();
    // The interface sends 1.0 as 1.
    file.set("/ch/03/mix/fader", osc::Value::Int(1)).unwrap();
    assert!(file.info().changed);
    file.save().unwrap();
    assert!(!file.info().changed);

    let (before, after) = (String::from_utf8_lossy(SCENE), fs::read_to_string(&path).unwrap());
    let differs: Vec<&str> =
        before.lines().zip(after.lines()).filter(|(a, b)| a != b).map(|(_, b)| b).collect();
    assert_eq!(differs.len(), 1);
    assert!(differs[0].starts_with("/ch/03/mix ") && differs[0].contains("+10.0"));
}

#[test]
fn a_file_changed_by_another_program_is_not_overwritten() {
    let folder = Folder::new();
    let path = folder.with("Song.scn", SCENE);
    let mut file = OpenFile::read(&path).unwrap();
    file.set("/ch/03/mix/on", osc::Value::Int(0)).unwrap();
    fs::write(&path, b"theirs").unwrap();
    assert!(matches!(file.save(), Err(FileProblem::ChangedElsewhere(_))));
    assert_eq!(fs::read(&path).unwrap(), b"theirs");
    file.save_as(folder.0.join("Mine.scn")).unwrap();
    assert_eq!(file.name(), "Mine.scn");
    assert_eq!(folder.names(), ["Mine.scn", "Song.scn"]);
}

#[test]
fn a_missing_extension_is_added_without_replacing_anything() {
    let folder = Folder::new();
    folder.with("Taken.scn", b"theirs");
    let mut file = OpenFile::read(&folder.with("Song.scn", SCENE)).unwrap();
    assert!(matches!(file.save_as(folder.0.join("Taken")), Err(FileProblem::Exists(_))));
    file.save_as(folder.0.join("Take 2.1")).unwrap();
    assert_eq!(folder.names(), ["Song.scn", "Take 2.1.scn", "Taken.scn"]);
}

#[test]
fn a_failed_save_says_so_and_keeps_the_changes() {
    let folder = Folder::new();
    let mut file = OpenFile::read(&folder.with("Song.scn", SCENE)).unwrap();
    file.set("/ch/03/mix/on", osc::Value::Int(0)).unwrap();
    let gone = folder.0.join("no such folder").join("Song.scn");
    assert!(matches!(file.save_as(gone), Err(FileProblem::Unwritable(..))));
    assert!(file.info().changed);
    assert_eq!(file.path().unwrap(), folder.0.join("Song.scn"));
}

#[test]
fn a_bad_file_names_the_line() {
    let folder = Folder::new();
    let path = folder.with("Bad.scn", b"/ch/01/mix ON 0.0 ON +0\n/ch/02/mix ON loud ON +0\n");
    let Err(problem) = OpenFile::read(&path) else { panic!("it opened") };
    let text = problem.to_string();
    assert!(text.starts_with("Bad.scn was not opened. Line 2:"), "{text}");
}

#[test]
fn a_new_scene_equals_the_mixer() {
    let mut mixer = mixer();
    let file = OpenFile::from_mixer(None, &mixer).unwrap();
    assert!(file.info().changed && file.path().is_none());
    assert_eq!(file.compare(1, &mixer).unwrap().changes, []);
    mixer.values.insert("/ch/02/mix/on".into(), osc::Value::Int(0));
    assert_eq!(all(&file.compare(1, &mixer).unwrap()), ["/ch/02/mix/on"]);
}

#[test]
fn a_preset_is_edited_as_channel_1_and_sent_to_any() {
    let folder = Folder::new();
    let mixer = mixer();
    let mut file = OpenFile::read(&folder.with("Voice.chn", PRESET)).unwrap();
    assert_eq!(file.kind(), FileKind::Preset);
    assert!(file.values().iter().all(|(address, _)| address.starts_with("/ch/01/")));
    file.set("/ch/01/config/name", osc::Value::Text("[T1] NEW".into())).unwrap();
    assert!(file.set("/ch/02/config/name", osc::Value::Text("no".into())).is_err());
    assert!(file.set("/ch/01/mix/fader", osc::Value::Float(0.5)).is_err());

    let comparison = file.compare(7, &mixer).unwrap();
    assert!(comparison.changes.iter().all(|c| c.address.starts_with("/ch/07/")));
    assert_eq!(comparison.changes[0].after, "\"[T1] NEW\"");
    assert!(matches!(file.compare(17, &mixer), Err(FileProblem::BadChannel)));
    // From channel 7 to a preset and back.
    let copy = OpenFile::from_mixer(Some(7), &mixer).unwrap();
    assert_eq!(copy.compare(7, &mixer).unwrap().changes, []);
}

#[test]
fn only_what_was_chosen_is_sent() {
    let mixer = mixer();
    let folder = Folder::new();
    let mut file = OpenFile::read(&folder.with("Song.scn", SCENE)).unwrap();
    let comparison = file.compare(1, &mixer).unwrap();
    assert_eq!(comparison.leave_out, [Part::Gain, Part::Phantom]);
    let chosen = vec!["/ch/02/mix/fader".to_owned(), "/not/there".to_owned()];
    file.check(1, &chosen, &mixer).unwrap();
    let stages = file.stages(1, &chosen, &mixer).unwrap();
    let sent: Vec<&str> =
        stages.iter().flat_map(|s| &s.values).map(|(address, _)| address.as_str()).collect();
    assert_eq!(sent, ["/ch/02/mix/fader"]);
}

#[test]
fn a_warning_nobody_has_seen_stops_the_sending() {
    let mut mixer = mixer();
    let gain = "/headamp/01/gain";
    let folder = Folder::new();
    let mut file = OpenFile::read(&folder.with("Song.scn", SCENE)).unwrap();
    // +24 dB in the file, the same on the mixer but for one step.
    file.set(gain, osc::Value::Float(0.5)).unwrap();
    mixer.values.insert(gain.into(), osc::Value::Float(0.49));
    let chosen = vec![gain.to_owned()];
    assert_eq!(file.check(1, &chosen, &mixer).unwrap(), []);
    assert!(file.stages(1, &chosen, &mixer).is_ok());

    // Someone turns the mixer's gain down in the meantime: now it is a big jump.
    mixer.values.insert(gain.into(), osc::Value::Float(0.2));
    assert!(matches!(file.stages(1, &chosen, &mixer), Err(FileProblem::WarningsChanged)));
    assert_eq!(file.check(1, &chosen, &mixer).unwrap().len(), 1);
    assert!(file.stages(1, &chosen, &mixer).is_ok());
}

#[test]
fn an_effect_that_is_not_understood_is_left_alone() {
    let text = String::from_utf8(SCENE.to_vec()).unwrap();
    let old = text.lines().find(|line| line.starts_with("/fx/4 ")).unwrap();
    let folder = Folder::new();
    let path = folder.with("Song.scn", text.replacen(old, "/fx/4 PHAS OFF", 1).as_bytes());
    let file = OpenFile::read(&path).unwrap();
    assert_eq!(file.info().unread_effects.len(), 1);
    let comparison = file.compare(1, &mixer()).unwrap();
    assert!(!comparison.changes.iter().any(|c| c.address.starts_with("/fx/4/")));
}
