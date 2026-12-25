//! The open file: reading, editing, comparing and saving. No windows or dialogs
//! here, so all of it can be tested.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xair_files::compare::{self, Change, Part, Warning};
use xair_files::{BuildError, Document, EditError, FileError, Kind, Value};
use xr18_core::osc;
use xr18_core::params::{ParamError, fit, registry};
use xr18_core::session::{MixerState, Stage};

/// Where the interface sees a preset while it is edited: as channel 1.
const PRESET_BASE: &str = "/ch/01";
/// One more byte than `Document` accepts, so it can say that a file is too large.
const READ_LIMIT: u64 = 1024 * 1024 + 1;

#[derive(Debug, thiserror::Error)]
pub enum FileProblem {
    #[error("{0} could not be opened. {1}")]
    Unreadable(String, io::Error),
    #[error("{0} was not opened. {1}")]
    Invalid(String, FileError),
    #[error("{0} could not be saved. {1}")]
    Unwritable(String, io::Error),
    #[error("{0} was changed by another program since you opened it. Use Save As to keep both.")]
    ChangedElsewhere(String),
    #[error("{0} already exists. Choose another name.")]
    Exists(String),
    #[error("No file is open.")]
    NoneOpen,
    #[error("Choose a channel from 1 to 16.")]
    BadChannel,
    #[error("The warnings have changed, because the mixer did. Look at them again, then send.")]
    WarningsChanged,
    #[error("{0}")]
    Build(#[from] BuildError),
    #[error("{0}")]
    Edit(#[from] EditError),
    #[error("{0}")]
    Param(#[from] ParamError),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub name: String,
    pub kind: FileKind,
    /// Whether it has unsaved changes.
    pub changed: bool,
    /// Lines a complete file has and this one does not.
    pub missing_lines: usize,
    /// Slot and type of each effect with a setting that could not be read.
    pub unread_effects: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Scene,
    Preset,
}

impl FileKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Scene => "scn",
            Self::Preset => "chn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Difference {
    pub address: String,
    pub part: Part,
    pub before: Option<String>,
    pub after: String,
}

pub struct OpenFile {
    path: Option<PathBuf>,
    name: String,
    document: Document,
    /// The bytes as last read or written. Empty if it was never saved.
    on_disk: Vec<u8>,
    /// What the user was last warned about.
    warned: Vec<Warning>,
}

impl OpenFile {
    pub fn read(path: &Path) -> Result<Self, FileProblem> {
        let name = name_of(path);
        let bytes = read_limited(path).map_err(|e| FileProblem::Unreadable(name.clone(), e))?;
        let document =
            Document::parse(&bytes).map_err(|e| FileProblem::Invalid(name.clone(), e))?;
        let path = Some(path.to_owned());
        Ok(Self { path, name, document, on_disk: bytes, warned: Vec::new() })
    }

    /// A new file with the mixer's present state: all of it, or one channel's.
    pub fn from_mixer(channel: Option<u8>, state: &MixerState) -> Result<Self, FileProblem> {
        let (kind, base, name) = match channel {
            None => (Kind::Scene, String::new(), "New Scene.scn"),
            Some(n) => (Kind::ChannelPreset, channel_base(n)?, "New Channel Strip.chn"),
        };
        let read = |address: &str| mixer_value(state, &format!("{base}{address}"));
        let document = Document::build(kind, read)?;
        let name = name.to_owned();
        Ok(Self { path: None, name, document, on_disk: Vec::new(), warned: Vec::new() })
    }

    pub fn kind(&self) -> FileKind {
        match self.document.kind() {
            Kind::Scene => FileKind::Scene,
            Kind::ChannelPreset => FileKind::Preset,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn changed(&self) -> bool {
        self.document.to_bytes() != self.on_disk
    }

    pub fn info(&self) -> FileInfo {
        let effects = self.document.unread_effects();
        FileInfo {
            name: self.name.clone(),
            kind: self.kind(),
            changed: self.changed(),
            missing_lines: self.document.missing_lines().len(),
            unread_effects: effects.into_iter().map(|(s, k)| (s.into(), k.into())).collect(),
        }
    }

    /// Every value, at the address where the interface looks for it.
    pub fn values(&self) -> Vec<(String, osc::Value)> {
        let base = self.edit_base();
        let values = self.document.values().into_iter();
        values.map(|(address, value)| (format!("{base}{address}"), to_mixer(value))).collect()
    }

    pub fn set(&mut self, address: &str, value: osc::Value) -> Result<(), FileProblem> {
        // The same rules as for the mixer. It also tells 1 from 1.0.
        let value = registry().check(address, value)?;
        let read = |address: &str| self.document.get(address).map(to_mixer);
        let value =
            fit(address, value, read).ok_or_else(|| EditError::BadValue(address.to_owned()))?;
        let own = address
            .strip_prefix(self.edit_base())
            .ok_or_else(|| EditError::NotInFile(address.to_owned()))?;
        Ok(self.document.set(own, &from_mixer(value))?)
    }

    pub fn compare(&self, channel: u8, state: &MixerState) -> Result<Vec<Difference>, FileProblem> {
        Ok(self.changes(channel, state)?.into_iter().map(Difference::from).collect())
    }

    /// What to warn about if only these addresses are sent. Remembers the answer:
    /// [`Self::stages`] refuses if it is no longer true.
    pub fn check(
        &mut self,
        channel: u8,
        chosen: &[String],
        state: &MixerState,
    ) -> Result<Vec<Warning>, FileProblem> {
        let changes = self.chosen(channel, chosen, state)?;
        self.warned = compare::warnings(&changes, |address| mixer_value(state, address));
        Ok(self.warned.clone())
    }

    /// The chosen changes, in a safe order.
    pub fn stages(
        &self,
        channel: u8,
        chosen: &[String],
        state: &MixerState,
    ) -> Result<Vec<Stage>, FileProblem> {
        let changes = self.chosen(channel, chosen, state)?;
        let warnings = compare::warnings(&changes, |address| mixer_value(state, address));
        if warnings != self.warned {
            return Err(FileProblem::WarningsChanged);
        }
        Ok(to_stages(changes))
    }

    /// Saves to where it came from.
    pub fn save(&mut self) -> Result<(), FileProblem> {
        let Some(path) = self.path.clone() else { return Err(FileProblem::NoneOpen) };
        match read_limited(&path) {
            Ok(bytes) if bytes != self.on_disk => {
                Err(FileProblem::ChangedElsewhere(self.name.clone()))
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(FileProblem::Unwritable(self.name.clone(), error))
            }
            _ => self.write(path),
        }
    }

    /// Saves to a place the user chose. They were already asked about replacing it.
    pub fn save_as(&mut self, chosen: PathBuf) -> Result<(), FileProblem> {
        let extension = self.kind().extension();
        if chosen.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
            return self.write(chosen);
        }
        let mut full = chosen.into_os_string();
        full.push(format!(".{extension}"));
        let full = PathBuf::from(full);
        if full.exists() {
            // The dialog asked about the shorter name, not about this one.
            return Err(FileProblem::Exists(name_of(&full)));
        }
        self.write(full)
    }

    fn write(&mut self, path: PathBuf) -> Result<(), FileProblem> {
        let bytes = self.document.to_bytes();
        let name = name_of(&path);
        replace_file(&path, &bytes).map_err(|e| FileProblem::Unwritable(name.clone(), e))?;
        (self.path, self.name, self.on_disk) = (Some(path), name, bytes);
        Ok(())
    }

    fn edit_base(&self) -> &'static str {
        match self.kind() {
            FileKind::Scene => "",
            FileKind::Preset => PRESET_BASE,
        }
    }

    fn changes(&self, channel: u8, state: &MixerState) -> Result<Vec<Change>, FileProblem> {
        let target = match self.kind() {
            FileKind::Scene => String::new(),
            FileKind::Preset => channel_base(channel)?,
        };
        let read = |address: &str| mixer_value(state, address);
        let mut changes = compare::changes(&self.document, &target, read);
        // Another type of effect without its settings would sound wrong.
        for (slot, _) in self.document.unread_effects() {
            let effect = format!("/fx/{slot}/");
            changes.retain(|change| !change.address.starts_with(&effect));
        }
        Ok(changes)
    }

    fn chosen(
        &self,
        channel: u8,
        chosen: &[String],
        state: &MixerState,
    ) -> Result<Vec<Change>, FileProblem> {
        let chosen: HashSet<&str> = chosen.iter().map(String::as_str).collect();
        let mut changes = self.changes(channel, state)?;
        changes.retain(|change| chosen.contains(change.address.as_str()));
        Ok(changes)
    }
}

/// Writes beside the target first and then swaps, so a full disk or a pulled
/// drive never leaves half a file behind.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name(format!(".{}.sidestage-tmp", name_of(path)));
    let write = || -> io::Result<()> {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    };
    write().inspect_err(|_| {
        // Best effort. The error that matters is already in hand.
        let _ = fs::remove_file(&temporary);
    })
}

/// Stages as the connection takes them.
pub fn to_stages(changes: Vec<Change>) -> Vec<Stage> {
    let stages = compare::stages(changes).into_iter().map(|stage| Stage {
        must_arrive: stage.must_arrive,
        values: stage.changes.into_iter().map(|c| (c.address, to_mixer(c.after))).collect(),
    });
    stages.collect()
}

impl From<Change> for Difference {
    fn from(change: Change) -> Self {
        Self {
            address: change.address,
            part: change.part,
            before: change.before_text,
            after: change.after_text,
        }
    }
}

pub fn channel_base(channel: u8) -> Result<String, FileProblem> {
    if (1..=16).contains(&channel) {
        Ok(format!("/ch/{channel:02}"))
    } else {
        Err(FileProblem::BadChannel)
    }
}

pub fn read_limited(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(READ_LIMIT).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn mixer_value(state: &MixerState, address: &str) -> Option<Value> {
    state.values.get(address).cloned().map(from_mixer)
}

fn from_mixer(value: osc::Value) -> Value {
    match value {
        osc::Value::Float(v) => Value::Float(v),
        osc::Value::Int(v) => Value::Int(v),
        osc::Value::Text(v) => Value::Text(v),
    }
}

fn to_mixer(value: Value) -> osc::Value {
    match value {
        Value::Float(v) => osc::Value::Float(v),
        Value::Int(v) => osc::Value::Int(v),
        Value::Text(v) => osc::Value::Text(v),
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
