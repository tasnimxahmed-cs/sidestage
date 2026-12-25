//! An open file.

use std::collections::HashMap;
use std::ops::Range;

use thiserror::Error;

use crate::Value;
use crate::effects;
use crate::format::Format;
use crate::layout::{self, Layout, Node};

/// Real scenes are about 22 KB. This only stops something absurd from being read.
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The whole mixer.
    Scene,
    /// One channel. Its addresses have no `/ch/01` in front.
    ChannelPreset,
}

impl Kind {
    pub fn layout(self) -> &'static Layout {
        match self {
            Self::Scene => layout::scene(),
            Self::ChannelPreset => layout::channel_preset(),
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FileError {
    #[error("This file is empty.")]
    Empty,
    #[error("This file is far too large to be a scene or a preset.")]
    TooLarge,
    #[error(
        "This is a hidden file that macOS makes, not a scene. Open the one without \"._\" at the \
         start of its name."
    )]
    MacCompanion,
    #[error("This is not a scene or preset from X AIR Edit.")]
    NotText,
    #[error("Line {line}: {problem}")]
    Line { line: usize, problem: LineProblem },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LineProblem {
    #[error("\"{0}\" is not something an XR18 file can contain.")]
    Unknown(String),
    #[error("{path} should have {expected} values but has {found}.")]
    Count { path: String, expected: usize, found: usize },
    #[error("\"{found}\" is not valid for {address}. It should be {expected}.")]
    Value { address: String, found: String, expected: String },
    #[error("{path} is already on line {first}.")]
    Repeated { path: String, first: usize },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    #[error("{0} is not in this file.")]
    NotInFile(String),
    #[error("That value does not fit {0}.")]
    BadValue(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BuildError {
    #[error("The mixer has not reported {0} yet.")]
    Missing(String),
    #[error("The mixer reported a value for {0} that does not fit in a file.")]
    BadValue(String),
}

/// One value in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub address: &'static str,
    pub format: Format,
    pub value: Value,
}

#[derive(Debug, Clone)]
struct Line {
    /// Exactly as read, with its line ending.
    raw: String,
    /// Position in the layout. Blank lines have none.
    node: Option<usize>,
}

impl Line {
    fn text(&self) -> &str {
        self.raw.trim_end_matches(['\r', '\n'])
    }
}

/// A scene or preset. Lines that are not edited keep their exact bytes.
#[derive(Debug, Clone)]
pub struct Document {
    kind: Kind,
    lines: Vec<Line>,
    /// Layout position to line position.
    found: HashMap<usize, usize>,
}

impl Document {
    /// Reads a file and checks every value in it.
    pub fn parse(bytes: &[u8]) -> Result<Self, FileError> {
        if bytes.len() > MAX_BYTES {
            return Err(FileError::TooLarge);
        }
        if bytes.starts_with(&[0x00, 0x05, 0x16, 0x07]) {
            return Err(FileError::MacCompanion);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| FileError::NotText)?;
        if text.contains('\0') {
            return Err(FileError::NotText);
        }
        let first = text.lines().find(|l| !l.trim().is_empty()).ok_or(FileError::Empty)?;
        // The two kinds share no paths, so the first line settles which this is.
        let kind = if layout::channel_preset().node(path_of(first)).is_some() {
            Kind::ChannelPreset
        } else {
            Kind::Scene
        };

        let mut document = Self { kind, lines: Vec::new(), found: HashMap::new() };
        for (i, raw) in text.split_inclusive('\n').enumerate() {
            let line = Line { raw: raw.to_owned(), node: None };
            let node = document.locate(line.text(), i).map_err(|p| at(i, p))?;
            document.lines.push(Line { node, ..line });
        }
        // Separate, because an effect's settings depend on another line.
        for (i, line) in document.lines.iter().enumerate() {
            document.check(line).map_err(|p| at(i, p))?;
        }
        Ok(document)
    }

    /// Writes a complete file from values, such as those read from the mixer.
    pub fn build(kind: Kind, read: impl Fn(&str) -> Option<Value>) -> Result<Self, BuildError> {
        let mut document = Self { kind, lines: Vec::new(), found: HashMap::new() };
        for (i, node) in kind.layout().nodes.iter().enumerate().filter(|(_, n)| !n.optional) {
            let mut raw = node.path.clone();
            // Not `effect`: there is no line to look at yet.
            let effect = document.effect_type(node);
            for field in &node.fields {
                raw.push(' ');
                let Some(format) = effect.resolve(field.format) else {
                    raw.push('0');
                    continue;
                };
                let value = read(&field.address)
                    .ok_or_else(|| BuildError::Missing(field.address.clone()))?;
                let text = format
                    .write(&value)
                    .ok_or_else(|| BuildError::BadValue(field.address.clone()))?;
                raw.push_str(&text);
            }
            raw.push('\n');
            document.found.insert(i, document.lines.len());
            document.lines.push(Line { raw, node: Some(i) });
        }
        Ok(document)
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.lines.iter().flat_map(|line| line.raw.bytes()).collect()
    }

    /// Every value the mixer understands, in file order. Settings of effects that
    /// could not be read are left out: see [`Self::unread_effects`].
    pub fn values(&self) -> Vec<(&'static str, Value)> {
        self.entries().into_iter().map(|entry| (entry.address, entry.value)).collect()
    }

    /// The same as [`Self::values`], with how each one is spelled.
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        for line in &self.lines {
            let Some(node) = self.node_of(line) else { continue };
            let effect = self.effect(node);
            for (field, span) in node.fields.iter().zip(spans(line.text())) {
                let word = line.raw[span].trim_start();
                let Some(format) = effect.resolve(field.format) else { continue };
                if let Some(value) = format.parse(word) {
                    entries.push(Entry { address: &field.address, format, value });
                }
            }
        }
        entries
    }

    pub fn get(&self, address: &str) -> Option<Value> {
        let (node, field) = self.kind.layout().field(address)?;
        let line = &self.lines[*self.found.get(&node)?];
        let node = &self.kind.layout().nodes[node];
        let format = self.effect(node).resolve(node.fields[field].format)?;
        format.parse(line.raw[spans(line.text()).nth(field)?].trim_start())
    }

    /// Changes one value. Everything else on its line stays as it was.
    pub fn set(&mut self, address: &str, value: &Value) -> Result<(), EditError> {
        let missing = || EditError::NotInFile(address.to_owned());
        let (node, field) = self.kind.layout().field(address).ok_or_else(missing)?;
        let line = *self.found.get(&node).ok_or_else(missing)?;
        let node = &self.kind.layout().nodes[node];
        let format = node.fields[field].format;
        let format = self.effect(node).resolve(format).ok_or_else(missing)?;
        let text = format.write(value).ok_or_else(|| EditError::BadValue(address.to_owned()))?;
        let span = spans(self.lines[line].text()).nth(field).ok_or_else(missing)?;
        let is_new =
            format.parse(self.lines[line].raw[span.clone()].trim_start()).as_ref() != Some(value);
        self.lines[line].raw.replace_range(span, &text);
        if let (Format::Choice(effects::TYPES), Value::Int(kind)) = (format, value)
            && is_new
        {
            self.reset_effect(&format!("{}/par", node.path), *kind);
        }
        Ok(())
    }

    /// Gives an effect the settings its new type starts with. The old ones would
    /// suddenly mean something else.
    fn reset_effect(&mut self, path: &str, kind: i32) {
        let Some(node) = self.kind.layout().node(path) else { return };
        let (Some(line), Some(formats)) = (self.found.get(&node), effects::settings(kind)) else {
            return;
        };
        let values = effects::initial(kind).unwrap_or_default();
        let mut text = path.to_owned();
        for i in 0..self.kind.layout().nodes[node].fields.len() {
            let written = formats.get(i).zip(values.get(i)).and_then(|(f, v)| f.write(v));
            text.push(' ');
            text.push_str(written.as_deref().unwrap_or("0"));
        }
        let old = self.lines[*line].text().len();
        self.lines[*line].raw.replace_range(..old, &text);
    }

    /// Lines a complete file should have. X AIR Edit reportedly refuses a scene
    /// when any are missing.
    pub fn missing_lines(&self) -> Vec<&'static str> {
        let nodes = self.kind.layout().nodes.iter().enumerate();
        nodes
            .filter(|(i, node)| !node.optional && !self.found.contains_key(i))
            .map(|(_, node)| node.path.as_str())
            .collect()
    }

    /// The slot and type of each effect with a setting that could not be read. Its
    /// line is kept exactly as it was.
    pub fn unread_effects(&self) -> Vec<(&'static str, &'static str)> {
        let nodes = self.lines.iter().filter_map(|line| self.node_of(line));
        nodes
            .filter_map(|node| match self.effect(node) {
                Effect::Unread { slot, kind } => Some((slot, kind)),
                _ => None,
            })
            .collect()
    }

    /// Finds a line's place in the layout and notes it.
    fn locate(&mut self, text: &str, line: usize) -> Result<Option<usize>, LineProblem> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let path = path_of(text);
        let node =
            self.kind.layout().node(path).ok_or_else(|| LineProblem::Unknown(shorten(path)))?;
        if let Some(first) = self.found.insert(node, line) {
            return Err(LineProblem::Repeated { path: path.into(), first: first + 1 });
        }
        Ok(Some(node))
    }

    fn check(&self, line: &Line) -> Result<(), LineProblem> {
        let Some(node) = self.node_of(line) else { return Ok(()) };
        let words: Vec<&str> = spans(line.text()).map(|span| line.raw[span].trim_start()).collect();
        if words.len() != node.fields.len() {
            return Err(LineProblem::Count {
                path: node.path.clone(),
                expected: node.fields.len(),
                found: words.len(),
            });
        }
        for (field, word) in node.fields.iter().zip(words) {
            // One odd word in an effect is no reason to refuse a whole mix: see `effect`.
            let Some(format) = Effect::None.resolve(field.format) else { continue };
            if format.parse(word).is_none() {
                return Err(LineProblem::Value {
                    address: field.address.clone(),
                    found: shorten(word),
                    expected: format.describe(),
                });
            }
        }
        Ok(())
    }

    fn node_of(&self, line: &Line) -> Option<&'static Node> {
        line.node.map(|i| &self.kind.layout().nodes[i])
    }

    /// What the settings on a line mean, if it is an effect's settings line.
    fn effect(&self, node: &'static Node) -> Effect {
        let effect = self.effect_type(node);
        let Effect::Known { slot, kind, settings } = effect else { return effect };
        let line = self.kind.layout().node(&node.path).and_then(|i| self.found.get(&i));
        let Some(line) = line.map(|i| &self.lines[*i]) else { return effect };
        let words = spans(line.text()).map(|span| line.raw[span].trim_start());
        let readable = settings.iter().zip(words).all(|(f, word)| f.parse(word).is_some());
        if readable { effect } else { Effect::Unread { slot, kind } }
    }

    /// The same, going only by the type of the effect.
    fn effect_type(&self, node: &'static Node) -> Effect {
        let Some(parent) = node.path.strip_suffix("/par") else { return Effect::None };
        let slot = parent.trim_start_matches("/fx/");
        let kind = match self.get(&format!("{parent}/type")) {
            Some(Value::Int(kind)) => kind,
            _ => return Effect::Unread { slot, kind: "of an unknown type" },
        };
        match (xr18_effects::effect(kind), effects::settings(kind)) {
            (Some(effect), Some(settings)) => Effect::Known { slot, kind: effect.name, settings },
            _ => Effect::Unread { slot, kind: "of an unknown type" },
        }
    }
}

#[derive(Clone, Copy)]
enum Effect {
    /// This line does not hold effect settings.
    None,
    Known {
        slot: &'static str,
        kind: &'static str,
        settings: &'static [Format],
    },
    /// A word on the line is not something this setting can be.
    Unread {
        slot: &'static str,
        kind: &'static str,
    },
}

impl Effect {
    /// Replaces "effect setting 3" with what it is for this effect. `None` if the
    /// effect has no such setting, or could not be read.
    fn resolve(self, format: Format) -> Option<Format> {
        match (format, self) {
            (Format::EffectSetting(i), Self::Known { settings, .. }) => settings.get(i).copied(),
            (Format::EffectSetting(_), _) => None,
            _ => Some(format),
        }
    }
}

fn at(index: usize, problem: LineProblem) -> FileError {
    FileError::Line { line: index + 1, problem }
}

fn path_of(line: &str) -> &str {
    line.split(' ').next().unwrap_or_default()
}

/// Where each value is on a line, including any padding in front of it but not
/// the one space that separates it from the value before.
fn spans(line: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut end = path_of(line).len();
    std::iter::from_fn(move || {
        let start = end + 1;
        let word = start + line.get(start..)?.find(|c| c != ' ')?;
        end = if line[word..].starts_with('"') {
            // A line has one name at most, so its last quote closes it. This way a
            // quote inside a name does no harm.
            line.rfind('"').filter(|quote| *quote > word)? + 1
        } else {
            line[word..].find(' ').map_or(line.len(), |length| word + length)
        };
        Some(start..end)
    })
}

/// Keeps error messages readable when a file is full of junk.
fn shorten(text: &str) -> String {
    const LONGEST: usize = 40;
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    let mut short: String = text.chars().take(LONGEST).map(clean).collect();
    if text.chars().count() > LONGEST {
        short.push('…');
    }
    short
}
