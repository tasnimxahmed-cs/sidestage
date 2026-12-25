//! What a file would change on the mixer, before anything is sent.
//!
//! [`changes`] lists every difference. Which of them to send is a separate choice,
//! so [`warnings`] looks at whatever list it is given: a whole scene, one preset, or
//! a scene with some parts left out. [`stages`] puts the chosen changes in an order
//! that is safe to send to a mixer that people are listening to.

use serde::Serialize;

use crate::format::Format;
use crate::layout;
use crate::{Document, Value};

/// The parts of a mix that can be sent or left out on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// Names and colors.
    Names,
    /// Preamp gain, and the trims of line inputs and USB returns.
    Gain,
    Phantom,
    /// Low cut and polarity.
    LowCut,
    Gate,
    Eq,
    Compressor,
    /// Faders, pan, and whether a strip feeds main.
    Faders,
    /// Strips switched on or off, and the mute groups' switches.
    Mutes,
    Sends,
    /// Which DCAs and mute groups a strip belongs to.
    Groups,
    /// The four effects, and which strips use one as an insert.
    Effects,
    /// What feeds each channel and output.
    Routing,
    /// Links, solo and automix.
    Settings,
}

/// One value that would change.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub address: String,
    pub part: Part,
    /// `None` if the mixer has not reported it, or if it belonged to another effect.
    pub before: Option<Value>,
    pub after: Value,
    /// Both as X AIR Edit spells them.
    pub before_text: Option<String>,
    pub after_text: String,
}

/// Something that could be dangerous. Gains are in dB.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Warning {
    GainRises {
        input: usize,
        /// `None` if the mixer has not reported it: the rise is then unknown.
        from: Option<f64>,
        to: f64,
        heard_on: Listeners,
    },
    /// A channel would listen to another input whose gain is much higher.
    LouderInput {
        channel: usize,
        from_input: usize,
        to_input: usize,
        from: f64,
        to: f64,
    },
    PhantomTurnsOn {
        input: usize,
        heard_on: Listeners,
    },
}

/// The channels fed by an input. One input can feed many.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listeners {
    pub channels: Vec<usize>,
    /// Whether any of them would be unmuted.
    pub any_open: bool,
}

/// A rise of more than this is worth stopping for.
const SAFE_RISE_DB: f64 = 6.0;
const INPUTS: usize = 24;
const CHANNELS: usize = 16;

/// Every difference between a file and the mixer, in the order of the file.
///
/// `target` is the channel a preset goes to, such as `/ch/04`. It is not used for
/// scenes. `read` gives the mixer's present value; it can also be another file's.
pub fn changes(
    document: &Document,
    target: &str,
    read: impl Fn(&str) -> Option<Value>,
) -> Vec<Change> {
    let prefix = match document.kind() {
        crate::Kind::Scene => "",
        crate::Kind::ChannelPreset => target,
    };
    let mut changes = Vec::new();
    for entry in document.entries() {
        let address = format!("{prefix}{}", entry.address);
        // Written and read again, so that both are on the mixer's own steps.
        let Some(after_text) = entry.format.write(&entry.value) else { continue };
        let present = if effect_differs(document, &address, &read) { None } else { read(&address) };
        let before_text = present.as_ref().and_then(|value| entry.format.write(value));
        if before_text.as_ref() == Some(&after_text) {
            continue;
        }
        changes.push(Change {
            part: part_of(&address),
            address,
            before: present.filter(|_| before_text.is_some()),
            after: entry.value,
            before_text: before_text.map(|text| text.trim_start().to_owned()),
            after_text: after_text.trim_start().to_owned(),
        });
    }
    changes
}

/// An input's gain as a change, or `None` if it is there already. No file of one channel holds a gain,
/// because it belongs to the input and not to the channel.
pub fn gain_change(input: usize, db: f64, read: impl Fn(&str) -> Option<Value>) -> Option<Change> {
    let address = format!("/headamp/{input:02}/gain");
    let format = layout::scene().format(&address)?;
    let after = format.parse(&format!("{db:+.1}"))?;
    let after_text = format.write(&after)?;
    let before = read(&address);
    let before_text = before.as_ref().and_then(|value| format.write(value));
    (before_text.as_ref() != Some(&after_text)).then(|| Change {
        address,
        part: Part::Gain,
        before: before.filter(|_| before_text.is_some()),
        after,
        before_text: before_text.map(|text| text.trim_start().to_owned()),
        after_text: after_text.trim_start().to_owned(),
    })
}

/// Checks the changes that are about to be sent.
pub fn warnings(changes: &[Change], read: impl Fn(&str) -> Option<Value>) -> Vec<Warning> {
    let after = |address: &str| {
        let change = changes.iter().find(|change| change.address == address);
        change.map(|change| change.after.clone()).or_else(|| read(address))
    };
    // A channel switched to its USB return does not hear its input. Counting it
    // anyway can only warn too often, never too little.
    let source = |channel: usize, value: &dyn Fn(&str) -> Option<Value>| match value(&format!(
        "/ch/{channel:02}/config/insrc"
    )) {
        Some(Value::Int(index)) => usize::try_from(index).ok().map(|i| i + 1).filter(|i| *i <= 18),
        _ => None,
    };
    let heard_on = |input: usize| {
        let channels: Vec<usize> =
            (1..=CHANNELS).filter(|n| source(*n, &after) == Some(input)).collect();
        let open = |n: &usize| after(&format!("/ch/{n:02}/mix/on")) == Some(Value::Int(1));
        Listeners { any_open: channels.iter().any(open), channels }
    };
    let changed = |address: &str| changes.iter().any(|change| change.address == address);

    let mut found = Vec::new();
    let mut risen = Vec::new();
    for input in 1..=INPUTS {
        let gain = format!("/headamp/{input:02}/gain");
        if changed(&gain)
            && let Some(to) = decibels(&gain, after(&gain))
        {
            let from = decibels(&gain, read(&gain));
            if from.is_none_or(|from| to - from > SAFE_RISE_DB) {
                risen.push(input);
                found.push(Warning::GainRises { input, from, to, heard_on: heard_on(input) });
            }
        }
        let phantom = format!("/headamp/{input:02}/phantom");
        if changed(&phantom) && after(&phantom) == Some(Value::Int(1)) {
            found.push(Warning::PhantomTurnsOn { input, heard_on: heard_on(input) });
        }
    }
    for channel in 1..=CHANNELS {
        let (Some(from_input), Some(to_input)) = (source(channel, &read), source(channel, &after))
        else {
            continue;
        };
        if from_input == to_input || risen.contains(&to_input) {
            continue;
        }
        let (old, new) =
            (format!("/headamp/{from_input:02}/gain"), format!("/headamp/{to_input:02}/gain"));
        if let (Some(from), Some(to)) = (decibels(&old, read(&old)), decibels(&new, after(&new)))
            && to - from > SAFE_RISE_DB
        {
            found.push(Warning::LouderInput { channel, from_input, to_input, from, to });
        }
    }
    found
}

/// Changes that can be sent together, once every earlier stage has arrived.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub changes: Vec<Change>,
    /// If one of these does not arrive, nothing after it may be sent: a gain must
    /// not go up on a channel that should have been muted first.
    pub must_arrive: bool,
}

/// Sorts changes so that the mix only gets quieter until everything is in place:
/// mute, turn down, change, turn up, unmute.
pub fn stages(changes: Vec<Change>) -> Vec<Stage> {
    let mut sorted: [Vec<Change>; STEPS] = Default::default();
    for change in changes {
        sorted[step(&change)].push(change);
    }
    sorted
        .into_iter()
        .enumerate()
        .filter(|(_, changes)| !changes.is_empty())
        .map(|(step, changes)| Stage { changes, must_arrive: step <= TURN_DOWN })
        .collect()
}

const MUTE: usize = 0;
const TURN_DOWN: usize = 1;
/// Links and effect types: changing one can change other values by itself.
const STRUCTURE: usize = 2;
const CHANGE: usize = 3;
const TURN_UP_GAIN: usize = 4;
/// Groups come late because leaving one can make a strip louder.
const TURN_UP: usize = 5;
const UNMUTE: usize = 6;
const STEPS: usize = 7;

fn step(change: &Change) -> usize {
    let lower = match (&change.before, &change.after) {
        (Some(Value::Float(before)), Value::Float(after)) => after < before,
        (Some(Value::Int(before)), Value::Int(after)) => after < before,
        // An unknown value might be going up.
        _ => false,
    };
    match change.part {
        Part::Mutes => {
            // A strip is on at 1, but a mute group mutes at 1.
            let mutes = if change.address.starts_with("/config/mute/") {
                change.after == Value::Int(1)
            } else {
                change.after == Value::Int(0)
            };
            if mutes { MUTE } else { UNMUTE }
        }
        Part::Gain | Part::Phantom | Part::Faders | Part::Sends if lower => TURN_DOWN,
        Part::Gain | Part::Phantom => TURN_UP_GAIN,
        Part::Faders | Part::Sends | Part::Groups => TURN_UP,
        Part::Effects if change.address.ends_with("/type") => STRUCTURE,
        Part::Settings if change.address.contains("link") => STRUCTURE,
        _ => CHANGE,
    }
}

/// A gain in dB, rounded to the mixer's steps.
pub fn decibels(address: &str, value: Option<Value>) -> Option<f64> {
    layout::scene().format(address)?.unit(&value?)
}

/// Whether an effect setting now belongs to another type of effect than the file's.
fn effect_differs(
    document: &Document,
    address: &str,
    read: impl Fn(&str) -> Option<Value>,
) -> bool {
    address.split_once("/par/").is_some_and(|(slot, _)| {
        let kind = format!("{slot}/type");
        read(&kind) != document.get(&kind)
    })
}

/// Which part of the mix a parameter belongs to.
pub fn part_of(address: &str) -> Part {
    let mut words = address.split('/').skip(1);
    let first = words.next().unwrap_or_default();
    match first {
        "headamp" if address.ends_with("/phantom") => return Part::Phantom,
        "headamp" => return Part::Gain,
        "routing" => return Part::Routing,
        "fx" => return Part::Effects,
        "config" if address.starts_with("/config/mute/") => return Part::Mutes,
        "config" => return Part::Settings,
        // Main is the only strip without a number.
        "lr" => {}
        _ => {
            words.next();
        }
    }
    let (section, leaf) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    match (section, leaf) {
        ("config", "name" | "color") => Part::Names,
        ("config", _) | ("preamp", "rtnsw") => Part::Routing,
        ("preamp", "rtntrim") => Part::Gain,
        ("preamp", _) => Part::LowCut,
        ("gate", _) => Part::Gate,
        ("dyn", _) => Part::Compressor,
        ("eq" | "geq", _) => Part::Eq,
        ("insert", _) => Part::Effects,
        ("grp", _) => Part::Groups,
        // DCAs have these without `mix` in front.
        ("mix", "on") | ("on", _) => Part::Mutes,
        ("mix", "fader" | "pan" | "lr") | ("fader", _) => Part::Faders,
        ("mix", _) => Part::Sends,
        _ => Part::Settings,
    }
}

impl Format {
    /// The value in the unit people read, such as dB or Hz, on the mixer's steps.
    pub fn unit(self, value: &Value) -> Option<f64> {
        let (Self::Number { law, steps, .. }, Value::Float(position)) = (self, value) else {
            return None;
        };
        let last = f64::from(steps - 1);
        (0.0..=1.0)
            .contains(position)
            .then(|| law.unit((f64::from(*position) * last).round() / last))
    }
}
