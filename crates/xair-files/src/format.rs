//! How values are spelled in a file, and how that maps to the mixer's own values.

use crate::Value;

/// How a 0..1 position relates to the unit people read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Law {
    Linear {
        min: f64,
        max: f64,
    },
    Log {
        min: f64,
        max: f64,
    },
    /// Four straight segments from -90 to +10 dB. Position 0 is silence.
    Fader,
}

impl Law {
    pub(crate) fn unit(self, position: f64) -> f64 {
        let p = position;
        match self {
            Self::Linear { min, max } => min + (max - min) * p,
            Self::Log { min, max } => min * (max / min).powf(p),
            Self::Fader if p >= 0.5 => 40.0 * p - 30.0,
            Self::Fader if p >= 0.25 => 80.0 * p - 50.0,
            Self::Fader if p >= 0.0625 => 160.0 * p - 70.0,
            Self::Fader => 480.0 * p - 90.0,
        }
    }

    fn position(self, unit: f64) -> f64 {
        match self {
            Self::Linear { min, max } => (unit - min) / (max - min),
            Self::Log { min, max } => (unit / min).ln() / (max / min).ln(),
            Self::Fader if unit >= -10.0 => (unit + 30.0) / 40.0,
            Self::Fader if unit >= -30.0 => (unit + 50.0) / 80.0,
            Self::Fader if unit >= -60.0 => (unit + 70.0) / 160.0,
            Self::Fader => (unit + 90.0) / 480.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    /// `-20`, or `12.50` with decimals.
    Plain { decimals: usize },
    /// The same, but always with a sign: `+0.0`, `-7.8`.
    Signed { decimals: usize },
    /// Right-aligned, such as the low cut's ` 79`.
    Padded { width: usize },
    /// Signed and right-aligned to 5, used by the automix weight.
    Weight,
    /// Faders and sends: `  -oo`, ` -4.8`, `  0.0`, ` +3.0`.
    Level,
    /// `990.9` below 1000 Hz, then `1k97` or `7k2`. The mixer cuts the last ones
    /// off instead of rounding: 1977.1 Hz is `1k97`.
    Hertz { below: usize, above: usize },
    /// Four characters: `0.02`, `10.0`, ` 502`. Cut off too: 158.9 ms is ` 158`.
    Hold,
    /// `2.0`, but ` 10`.
    Q,
}

/// What one value in a file looks like and means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Number {
        law: Law,
        steps: u16,
        spelling: Spelling,
    },
    /// One of a list of words. The mixer uses the position in the list. `2POL|OFF`
    /// stands for two words: both are read, the first is written.
    Choice(&'static [&'static str]),
    /// A whole number the mixer stores as it is.
    Whole {
        max: i32,
    },
    /// `%0101`. The rightmost digit is group 1.
    Groups,
    Name {
        max_len: usize,
    },
    /// One of the 64 settings of an effect. What it is depends on the effect type.
    EffectSetting(usize),
}

impl Format {
    /// Reads a value, rounded to the nearest step the mixer has.
    /// `None` means the text is not something this value can be.
    pub fn parse(self, text: &str) -> Option<Value> {
        match self {
            Self::Number { law, steps, .. } => {
                if law == Law::Fader && text == "-oo" {
                    return Some(Value::Float(0.0));
                }
                let last = f64::from(steps - 1);
                let step = law.position(parse_number(text)?) * last;
                // Written values are rounded, so allow half a step past each end.
                (step >= -0.5 && step <= last + 0.5)
                    .then(|| Value::Float((step.round().clamp(0.0, last) / last) as f32))
            }
            Self::Choice(options) => {
                let index =
                    options.iter().position(|option| option.split('|').any(|w| w == text))?;
                i32::try_from(index).ok().map(Value::Int)
            }
            Self::Whole { max } => {
                let value = text.parse().ok()?;
                (0..=max).contains(&value).then_some(Value::Int(value))
            }
            Self::Groups => {
                let digits = text.strip_prefix('%')?;
                let valid = digits.len() == 4 && digits.bytes().all(|b| matches!(b, b'0' | b'1'));
                valid.then(|| i32::from_str_radix(digits, 2).ok().map(Value::Int))?
            }
            Self::Name { max_len } => {
                let name = text.strip_prefix('"')?.strip_suffix('"')?;
                (name.len() <= max_len).then(|| Value::Text(name.to_owned()))
            }
            Self::EffectSetting(_) => None,
        }
    }

    /// Spells a value the way X AIR Edit does, including any padding.
    /// `None` means the value does not fit this format.
    pub fn write(self, value: &Value) -> Option<String> {
        match (self, value) {
            (Self::Number { law, steps, spelling }, Value::Float(position)) => {
                if !(0.0..=1.0).contains(position) {
                    return None;
                }
                let last = f64::from(steps - 1);
                let position = (f64::from(*position) * last).round() / last;
                if law == Law::Fader && position == 0.0 {
                    return Some("  -oo".into());
                }
                let unit = law.unit(position);
                let text = spelling.write(unit);
                // The mixer writes 1050 Hz as `1k0`, which would be read as the step
                // below. One more digit keeps what was set.
                match self.parse(text.trim_start()) {
                    Some(Value::Float(read)) if (f64::from(read) - position).abs() * last > 0.5 => {
                        Some(spelling.finer().write(unit))
                    }
                    _ => Some(text),
                }
            }
            (Self::Choice(options), Value::Int(index)) => {
                let option = options.get(usize::try_from(*index).ok()?)?;
                option.split('|').next().map(str::to_owned)
            }
            (Self::Whole { max }, Value::Int(value)) => {
                (0..=max).contains(value).then(|| value.to_string())
            }
            (Self::Groups, Value::Int(value)) => {
                (0..=15).contains(value).then(|| format!("%{value:04b}"))
            }
            (Self::Name { max_len }, Value::Text(name)) => {
                let valid = name.len() <= max_len && !name.chars().any(char::is_control);
                // A quote inside would end the name early for other programs.
                valid.then(|| format!("\"{}\"", name.replace('"', "'")))
            }
            _ => None,
        }
    }

    /// Finishes the sentence "it should be ...".
    pub(crate) fn describe(self) -> String {
        match self {
            Self::Number { law: Law::Fader, .. } => "a level from -oo to +10".into(),
            Self::Number { law: Law::Linear { min, max } | Law::Log { min, max }, .. } => {
                format!("a number from {} to {}", min.min(max), min.max(max))
            }
            Self::Choice(options) if options.len() <= 8 => format!("one of {}", options.join(", ")),
            Self::Choice(options) => format!("a name such as {}", options[..3].join(", ")),
            Self::Whole { max } => format!("a whole number from 0 to {max}"),
            Self::Groups => "a % and four digits, each 0 or 1".into(),
            Self::Name { max_len } => format!("a name in quotes, up to {max_len} characters"),
            Self::EffectSetting(_) => "an effect setting".into(),
        }
    }
}

impl Spelling {
    /// With one more digit, if it has a fixed number of them.
    fn finer(self) -> Self {
        match self {
            Self::Plain { decimals } => Self::Plain { decimals: decimals + 1 },
            Self::Signed { decimals } => Self::Signed { decimals: decimals + 1 },
            Self::Hertz { below, above } => Self::Hertz { below, above: above + 1 },
            other => other,
        }
    }

    fn write(self, unit: f64) -> String {
        match self {
            Self::Plain { decimals } => fixed(unit, decimals, false),
            Self::Signed { decimals } => fixed(unit, decimals, true),
            Self::Padded { width } => format!("{unit:>width$.0}"),
            Self::Weight => format!("{:>5}", fixed(unit, 1, true)),
            Self::Level => {
                let text = fixed(unit, 1, unit >= 0.05);
                format!("{text:>5}")
            }
            Self::Hertz { below, above } => {
                if unit < 1000.0 {
                    return fixed(unit, below, false);
                }
                fixed(cut_off(unit / 1000.0, above), above, false).replace('.', "k")
            }
            Self::Hold => {
                let decimals = match unit {
                    u if u < 10.0 => 2,
                    u if u < 100.0 => 1,
                    _ => 0,
                };
                format!("{:>4.decimals$}", cut_off(unit, decimals))
            }
            Self::Q => format!("{:>3}", fixed(unit, usize::from(unit < 9.95), false)),
        }
    }
}

/// Drops the decimals after the first few.
fn cut_off(unit: f64, decimals: usize) -> f64 {
    let scale = 10_f64.powi(i32::try_from(decimals).unwrap_or(0));
    // The tiny extra keeps an exact 20 from becoming 19.9.
    (unit * scale + 1e-6).floor() / scale
}

/// Rounds without ever producing a negative zero.
fn fixed(unit: f64, decimals: usize, sign: bool) -> String {
    let half = 0.5 / 10_f64.powi(i32::try_from(decimals).unwrap_or(0));
    let unit = if unit.abs() < half { 0.0 } else { unit };
    if sign { format!("{unit:+.decimals$}") } else { format!("{unit:.decimals$}") }
}

/// Reads `-12.5`, `+3`, `5k74` and `20k`. Stricter than Rust's own parser, which
/// also takes `nan`, `inf` and `1e9`.
fn parse_number(text: &str) -> Option<f64> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some((thousands, rest)) = text.split_once('k') {
        if !digits(thousands) || !(rest.is_empty() || digits(rest)) {
            return None;
        }
        return format!("{thousands}.{rest}0").parse::<f64>().ok().map(|k| k * 1000.0);
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let valid = match unsigned.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(unsigned),
    };
    valid.then(|| text.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Format = Format::Number { law: Law::Fader, steps: 161, spelling: Spelling::Level };
    const EQ_HZ: Format = Format::Number {
        law: Law::Log { min: 20.0, max: 20_000.0 },
        steps: 201,
        spelling: Spelling::Hertz { below: 1, above: 2 },
    };

    fn respelled(format: Format, text: &str) -> String {
        format.write(&format.parse(text).unwrap()).unwrap()
    }

    #[test]
    fn levels_match_the_mixers_spelling() {
        for text in ["  -oo", " -4.8", "  0.0", " +3.0", "-18.0", "-87.0", "+10.0", " -6.2"] {
            assert_eq!(respelled(LEVEL, text.trim_start()), text);
        }
        assert_eq!(respelled(LEVEL, "-0.0"), "  0.0");
        assert_eq!(LEVEL.parse("0.0"), Some(Value::Float(0.75)));
    }

    #[test]
    fn frequencies_match_the_mixers_spelling() {
        for text in ["20.0", "79.6", "108.7", "990.9", "1k97", "3k55", "10k02", "20k00"] {
            assert_eq!(respelled(EQ_HZ, text), text);
        }
    }

    #[test]
    fn hold_changes_its_decimals() {
        let law = Law::Log { min: 0.02, max: 2000.0 };
        let hold = Format::Number { law, steps: 101, spelling: Spelling::Hold };
        for text in ["0.02", "10.0", "25.1", "50.2", " 158", " 502", "2000"] {
            assert_eq!(respelled(hold, text.trim_start()), text);
        }
    }

    #[test]
    fn nonsense_is_refused() {
        for text in ["", "nan", "inf", "1e1", "0x1", "+", "k", "1k2k", "--1", "1.", "11", "-oo "] {
            assert_eq!(LEVEL.parse(text), None, "{text}");
        }
        assert_eq!(LEVEL.write(&Value::Float(f32::NAN)), None);
        assert_eq!(LEVEL.write(&Value::Float(1.1)), None);
        assert_eq!(LEVEL.write(&Value::Int(1)), None);
        assert_eq!(Format::Groups.parse("%012"), None);
        assert_eq!(Format::Groups.parse("%0121"), None);
        assert_eq!(Format::Whole { max: 15 }.parse("16"), None);
    }

    #[test]
    fn the_rightmost_digit_is_group_one() {
        assert_eq!(Format::Groups.parse("%0001"), Some(Value::Int(1)));
        assert_eq!(Format::Groups.write(&Value::Int(8)), Some("%1000".into()));
    }
}
