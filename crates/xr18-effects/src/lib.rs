//! The mixer's effects: every type, and what each of its settings means.
//!
//! The mixer has four effect slots with 64 numbered settings each. A setting is only
//! a position from 0 to 1, or a place in a list, and which one depends on the type
//! of effect in the slot. This table is what gives them a name, a range and a unit.
//! Files, checking, the pretend mixer and the interface all use it.
//!
//! Ranges, steps and starting values come from Behringer's "X AIR Mixer Series Remote
//! Control Protocol", their order, decimals and words from X AIR Edit 1.8. Where the two disagree,
//! X AIR Edit is followed, because it writes the files.

mod table;

use serde::Serialize;

pub use table::EFFECTS;

/// A type of effect.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    /// What the mixer and its files call it.
    pub code: &'static str,
    pub name: &'static str,
    pub group: Group,
    /// What it is for, in a few words.
    pub about: &'static str,
    settings: &'static [Setting],
    /// The settings are there twice: first for side A, then the same again for side B.
    twice: bool,
}

/// How the interface sorts the types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Group {
    Reverb,
    Delay,
    Combined,
    Modulation,
    Pitch,
    Eq,
    Dynamics,
    Tone,
    Drive,
}

/// The half of an effect a setting belongs to. As an insert, each half can work on
/// a different strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Side {
    Both,
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Setting {
    pub label: &'static str,
    /// Heading it is shown under. Empty for the ones that matter most.
    pub section: &'static str,
    pub side: Side,
    /// Where it starts, in its own unit or as a place in the list.
    pub start: f64,
    #[serde(flatten)]
    pub shape: Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// The mixer holds a position from 0.0 to 1.0.
    Number(Number),
    /// The mixer holds a place in this list, counted from 0.
    Choice {
        /// As written in files. `2POL|OFF` means that both are read and the first is
        /// written: the mixer and X AIR Edit do not always use the same word.
        words: &'static [&'static str],
        names: &'static [&'static str],
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Number {
    pub min: f64,
    pub max: f64,
    pub steps: u16,
    /// Each step multiplies instead of adding.
    pub log: bool,
    pub unit: &'static str,
    pub decimals: u8,
    /// Decimals from 1000 up, where files say `5k74`. `None` if they never do.
    pub kilo: Option<u8>,
    /// Always written with a sign.
    pub signed: bool,
}

/// A value of a setting, as the mixer holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Position {
    Float(f32),
    Int(i32),
}

impl Effect {
    pub fn len(&self) -> usize {
        self.settings.len() * if self.twice { 2 } else { 1 }
    }

    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }

    /// A setting by its place, counted from 0. `None` if this effect has fewer.
    pub fn setting(&self, index: usize) -> Option<Setting> {
        let count = self.settings.len();
        let (place, side) = match index {
            i if !self.twice => (i, None),
            i if i < count => (i, Some(Side::A)),
            i => (i - count, Some(Side::B)),
        };
        let setting = *self.settings.get(place)?;
        Some(Setting { side: side.unwrap_or(setting.side), ..setting })
    }

    pub fn settings(&self) -> impl Iterator<Item = Setting> + '_ {
        (0..self.len()).filter_map(|i| self.setting(i))
    }
}

impl Setting {
    /// Where the setting starts, as the mixer holds it.
    pub fn initial(&self) -> Position {
        match self.shape {
            Shape::Number(number) => Position::Float(number.position(self.start)),
            Shape::Choice { .. } => Position::Int(self.start as i32),
        }
    }

    /// Turns a plain number into what the mixer expects here, or `None` if it does not
    /// fit. The interface cannot tell 1 from 1.0, but to the mixer they are different.
    pub fn fit(&self, value: f64) -> Option<Position> {
        match self.shape {
            Shape::Number(_) => {
                (0.0..=1.0).contains(&value).then_some(Position::Float(value as f32))
            }
            Shape::Choice { names, .. } => {
                let valid = value.fract() == 0.0 && value >= 0.0 && value < names.len() as f64;
                valid.then_some(Position::Int(value as i32))
            }
        }
    }
}

impl Number {
    /// The nearest step to a value in the setting's unit, from 0.0 to 1.0.
    fn position(&self, unit: f64) -> f32 {
        let position = if self.log {
            (unit / self.min).ln() / (self.max / self.min).ln()
        } else {
            (unit - self.min) / (self.max - self.min)
        };
        let last = f64::from(self.steps - 1);
        ((position * last).round().clamp(0.0, last) / last) as f32
    }
}

/// The type at a place in the mixer's own order.
pub fn effect(index: i32) -> Option<&'static Effect> {
    EFFECTS.get(usize::try_from(index).ok()?)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Read from X AIR Edit 1.8.1 by letting it connect to a pretend mixer. A wrong place
    /// here would load another effect than the one on screen.
    #[test]
    fn every_type_is_described_in_the_mixers_order() {
        let order = "HALL AMBI RPLT ROOM CHAM PLAT VREV VRM GATE RVRS DLY 3TAP 4TAP CRS FLNG \
                     PHAS DIMC FILT ROTA PAN SUB D/RV CR/R FL/R D/CR D/FL MODD GEQ2 GEQ TEQ2 TEQ \
                     DES2 DES P1A P1A2 PQ5 PQ5S WAVD LIM CMB CMB2 FAC FAC1M FAC2 LEC LEC2 ULC \
                     ULC2 ENH2 ENH EXC2 EXC IMG EDI SON AMP2 AMP DRV2 DRV PIT2 PIT";
        let codes: Vec<&str> = EFFECTS.iter().map(|e| e.code).collect();
        assert_eq!(codes, order.split_whitespace().collect::<Vec<_>>());
        let names: HashSet<&str> = EFFECTS.iter().map(|e| e.name).collect();
        assert_eq!(names.len(), 61);
    }

    /// X AIR Edit loses the second half if there are two switches.
    #[test]
    fn mid_and_side_share_one_switch() {
        let effect = EFFECTS.iter().find(|e| e.code == "FAC1M").unwrap();
        let sides: Vec<Side> = effect.settings().map(|s| s.side).collect();
        assert_eq!(sides[0], Side::Both);
        assert!(sides[1..7].iter().all(|s| *s == Side::A));
        assert!(sides[7..].iter().all(|s| *s == Side::B));
    }

    #[test]
    fn effects_have_as_many_settings_as_documented() {
        let counts = [
            12, 10, 16, 16, 16, 12, 10, 13, 10, 9, 12, 15, 15, 11, 12, 12, 7, 14, 8, 9, 10, 12, 12,
            12, 12, 12, 13, 64, 32, 64, 32, 6, 6, 11, 22, 9, 18, 6, 8, 29, 58, 7, 13, 14, 5, 10, 6,
            12, 16, 9, 14, 7, 7, 8, 8, 18, 9, 20, 10, 12, 6,
        ];
        for (effect, count) in EFFECTS.iter().zip(counts) {
            assert_eq!(effect.settings().count(), count, "{}", effect.code);
        }
    }

    #[test]
    fn every_setting_makes_sense() {
        for effect in EFFECTS {
            let mut seen = HashSet::new();
            for s in effect.settings() {
                let name = format!("{} {}", effect.code, s.label);
                assert!(seen.insert((s.label, s.section, format!("{:?}", s.side))), "{name} twice");
                match s.shape {
                    Shape::Number(n) => {
                        assert!(n.steps > 1 && n.min < n.max && (!n.log || n.min > 0.0), "{name}");
                        assert!((n.min..=n.max).contains(&s.start), "{name}");
                    }
                    Shape::Choice { words, names } => {
                        assert!(words.len() == names.len() && names.len() > 1, "{name}");
                        assert!(s.start >= 0.0 && s.start < names.len() as f64, "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn values_get_the_kind_the_mixer_expects() {
        let sub = effect(20).unwrap();
        let (on, dry) = (sub.setting(5).unwrap(), sub.setting(7).unwrap());
        assert_eq!((on.label, on.side), ("On", Side::B));
        assert_eq!(on.fit(1.0), Some(Position::Int(1)));
        assert_eq!(on.fit(0.5), None);
        assert_eq!(on.fit(2.0), None);
        assert_eq!(dry.fit(1.0), Some(Position::Float(1.0)));
        assert_eq!(dry.fit(2.0), None);
        assert_eq!(dry.fit(f64::NAN), None);
        assert_eq!(sub.setting(10), None);
    }

    #[test]
    fn the_interface_has_this_table() {
        let exported = include_str!("../../../src/lib/effects.json");
        let current = serde_json::to_string(EFFECTS).unwrap();
        assert!(exported.trim_end() == current, "Run `npm run fixture`.");
    }
}
