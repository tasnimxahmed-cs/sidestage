//! Who sings what into which microphone.
//!
//! A [`Role`] is one person doing one thing, such as a solo. It has a channel strip, and a
//! gain for each microphone, because no fixed offset turns one microphone's gain into another's.
//! No network, no disk and no interface: JSON in, JSON out, and the rules in between.

mod edit;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use xair_files::{Document, FileError, Kind};

pub use edit::{Edit, Entry};

pub const CHANNELS: usize = 16;
/// Set when no gain is saved: the lowest a microphone input goes. A guess could be loud.
pub const NO_GAIN_DB: f64 = -12.0;
const MAX_GAIN_DB: f64 = 60.0;
/// Changes when an older app could no longer read the file.
const VERSION: u32 = 1;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_NAME: usize = 32;
/// How many versions a strip keeps besides the present one.
const MAX_EARLIER: usize = 5;

#[derive(Debug, thiserror::Error)]
pub enum RosterError {
    #[error("This is not a file of strips from Sidestage.")]
    NotStrips,
    #[error("This file is from a newer version of Sidestage. Update the app to use it.")]
    TooNew,
    #[error("The strip for {0} in this file cannot be read. {1}")]
    BadStrip(String, FileError),
    #[error("Names need 1 to 32 letters.")]
    BadName,
    #[error("There already is a {0}. Choose another name.")]
    Taken(String),
    #[error("{0} is no longer in your strips.")]
    Missing(String),
    #[error("Choose a person, a role and a mic first.")]
    Incomplete,
    #[error("A gain is between -12 and 60 dB.")]
    BadGain,
    #[error("Choose a channel from 1 to 16.")]
    BadChannel,
}

/// One person, doing one thing, into one microphone. A part that is empty has not been chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub person: String,
    pub role: String,
    pub mic: String,
}

impl Place {
    pub fn is_complete(&self) -> bool {
        ![&self.person, &self.role, &self.mic].into_iter().any(String::is_empty)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roster {
    version: u32,
    pub mics: Vec<String>,
    pub people: Vec<Person>,
    /// What each of the 16 channels is for.
    pub lineup: Vec<Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub roles: Vec<Role>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub name: String,
    /// For every microphone that has none of its own.
    pub strip: Option<Strip>,
    /// Only for a microphone that needs other processing in this role.
    #[serde(default)]
    pub own: Vec<OwnStrip>,
    #[serde(default)]
    pub gains: Vec<Gain>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnStrip {
    pub mic: String,
    pub strip: Strip,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    #[serde(flatten)]
    pub now: Version,
    /// Oldest first.
    #[serde(default)]
    pub earlier: Vec<Version>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    /// The text of an X AIR Edit channel preset.
    pub file: String,
    /// Seconds since 1970.
    pub saved: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gain {
    pub mic: String,
    pub db: f64,
    pub saved: u64,
}

impl Default for Roster {
    fn default() -> Self {
        let lineup = vec![Place::default(); CHANNELS];
        Self { version: VERSION, mics: Vec::new(), people: Vec::new(), lineup }
    }
}

impl Strip {
    fn new(version: Version) -> Self {
        Self { now: version, earlier: Vec::new() }
    }

    pub fn document(&self) -> Result<Document, FileError> {
        self.now.document()
    }

    /// Puts a version in place of the present one, which is kept.
    fn replace(&mut self, version: Version) {
        if version.file == self.now.file {
            return;
        }
        let old = std::mem::replace(&mut self.now, version);
        self.keep(old);
    }

    fn keep(&mut self, version: Version) {
        self.earlier.push(version);
        let extra = self.earlier.len().saturating_sub(MAX_EARLIER);
        self.earlier.drain(..extra);
    }
}

impl Version {
    fn document(&self) -> Result<Document, FileError> {
        Document::parse(self.file.as_bytes())
    }
}

impl Role {
    /// The strip for a microphone: its own, or the one for all of them.
    pub fn strip_for(&self, mic: &str) -> Option<&Strip> {
        self.own_for(mic).or(self.strip.as_ref())
    }

    pub fn own_for(&self, mic: &str) -> Option<&Strip> {
        self.own.iter().find(|own| own.mic == mic).map(|own| &own.strip)
    }

    pub fn gain_for(&self, mic: &str) -> Option<&Gain> {
        self.gains.iter().find(|gain| gain.mic == mic)
    }

    pub fn strips(&self) -> impl Iterator<Item = &Strip> {
        self.strip.iter().chain(self.own.iter().map(|own| &own.strip))
    }
}

impl Roster {
    /// Reads a file and checks everything in it, so that nothing is found broken at a show.
    pub fn parse(bytes: &[u8]) -> Result<Self, RosterError> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        if bytes.len() > MAX_BYTES {
            return Err(RosterError::NotStrips);
        }
        // Separate, because a newer file may have another shape.
        let header: Header = serde_json::from_slice(bytes).map_err(|_| RosterError::NotStrips)?;
        if header.version > VERSION {
            return Err(RosterError::TooNew);
        }
        let mut roster: Self = serde_json::from_slice(bytes).map_err(|_| RosterError::NotStrips)?;
        roster.check()?;
        roster.lineup.resize(CHANNELS, Place::default());
        roster.tidy_lineup();
        Ok(roster)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        // Only a map with keys that are not text can fail, and there is none.
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    fn check(&self) -> Result<(), RosterError> {
        check_names(self.mics.iter())?;
        check_names(self.people.iter().map(|person| &person.name))?;
        for person in &self.people {
            check_names(person.roles.iter().map(|role| &role.name))?;
            for role in &person.roles {
                let title = format!("{}, {}", person.name, role.name);
                check_names(role.own.iter().map(|own| &own.mic))?;
                check_names(role.gains.iter().map(|gain| &gain.mic))?;
                for version in role.strips().flat_map(|s| s.earlier.iter().chain([&s.now])) {
                    let document =
                        version.document().map_err(|e| RosterError::BadStrip(title.clone(), e))?;
                    if document.kind() != Kind::ChannelPreset {
                        return Err(RosterError::NotStrips);
                    }
                }
                if !role.gains.iter().all(|gain| is_gain(gain.db)) {
                    return Err(RosterError::BadGain);
                }
            }
        }
        Ok(())
    }

    pub fn role(&self, place: &Place) -> Option<&Role> {
        let person = self.people.iter().find(|person| person.name == place.person)?;
        person.roles.iter().find(|role| role.name == place.role)
    }

    fn role_mut(&mut self, person: &str, role: &str) -> Result<&mut Role, RosterError> {
        let missing = || RosterError::Missing(format!("{person}, {role}"));
        let person = self.people.iter_mut().find(|p| p.name == person).ok_or_else(missing)?;
        person.roles.iter_mut().find(|r| r.name == role).ok_or_else(missing)
    }

    /// What the same person last used on the same microphone in another role. Only ever shown,
    /// never set: one person's roles have been 6 dB apart.
    pub fn gain_elsewhere(&self, place: &Place) -> Option<(&str, f64)> {
        let person = self.people.iter().find(|person| person.name == place.person)?;
        let others = person.roles.iter().filter(|role| role.name != place.role);
        let gains = others.filter_map(|role| Some((role, role.gain_for(&place.mic)?)));
        gains.max_by_key(|(_, gain)| gain.saved).map(|(role, gain)| (role.name.as_str(), gain.db))
    }

    /// Keeps a channel's strip and gain. `only_this_mic` gives the microphone a strip of its own.
    pub fn save(
        &mut self,
        place: &Place,
        strip: &Document,
        gain: Option<f64>,
        only_this_mic: bool,
        now: u64,
    ) -> Result<(), RosterError> {
        if !place.is_complete() {
            return Err(RosterError::Incomplete);
        }
        if gain.is_some_and(|db| !is_gain(db)) {
            return Err(RosterError::BadGain);
        }
        let file = String::from_utf8(strip.to_bytes()).map_err(|_| RosterError::NotStrips)?;
        let role = self.role_mut(&place.person, &place.role)?;
        let version = Version { file, saved: now };
        let own = role.own.iter().position(|own| own.mic == place.mic);
        match (only_this_mic, own) {
            (true, Some(i)) => role.own[i].strip.replace(version),
            (true, None) => {
                role.own.push(OwnStrip { mic: place.mic.clone(), strip: Strip::new(version) });
            }
            (false, own) => {
                // Its own strip would still be the one in use, and hide what is saved here.
                let old = own.map(|i| role.own.remove(i).strip.now);
                match &mut role.strip {
                    Some(strip) => {
                        strip.replace(version);
                        if let Some(old) = old {
                            strip.keep(old);
                        }
                    }
                    None => {
                        let earlier = old.into_iter().collect();
                        role.strip = Some(Strip { now: version, earlier });
                    }
                }
            }
        }
        if let Some(db) = gain {
            role.set_gain(&place.mic, db, now);
        }
        Ok(())
    }

    /// Clears what the lineup says about people, roles and microphones that are gone.
    fn tidy_lineup(&mut self) {
        let mut lineup = std::mem::take(&mut self.lineup);
        for place in &mut lineup {
            if !self.people.iter().any(|person| person.name == place.person) {
                place.person.clear();
            }
            if self.role(place).is_none() {
                place.role.clear();
            }
            if !self.mics.contains(&place.mic) {
                place.mic.clear();
            }
        }
        self.lineup = lineup;
    }

    pub fn strip_count(&self) -> usize {
        self.people.iter().flat_map(|p| &p.roles).map(|role| role.strips().count()).sum()
    }
}

impl Role {
    fn set_gain(&mut self, mic: &str, db: f64, now: u64) {
        match self.gains.iter_mut().find(|gain| gain.mic == mic) {
            // Saved again counts as checked again, so the date moves even if the number does not.
            Some(gain) => (gain.db, gain.saved) = (db, now),
            None => self.gains.push(Gain { mic: mic.to_owned(), db, saved: now }),
        }
    }
}

fn is_gain(db: f64) -> bool {
    (NO_GAIN_DB..=MAX_GAIN_DB).contains(&db)
}

/// The name as it will be kept.
fn clean(name: &str) -> Result<String, RosterError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.contains(char::is_control) {
        return Err(RosterError::BadName);
    }
    Ok(name.to_owned())
}

/// Two names that differ only in capitals would be mistaken for each other in a menu.
fn check_names<'a>(names: impl Iterator<Item = &'a String>) -> Result<(), RosterError> {
    let mut seen = HashSet::new();
    for name in names {
        if clean(name)? != *name {
            return Err(RosterError::BadName);
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(RosterError::Taken(name.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
