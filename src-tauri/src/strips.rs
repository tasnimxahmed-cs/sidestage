//! The library of channel strips on this computer, and what loading some of them would do to the
//! mixer. No windows or dialogs here, so all of it can be tested.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use roster::{Edit, NO_GAIN_DB, Place, Roster, RosterError};
use serde::{Deserialize, Serialize};
use xair_files::compare::{self, Change, Part, Warning};
use xair_files::{Document, Kind, Value};
use xr18_core::session::{MixerState, Stage};

use crate::files::{
    Difference, FileProblem, channel_base, mixer_value, name_of, replace_file, to_stages,
};
use crate::recognize;

const FILE: &str = "strips.json";
pub const BACKUPS: &str = "Strip Backups";
/// A copy is made on each day that something changes.
const KEPT_BACKUPS: usize = 60;
const DAY: u64 = 24 * 60 * 60;

/// What a strip changes. Its USB trim and source are left out: they say where the sound
/// comes from, and not how one person should sound.
const PARTS: [Part; 5] = [Part::Names, Part::LowCut, Part::Gate, Part::Eq, Part::Compressor];

#[derive(Debug, thiserror::Error)]
pub enum StripProblem {
    #[error("Your strips could not be opened. {0}")]
    Unreadable(io::Error),
    #[error(
        "Your strips could not be read, so nothing will be saved over them. {0} Copies are in the folder {1}."
    )]
    Damaged(String, String),
    #[error("Your strips could not be saved. {0}")]
    Unwritable(io::Error),
    #[error("{0} could not be opened. {1}")]
    BadImport(String, String),
    #[error("Choose the file again.")]
    NothingToImport,
    #[error("The mixer changed in the meantime. Look at the warnings again, then load.")]
    MixerChanged,
    #[error("There is no strip for {0}, {1} yet.")]
    NoStrip(String, String),
    #[error("{0}")]
    Roster(#[from] RosterError),
    #[error("{0}")]
    File(#[from] FileProblem),
}

/* ---- On disk --------------------------------------------------------------- */

/// Reads the file again for every use, so that two windows never work from an old copy.
pub struct Library {
    folder: PathBuf,
}

impl Library {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn path(&self) -> PathBuf {
        self.folder.join(FILE)
    }

    fn bytes(&self) -> Result<Option<Vec<u8>>, StripProblem> {
        match fs::read(self.path()) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(StripProblem::Unreadable(error)),
        }
    }

    /// Empty if nothing was saved yet.
    pub fn read(&self) -> Result<Roster, StripProblem> {
        let Some(bytes) = self.bytes()? else { return Ok(Roster::default()) };
        Roster::parse(&bytes).map_err(|error| {
            StripProblem::Damaged(
                error.to_string(),
                self.folder.join(BACKUPS).display().to_string(),
            )
        })
    }

    /// Applies an edit and saves it, or changes nothing.
    pub fn edit(&self, edit: Edit, now: u64) -> Result<Roster, StripProblem> {
        let loses = edit.loses();
        self.change(now, loses, |roster| Ok(roster.apply(edit, now)?))
    }

    pub fn change(
        &self,
        now: u64,
        backup_again: bool,
        act: impl FnOnce(&mut Roster) -> Result<(), StripProblem>,
    ) -> Result<Roster, StripProblem> {
        let mut roster = self.read()?;
        act(&mut roster)?;
        self.write(&roster, now, backup_again)?;
        Ok(roster)
    }

    /// Puts another library in place of this one, even if this one is damaged.
    pub fn replace(&self, roster: Roster, now: u64) -> Result<Roster, StripProblem> {
        self.write(&roster, now, true)?;
        Ok(roster)
    }

    fn write(&self, roster: &Roster, now: u64, backup_again: bool) -> Result<(), StripProblem> {
        fs::create_dir_all(&self.folder).map_err(StripProblem::Unwritable)?;
        if let Some(old) = self.bytes()? {
            self.back_up(&old, now, backup_again).map_err(StripProblem::Unwritable)?;
        }
        replace_file(&self.path(), &roster.to_bytes()).map_err(StripProblem::Unwritable)
    }

    fn back_up(&self, old: &[u8], now: u64, again: bool) -> io::Result<()> {
        let folder = self.folder.join(BACKUPS);
        fs::create_dir_all(&folder)?;
        let (year, month, day) = date(now);
        let mut name = format!("strips {year}-{month:02}-{day:02}");
        if again {
            let time = now % DAY;
            name += &format!(" {:02}{:02}{:02}", time / 3600, time / 60 % 60, time % 60);
        }
        let path = folder.join(format!("{name}.json"));
        if !path.exists() {
            replace_file(&path, old)?;
        }
        // The names sort by date. Nothing else that is in the folder is touched.
        let mut copies: Vec<PathBuf> = fs::read_dir(&folder)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| name_of(path).starts_with("strips ") && name_of(path).ends_with(".json"))
            .collect();
        copies.sort();
        let extra = copies.len().saturating_sub(KEPT_BACKUPS);
        for old in copies.drain(..extra) {
            // One copy too many does no harm.
            let _ = fs::remove_file(old);
        }
        Ok(())
    }
}

pub fn read_import(path: &Path) -> Result<Roster, StripProblem> {
    let bad = |why: String| StripProblem::BadImport(name_of(path), why);
    let bytes = crate::files::read_limited(path).map_err(|error| bad(error.to_string()))?;
    Roster::parse(&bytes).map_err(|error| bad(error.to_string()))
}

pub fn write_export(path: &Path, roster: &Roster) -> Result<(), StripProblem> {
    replace_file(path, &roster.to_bytes()).map_err(StripProblem::Unwritable)
}

/// Lets the lineup say who is on these channels now. Saved only if that is somebody else.
pub fn recognize(
    library: &Library,
    channels: &[u8],
    state: &MixerState,
    now: u64,
) -> Result<Roster, StripProblem> {
    let roster = library.read()?;
    let lineup = recognize::lineup(&roster, channels, state)?;
    if lineup == roster.lineup {
        return Ok(roster);
    }
    library.change(now, false, |roster| {
        roster.lineup = lineup;
        Ok(())
    })
}

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// Year, month and day in UTC, by Howard Hinnant's `civil_from_days`.
fn date(seconds: u64) -> (u64, u64, u64) {
    let days = seconds / DAY + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    (year + era * 400 + u64::from(month <= 2), month, day)
}

/* ---- What the interface sees ------------------------------------------------ */

/// The library without the settings inside each strip, which the interface has no use for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Overview {
    mics: Vec<String>,
    people: Vec<PersonView>,
    lineup: Vec<Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct PersonView {
    name: String,
    roles: Vec<RoleView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct RoleView {
    name: String,
    strip: Option<StripView>,
    /// Strips that only one microphone uses.
    own: Vec<(String, StripView)>,
    gains: Vec<roster::Gain>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct StripView {
    saved: u64,
    /// When each earlier version was saved, oldest first.
    earlier: Vec<u64>,
}

impl From<&roster::Strip> for StripView {
    fn from(strip: &roster::Strip) -> Self {
        let earlier = strip.earlier.iter().map(|version| version.saved).collect();
        Self { saved: strip.now.saved, earlier }
    }
}

impl From<Roster> for Overview {
    fn from(roster: Roster) -> Self {
        let role = |role: roster::Role| RoleView {
            strip: role.strip.as_ref().map(StripView::from),
            own: role.own.iter().map(|own| (own.mic.clone(), (&own.strip).into())).collect(),
            name: role.name,
            gains: role.gains,
        };
        let person = |person: roster::Person| PersonView {
            name: person.name,
            roles: person.roles.into_iter().map(role).collect(),
        };
        let people = roster.people.into_iter().map(person).collect();
        Self { mics: roster.mics, people, lineup: roster.lineup }
    }
}

/* ---- Loading and saving ------------------------------------------------------ */

/// A strip to load, and the channel it goes to.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Load {
    pub channel: u8,
    pub place: Place,
}

/// What loading would do. Nothing has been sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    channels: Vec<ChannelCheck>,
    warnings: Vec<Warning>,
    /// Given back when loading, to show that these are the warnings that were seen.
    seen: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChannelCheck {
    channel: u8,
    /// False if there is no strip for this person, role and microphone.
    found: bool,
    changes: Vec<Difference>,
    /// `None` if the channel listens to USB or a line input: its level is then left alone.
    gain: Option<GainCheck>,
    /// Whether what is on the channel now is in the library, so that loading loses nothing.
    kept: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct GainCheck {
    input: usize,
    now: Option<f64>,
    /// What it would be set to.
    target: f64,
    /// When it was saved. `None` if no gain is saved for this microphone.
    saved: Option<u64>,
    /// The role and gain that the same person used on the same microphone.
    elsewhere: Option<(String, f64)>,
}

/// The microphone input a channel listens to.
pub fn input_of(channel: u8, state: &MixerState) -> Option<usize> {
    let read = |leaf: &str| mixer_value(state, &format!("/ch/{channel:02}/{leaf}"));
    if read("preamp/rtnsw") != Some(Value::Int(0)) {
        return None;
    }
    match read("config/insrc") {
        Some(Value::Int(index @ 0..16)) => usize::try_from(index).ok().map(|index| index + 1),
        _ => None,
    }
}

pub fn gain_of(input: usize, state: &MixerState) -> Option<f64> {
    let address = format!("/headamp/{input:02}/gain");
    compare::decibels(&address, mixer_value(state, &address))
}

/// What a strip would change on a channel, without the gain.
pub fn strip_changes(strip: &Document, base: &str, state: &MixerState) -> Vec<Change> {
    let mut changes = compare::changes(strip, base, |address| mixer_value(state, address));
    changes.retain(|change| PARTS.contains(&change.part));
    changes
}

/// Every strip that is in use, with the gains saved for its role.
fn library_strips(roster: &Roster) -> Vec<(Document, Vec<f64>)> {
    let roles = roster.people.iter().flat_map(|person| &person.roles);
    let strips = roles.flat_map(|role| {
        let gains: Vec<f64> = role.gains.iter().map(|gain| gain.db).collect();
        role.strips().filter_map(move |strip| Some((strip.document().ok()?, gains.clone())))
    });
    strips.collect()
}

struct Plan {
    channels: Vec<ChannelCheck>,
    changes: Vec<Change>,
}

fn plan(roster: &Roster, loads: &[Load], state: &MixerState) -> Result<Plan, StripProblem> {
    // Two channels can listen to one input, which has only one gain: then the lower one wins.
    let mut lowest: BTreeMap<usize, f64> = BTreeMap::new();
    let mut found = Vec::with_capacity(loads.len());
    for load in loads {
        let base = channel_base(load.channel)?;
        let role = roster.role(&load.place).filter(|_| load.place.is_complete());
        let strip = role.and_then(|role| role.strip_for(&load.place.mic));
        let saved = role.and_then(|role| role.gain_for(&load.place.mic));
        let input = input_of(load.channel, state).filter(|_| strip.is_some());
        if let Some(input) = input {
            let db = saved.map_or(NO_GAIN_DB, |gain| gain.db);
            lowest.entry(input).and_modify(|low| *low = low.min(db)).or_insert(db);
        }
        found.push((load, base, strip, saved, input));
    }

    let library = library_strips(roster);
    let mut plan = Plan { channels: Vec::new(), changes: Vec::new() };
    for (load, base, strip, saved, input) in found {
        let gain = input.map(|input| GainCheck {
            input,
            now: gain_of(input, state),
            target: lowest.get(&input).copied().unwrap_or(NO_GAIN_DB),
            saved: saved.map(|gain| gain.saved),
            elsewhere: roster.gain_elsewhere(&load.place).map(|(role, db)| (role.to_owned(), db)),
        });
        let mut changes = match strip {
            Some(strip) => {
                let document = strip.document().map_err(|error| {
                    RosterError::BadStrip(
                        format!("{}, {}", load.place.person, load.place.role),
                        error,
                    )
                })?;
                strip_changes(&document, &base, state)
            }
            None => Vec::new(),
        };
        if let Some(gain) = &gain {
            let read = |address: &str| mixer_value(state, address);
            changes.extend(compare::gain_change(gain.input, gain.target, read));
        }
        let kept = changes.is_empty() || {
            let now = input.and_then(|input| gain_of(input, state));
            library.iter().any(|(strip, gains)| {
                now.is_none_or(|now| gains.iter().any(|db| (db - now).abs() < 0.05))
                    // Another name or color is not worth a question.
                    && strip_changes(strip, &base, state).iter().all(|c| c.part == Part::Names)
            })
        };
        for change in &changes {
            // One gain for two channels is sent once.
            if !plan.changes.iter().any(|known| known.address == change.address) {
                plan.changes.push(change.clone());
            }
        }
        plan.channels.push(ChannelCheck {
            channel: load.channel,
            found: strip.is_some(),
            changes: changes.into_iter().map(Difference::from).collect(),
            gain,
            kept,
        });
    }
    Ok(plan)
}

pub fn check(roster: &Roster, loads: &[Load], state: &MixerState) -> Result<Check, StripProblem> {
    let Plan { channels, changes } = plan(roster, loads, state)?;
    let warnings = compare::warnings(&changes, |address| mixer_value(state, address));
    let lost: Vec<u8> = channels.iter().filter(|c| !c.kept).map(|c| c.channel).collect();
    let seen = format!("{warnings:?} {lost:?}");
    Ok(Check { channels, warnings, seen })
}

/// The changes in a safe order. Refuses if the warnings are no longer the ones that were seen.
pub fn stages(
    roster: &Roster,
    loads: &[Load],
    seen: &str,
    state: &MixerState,
) -> Result<Vec<Stage>, StripProblem> {
    let check = check(roster, loads, state)?;
    if check.seen != seen {
        return Err(StripProblem::MixerChanged);
    }
    if let Some((load, _)) = loads.iter().zip(&check.channels).find(|(_, check)| !check.found) {
        let Place { person, role, .. } = load.place.clone();
        return Err(StripProblem::NoStrip(person, role));
    }
    Ok(to_stages(plan(roster, loads, state)?.changes))
}

/// Keeps what is on a channel now as the strip and gain of a person, role and microphone.
pub fn save(
    roster: &mut Roster,
    load: &Load,
    only_this_mic: bool,
    state: &MixerState,
    now: u64,
) -> Result<(), StripProblem> {
    let base = channel_base(load.channel)?;
    let read = |address: &str| mixer_value(state, &format!("{base}{address}"));
    let strip = Document::build(Kind::ChannelPreset, read).map_err(FileProblem::from)?;
    let gain = input_of(load.channel, state).and_then(|input| gain_of(input, state));
    Ok(roster.save(&load.place, &strip, gain, only_this_mic, now)?)
}

#[cfg(test)]
#[path = "strips_tests.rs"]
mod tests;
