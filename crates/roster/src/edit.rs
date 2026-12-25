//! What can be changed by hand. Each edit is complete in itself, so the file is never half done.

use serde::Deserialize;

use crate::{Person, Place, Role, Roster, RosterError, check_names, clean, is_gain};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Edit {
    AddMic {
        name: String,
    },
    AddPerson {
        name: String,
    },
    AddRole {
        person: String,
        name: String,
    },
    Rename {
        entry: Entry,
        name: String,
    },
    Remove {
        entry: Entry,
    },
    /// `None` forgets the gain.
    SetGain {
        place: Place,
        db: Option<f64>,
    },
    /// Takes back an earlier version of the strip that this place uses. The present one is kept.
    Restore {
        place: Place,
        version: usize,
    },
    /// Says what a channel is for. Nothing is sent to the mixer.
    Assign {
        channel: usize,
        place: Place,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Entry {
    Mic { mic: String },
    Person { person: String },
    Role { person: String, role: String },
}

impl Edit {
    /// Whether something saved is gone afterwards, so that a copy should be made first.
    pub fn loses(&self) -> bool {
        matches!(self, Self::Remove { .. })
    }
}

impl Roster {
    /// Leaves everything as it was if the edit is refused.
    pub fn apply(&mut self, edit: Edit, now: u64) -> Result<(), RosterError> {
        let mut next = self.clone();
        next.change(edit, now)?;
        *self = next;
        Ok(())
    }

    fn change(&mut self, edit: Edit, now: u64) -> Result<(), RosterError> {
        match edit {
            Edit::AddMic { name } => {
                self.mics.push(clean(&name)?);
                check_names(self.mics.iter())
            }
            Edit::AddPerson { name } => {
                self.people.push(Person { name: clean(&name)?, roles: Vec::new() });
                check_names(self.people.iter().map(|person| &person.name))
            }
            Edit::AddRole { person, name } => {
                let roles = &mut self.person(&person)?.roles;
                roles.push(Role { name: clean(&name)?, ..Role::default() });
                check_names(roles.iter().map(|role| &role.name))
            }
            Edit::Rename { entry, name } => self.rename(entry, clean(&name)?),
            Edit::Remove { entry } => {
                self.remove(&entry);
                self.tidy_lineup();
                Ok(())
            }
            Edit::SetGain { place, db } => {
                if !self.mics.contains(&place.mic) {
                    return Err(RosterError::Missing(place.mic));
                }
                let role = self.role_mut(&place.person, &place.role)?;
                match db {
                    Some(db) if is_gain(db) => role.set_gain(&place.mic, db, now),
                    Some(_) => return Err(RosterError::BadGain),
                    None => role.gains.retain(|gain| gain.mic != place.mic),
                }
                Ok(())
            }
            Edit::Restore { place, version } => {
                let missing = || RosterError::Missing("That version".to_owned());
                let role = self.role_mut(&place.person, &place.role)?;
                let own = role.own.iter_mut().find(|own| own.mic == place.mic);
                let strip = own.map(|own| &mut own.strip).or(role.strip.as_mut());
                let strip = strip.ok_or_else(missing)?;
                if version >= strip.earlier.len() {
                    return Err(missing());
                }
                let version = strip.earlier.remove(version);
                strip.replace(version);
                Ok(())
            }
            Edit::Assign { channel, place } => {
                let index = channel.checked_sub(1).ok_or(RosterError::BadChannel)?;
                *self.lineup.get_mut(index).ok_or(RosterError::BadChannel)? = place;
                self.tidy_lineup();
                Ok(())
            }
        }
    }

    fn person(&mut self, name: &str) -> Result<&mut Person, RosterError> {
        let found = self.people.iter_mut().find(|person| person.name == name);
        found.ok_or_else(|| RosterError::Missing(name.to_owned()))
    }

    fn rename(&mut self, entry: Entry, name: String) -> Result<(), RosterError> {
        match entry {
            Entry::Mic { mic } => {
                let found = self.mics.iter_mut().find(|m| **m == mic);
                *found.ok_or_else(|| RosterError::Missing(mic.clone()))? = name.clone();
                check_names(self.mics.iter())?;
                let roles = self.people.iter_mut().flat_map(|person| &mut person.roles);
                let used = roles.flat_map(|role| {
                    let own = role.own.iter_mut().map(|own| &mut own.mic);
                    own.chain(role.gains.iter_mut().map(|gain| &mut gain.mic))
                });
                let used = used.chain(self.lineup.iter_mut().map(|place| &mut place.mic));
                used.filter(|used| **used == mic).for_each(|used| used.clone_from(&name));
            }
            Entry::Person { person } => {
                self.person(&person)?.name.clone_from(&name);
                check_names(self.people.iter().map(|person| &person.name))?;
                for place in self.lineup.iter_mut().filter(|place| place.person == person) {
                    place.person.clone_from(&name);
                }
            }
            Entry::Role { person, role } => {
                self.role_mut(&person, &role)?.name.clone_from(&name);
                check_names(self.person(&person)?.roles.iter().map(|role| &role.name))?;
                let same = |place: &&mut Place| place.person == person && place.role == role;
                for place in self.lineup.iter_mut().filter(same) {
                    place.role.clone_from(&name);
                }
            }
        }
        Ok(())
    }

    fn remove(&mut self, entry: &Entry) {
        match entry {
            Entry::Mic { mic } => {
                self.mics.retain(|m| m != mic);
                for role in self.people.iter_mut().flat_map(|person| &mut person.roles) {
                    role.own.retain(|own| own.mic != *mic);
                    role.gains.retain(|gain| gain.mic != *mic);
                }
            }
            Entry::Person { person } => self.people.retain(|p| p.name != *person),
            Entry::Role { person, role } => {
                if let Ok(person) = self.person(person) {
                    person.roles.retain(|r| r.name != *role);
                }
            }
        }
    }
}
