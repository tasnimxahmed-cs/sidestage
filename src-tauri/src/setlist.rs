//! The order of the songs, for each mixer. The mixer cannot move a snapshot to another slot, so the
//! order is kept on this computer. No windows here, so all of it can be tested.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files::{read_limited, replace_file};

const FILE: &str = "setlist.json";
const DAMAGED: &str = "setlist damaged.json";
const VERSION: u32 = 1;
const SLOTS: std::ops::RangeInclusive<u8> = 1..=64;
/// The mixer's own limit is 31.
const LONGEST_NAME: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum SetlistProblem {
    #[error("Your song order could not be opened, so the songs are in slot order. {0}")]
    Unreadable(io::Error),
    #[error(
        "Your song order could not be read, so the songs are in slot order. If you move a song, a new order begins and the old file is kept as \u{201c}setlist damaged.json\u{201d}."
    )]
    Damaged,
    #[error("Your song order could not be saved. {0}")]
    Unwritable(io::Error),
    #[error("That is not a list of songs.")]
    Invalid,
}

/// The name shows later whether the slot still holds this song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub slot: u8,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Setlists {
    version: u32,
    /// By the mixer's name, so that a borrowed mixer does not lose the order of one's own.
    mixers: BTreeMap<String, Vec<Song>>,
}

fn is_valid(songs: &[Song]) -> bool {
    let mut seen = HashSet::new();
    songs.iter().all(|song| {
        SLOTS.contains(&song.slot)
            && seen.insert(song.slot)
            && song.name.chars().count() <= LONGEST_NAME
    })
}

fn parse(bytes: &[u8]) -> Option<Setlists> {
    let lists: Setlists = serde_json::from_slice(bytes).ok()?;
    (lists.version == VERSION && lists.mixers.values().all(|songs| is_valid(songs)))
        .then_some(lists)
}

fn open(path: &Path) -> Result<Setlists, SetlistProblem> {
    match read_limited(path) {
        Ok(bytes) => parse(&bytes).ok_or(SetlistProblem::Damaged),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Ok(Setlists { version: VERSION, mixers: BTreeMap::new() })
        }
        Err(error) => Err(SetlistProblem::Unreadable(error)),
    }
}

/// Empty if the songs of this mixer were never moved.
pub fn read(folder: &Path, mixer: &str) -> Result<Vec<Song>, SetlistProblem> {
    Ok(open(&folder.join(FILE))?.mixers.remove(mixer).unwrap_or_default())
}

/// No songs means slot order.
pub fn save(folder: &Path, mixer: &str, songs: Vec<Song>) -> Result<(), SetlistProblem> {
    if mixer.is_empty() || mixer.chars().count() > LONGEST_NAME || !is_valid(&songs) {
        return Err(SetlistProblem::Invalid);
    }
    let path: PathBuf = folder.join(FILE);
    let mut lists = match open(&path) {
        Err(SetlistProblem::Damaged) => {
            fs::rename(&path, folder.join(DAMAGED)).map_err(SetlistProblem::Unwritable)?;
            open(&path)?
        }
        lists => lists?,
    };
    if songs.is_empty() {
        lists.mixers.remove(mixer);
    } else {
        lists.mixers.insert(mixer.to_owned(), songs);
    }
    fs::create_dir_all(folder).map_err(SetlistProblem::Unwritable)?;
    let bytes = serde_json::to_vec_pretty(&lists)
        .map_err(|error| SetlistProblem::Unwritable(error.into()))?;
    replace_file(&path, &bytes).map_err(SetlistProblem::Unwritable)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = format!("sidestage-setlist-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(folder))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn songs(slots: &[u8]) -> Vec<Song> {
        slots.iter().map(|&slot| Song { slot, name: format!("Song {slot}") }).collect()
    }

    #[test]
    fn each_mixer_keeps_its_own_order() {
        let folder = Folder::new("each");
        assert_eq!(read(&folder.0, "Ours").unwrap(), []);
        save(&folder.0, "Ours", songs(&[3, 1, 2])).unwrap();
        save(&folder.0, "Borrowed", songs(&[2, 1])).unwrap();
        assert_eq!(read(&folder.0, "Ours").unwrap(), songs(&[3, 1, 2]));
        save(&folder.0, "Ours", Vec::new()).unwrap();
        assert_eq!(read(&folder.0, "Ours").unwrap(), []);
        assert_eq!(read(&folder.0, "Borrowed").unwrap(), songs(&[2, 1]));
    }

    #[test]
    fn a_damaged_file_is_reported_and_kept() {
        let folder = Folder::new("damaged");
        fs::create_dir_all(&folder.0).unwrap();
        for bad in [
            "{",
            r#"{"version":2,"mixers":{}}"#,
            r#"{"version":1,"mixers":{"Ours":[{"slot":65,"name":"A"}]}}"#,
        ] {
            fs::write(folder.0.join(FILE), bad).unwrap();
            assert!(matches!(read(&folder.0, "Ours"), Err(SetlistProblem::Damaged)), "{bad}");
            save(&folder.0, "Ours", songs(&[2, 1])).unwrap();
            assert_eq!(read(&folder.0, "Ours").unwrap(), songs(&[2, 1]));
            assert_eq!(fs::read_to_string(folder.0.join(DAMAGED)).unwrap(), bad);
        }
    }

    #[test]
    fn nonsense_is_not_saved() {
        let folder = Folder::new("nonsense");
        for bad in [songs(&[1, 1]), songs(&[0]), songs(&[65])] {
            assert!(matches!(save(&folder.0, "Ours", bad), Err(SetlistProblem::Invalid)));
        }
        assert!(save(&folder.0, "", songs(&[1])).is_err());
        assert!(!folder.0.exists());
    }
}
