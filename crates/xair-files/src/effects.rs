//! The mixer's effects.
//!
//! Each effect has up to 64 settings, and what they are depends on its type.
//! Only types seen in real scene files are described here, because the spelling
//! of the others is not documented. Those are kept in files exactly as they were
//! read, but their settings cannot be turned into mixer values yet.

use crate::format::{Format, Law, Spelling};
use crate::layout::ON_OFF;

/// Every effect type, in the mixer's order.
pub const TYPES: &[&str] = &[
    "HALL", "CHAM", "ROOM", "RPLT", "PLAT", "AMBI", "GATE", "RVRS", "VRM", "VREV", "CRS", "FLNG",
    "PIT", "PIT2", "CR/R", "FL/R", "D/RV", "D/CR", "D/FL", "MODD", "DLY", "3TAP", "4TAP", "GEQ",
    "GEQ2", "TEQ", "TEQ2", "PHAS", "ROTA", "WAVD", "LIM", "ENH", "ENH2", "EXC", "EXC2", "AMP",
    "AMP2", "DRV", "DRV2", "IMG", "PAN", "FILT", "DES", "DES2", "P1A", "P1A2", "PQ5", "PQ52",
    "FAC", "FAC1M", "FAC2", "LEC", "LEC2", "ULC", "ULC2", "SON", "EDI", "SUB", "DIMC", "CMB",
    "CMB2",
];

const fn linear(min: f64, max: f64, steps: u16, decimals: usize) -> Format {
    let spelling = Spelling::Plain { decimals };
    Format::Number { law: Law::Linear { min, max }, steps, spelling }
}

const fn log(min: f64, max: f64, steps: u16, decimals: usize) -> Format {
    let spelling = Spelling::Plain { decimals };
    Format::Number { law: Law::Log { min, max }, steps, spelling }
}

const fn hertz(min: f64, max: f64, steps: u16, above: usize) -> Format {
    let spelling = Spelling::Hertz { below: 0, above };
    Format::Number { law: Law::Log { min, max }, steps, spelling }
}

const PERCENT: Format = linear(0.0, 100.0, 51, 0);
const PERCENT_BY_5: Format = linear(0.0, 100.0, 21, 0);
const TIME: Format = linear(1.0, 3000.0, 3000, 0);
const PRE_DELAY: Format = linear(0.0, 200.0, 101, 0);
const LEVEL: Format = linear(-12.0, 12.0, 49, 1);
const LOW_CUT: Format = hertz(10.0, 500.0, 51, 1);
const HIGH_CUT: Format = hertz(200.0, 20_000.0, 51, 1);
const DAMPING: Format = hertz(1000.0, 20_000.0, 25, 2);
const FACTOR: Format = Format::Choice(&["1/4", "3/8", "1/2", "2/3", "1", "4/3", "3/2", "2", "3"]);
const OCTAVE_RANGE: Format = Format::Choice(&["LO", "MID", "HI"]);

const HALL: &[Format] = &[
    PRE_DELAY,
    log(0.2, 5.0, 51, 2), // decay
    linear(2.0, 100.0, 50, 0),
    DAMPING,
    linear(1.0, 30.0, 30, 0), // diffusion
    LEVEL,
    LOW_CUT,
    HIGH_CUT,
    log(0.5, 2.0, 51, 2),      // bass multiplier
    linear(0.0, 50.0, 51, 0),  // spread
    linear(0.0, 250.0, 51, 0), // shape
    PERCENT_BY_5,              // modulation speed
];

const ROOM: &[Format] = &[
    PRE_DELAY,
    log(0.3, 29.0, 51, 2), // decay
    linear(4.0, 76.0, 37, 0),
    DAMPING,
    linear(0.0, 100.0, 26, 0), // diffusion
    LEVEL,
    LOW_CUT,
    HIGH_CUT,
    log(0.25, 4.0, 53, 2),         // bass multiplier
    linear(0.0, 50.0, 51, 0),      // spread
    linear(0.0, 250.0, 51, 0),     // shape
    PERCENT_BY_5,                  // spin
    linear(0.0, 1200.0, 241, 0),   // echo left
    linear(0.0, 1200.0, 241, 0),   // echo right
    linear(-100.0, 100.0, 101, 0), // echo feedback left
    linear(-100.0, 100.0, 101, 0), // echo feedback right
];

const DLY: &[Format] = &[
    PERCENT, // mix
    TIME,
    Format::Choice(&["ST", "X", "M"]),
    FACTOR,
    FACTOR,
    linear(-100.0, 100.0, 201, 0), // offset
    LOW_CUT,
    HIGH_CUT,
    LOW_CUT, // in the feedback path
    PERCENT, // feedback left
    PERCENT, // feedback right
    HIGH_CUT,
];

const MODD: &[Format] = &[
    TIME,
    Format::Choice(&["1", "1/2", "2/3", "3/2"]),
    linear(0.0, 100.0, 51, 1), // feedback
    LOW_CUT,
    HIGH_CUT,
    PERCENT_BY_5,            // depth
    log(0.05, 10.0, 101, 2), // speed
    Format::Choice(&["PAR", "SER"]),
    Format::Choice(&["AMB", "CLUB", "HALL"]),
    linear(1.0, 10.0, 19, 1), // decay
    hertz(1000.0, 20_000.0, 51, 1),
    Format::Number {
        law: Law::Linear { min: -100.0, max: 100.0 },
        steps: 41,
        spelling: Spelling::Signed { decimals: 0 },
    }, // balance
    PERCENT, // mix
];

const SUB: &[Format] = &[
    ON_OFF,
    OCTAVE_RANGE,
    PERCENT,
    PERCENT,
    PERCENT, // side A
    ON_OFF,
    OCTAVE_RANGE,
    PERCENT,
    PERCENT,
    PERCENT, // side B
];

const DIMC: &[Format] =
    &[ON_OFF, Format::Choice(&["M", "ST"]), ON_OFF, ON_OFF, ON_OFF, ON_OFF, ON_OFF];

/// What the settings of an effect are. `None` means the type is not supported yet.
pub fn settings(kind: &str) -> Option<&'static [Format]> {
    Some(match kind {
        "HALL" => HALL,
        "ROOM" => ROOM,
        "DLY" => DLY,
        "MODD" => MODD,
        "SUB" => SUB,
        "DIMC" => DIMC,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_list_is_complete() {
        assert_eq!(TYPES.len(), 61);
        assert_eq!((TYPES[0], TYPES[20], TYPES[57], TYPES[60]), ("HALL", "DLY", "SUB", "CMB2"));
    }

    #[test]
    fn factory_settings_keep_their_spelling() {
        let presets = [
            ("HALL", "20 1.57 60 5k74 25 0.0 83 7k2 0.95 25 50 30"),
            ("ROOM", "6 0.43 18 3k94 68 1.5 83 5k0 1.00 18 40 25 10 20 0 0"),
            ("DLY", "100 223 X 1 1 13 10 20k0 97 30 30 20k0"),
            ("MODD", "300 1 30 97 9k7 20 1.07 SER CLUB 5.0 5k6 +0 100"),
            ("SUB", "ON LO 100 30 0 ON LO 100 30 0"),
            ("DIMC", "ON ST OFF ON OFF ON OFF"),
        ];
        for (kind, text) in presets {
            let settings = settings(kind).unwrap();
            let words: Vec<&str> = text.split(' ').collect();
            assert_eq!(settings.len(), words.len(), "{kind}");
            for (format, word) in settings.iter().zip(words) {
                let value = format.parse(word).unwrap_or_else(|| panic!("{kind}: {word}"));
                assert_eq!(format.parse(&format.write(&value).unwrap()), Some(value), "{kind}");
            }
        }
    }
}
