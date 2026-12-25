//! How files spell the settings of each effect. What the settings are is in
//! `xr18-effects`.

use std::sync::OnceLock;

use xr18_effects::{EFFECTS, Position, Setting, Shape};

use crate::Value;
use crate::format::{Format, Law, Spelling};

/// Every effect type as files call it, in the mixer's order.
pub const TYPES: &[&str] = &{
    let mut codes = [""; EFFECTS.len()];
    let mut i = 0;
    while i < codes.len() {
        codes[i] = EFFECTS[i].code;
        i += 1;
    }
    codes
};

/// How the settings of a type are spelled. `None` if there is no such type.
pub fn settings(kind: i32) -> Option<&'static [Format]> {
    static FORMATS: OnceLock<Vec<Vec<Format>>> = OnceLock::new();
    let all = FORMATS
        .get_or_init(|| EFFECTS.iter().map(|e| e.settings().map(format).collect()).collect());
    all.get(usize::try_from(kind).ok()?).map(Vec::as_slice)
}

/// The values a type starts with.
pub fn initial(kind: i32) -> Option<Vec<Value>> {
    let value = |setting: Setting| match setting.initial() {
        Position::Float(v) => Value::Float(v),
        Position::Int(v) => Value::Int(v),
    };
    Some(xr18_effects::effect(kind)?.settings().map(value).collect())
}

fn format(setting: Setting) -> Format {
    let number = match setting.shape {
        Shape::Choice { words, .. } => return Format::Choice(words),
        Shape::Number(number) => number,
    };
    let (min, max) = (number.min, number.max);
    let decimals = usize::from(number.decimals);
    Format::Number {
        law: if number.log { Law::Log { min, max } } else { Law::Linear { min, max } },
        steps: number.steps,
        spelling: match number.kilo {
            Some(above) => Spelling::Hertz { below: decimals, above: above.into() },
            None if number.signed => Spelling::Signed { decimals },
            None => Spelling::Plain { decimals },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(kind: &str) -> i32 {
        TYPES.iter().position(|t| *t == kind).unwrap() as i32
    }

    #[test]
    fn factory_settings_keep_their_spelling() {
        let presets = [
            ("HALL", "20 1.57 60 5k74 25 0.0 83 7k2 0.95 25 50 30"),
            ("ROOM", "6 0.43 18 3k94 68 1.5 83 5k0 1.00 18 40 25 10 20 0 0"),
            ("DLY", "100 223 X 1 1 13 10 20k0 97 30 30 20k0"),
            ("MODD", "300 1 30.0 97 9k5 20 1.08 SER CLUB 5.0 5k6 +0 100"),
            ("SUB", "ON LO 100 30 0 ON LO 100 30 0"),
            ("DIMC", "ON ST OFF ON OFF ON OFF"),
            ("DES", "0.0 0.0 0.0 0.0 FEM ST"),
        ];
        for (kind, text) in presets {
            let written: Vec<String> = settings(index(kind))
                .unwrap()
                .iter()
                .zip(initial(index(kind)).unwrap())
                .map(|(format, value)| format.write(&value).unwrap())
                .collect();
            assert_eq!(written.join(" "), text, "{kind}");
        }
    }

    /// Two steps spelled the same would make a file change a setting by itself.
    #[test]
    fn every_step_of_every_setting_survives_a_file() {
        for (kind, name) in TYPES.iter().enumerate() {
            for (i, format) in settings(kind as i32).unwrap().iter().enumerate() {
                let values: Vec<Value> = match *format {
                    Format::Number { steps, .. } => (0..steps)
                        .map(|n| Value::Float((f64::from(n) / f64::from(steps - 1)) as f32))
                        .collect(),
                    Format::Choice(words) => (0..words.len() as i32).map(Value::Int).collect(),
                    _ => unreachable!(),
                };
                for value in values {
                    let text = format.write(&value).unwrap();
                    assert!(!text.contains(' '), "{name} {i}: {text}");
                    let read = format.parse(&text);
                    assert_eq!(read.as_ref(), Some(&value), "{name} setting {}: {text}", i + 1);
                }
            }
        }
    }

    #[test]
    fn both_words_for_the_same_choice_are_read() {
        let slope = settings(index("FILT")).unwrap()[12];
        assert_eq!(slope.parse("ON"), Some(Value::Int(1)));
        assert_eq!(slope.parse("4POL"), Some(Value::Int(1)));
        assert_eq!(slope.write(&Value::Int(1)).unwrap(), "4POL");
        assert_eq!(slope.parse("4POL|ON"), None);
    }
}
