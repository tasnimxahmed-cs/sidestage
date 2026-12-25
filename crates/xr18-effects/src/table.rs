//! Every effect in the mixer's order. Settings are in the mixer's order too, so never
//! sort them: the third one listed is setting 03.

use crate::{Effect, Group, Number, Setting, Shape, Side};

const fn number(label: &'static str, min: f64, max: f64, steps: u16, log: bool) -> Setting {
    let number = Number { min, max, steps, log, unit: "", decimals: 0, kilo: None, signed: false };
    let shape = Shape::Number(number);
    Setting { label, section: "", side: Side::Both, start: min, shape }
}

const fn lin(label: &'static str, min: f64, max: f64, steps: u16) -> Setting {
    number(label, min, max, steps, false)
}

const fn log(label: &'static str, min: f64, max: f64, steps: u16) -> Setting {
    number(label, min, max, steps, true)
}

const fn percent(label: &'static str, steps: u16) -> Setting {
    lin(label, 0.0, 100.0, steps).unit("%")
}

/// `kilo` is how many digits files have after the k.
const fn hertz(label: &'static str, min: f64, max: f64, steps: u16, kilo: u8) -> Setting {
    log(label, min, max, steps).unit("Hz").kilo(kilo)
}

const fn gain(label: &'static str) -> Setting {
    lin(label, -12.0, 12.0, 49).unit("dB").decimals(1).start(0.0)
}

const fn choice(
    label: &'static str,
    words: &'static [&'static str],
    names: &'static [&'static str],
) -> Setting {
    let shape = Shape::Choice { words, names };
    Setting { label, section: "", side: Side::Both, start: 0.0, shape }
}

const fn switch(label: &'static str) -> Setting {
    choice(label, &["OFF", "ON"], &["Off", "On"])
}

/// For lists whose words need no translation.
const fn list(label: &'static str, words: &'static [&'static str]) -> Setting {
    choice(label, words, words)
}

impl Setting {
    const fn with(self, change: Number) -> Self {
        Self { shape: Shape::Number(change), ..self }
    }

    const fn unit(self, unit: &'static str) -> Self {
        match self.shape {
            Shape::Number(n) => self.with(Number { unit, ..n }),
            Shape::Choice { .. } => self,
        }
    }

    const fn decimals(self, decimals: u8) -> Self {
        match self.shape {
            Shape::Number(n) => self.with(Number { decimals, ..n }),
            Shape::Choice { .. } => self,
        }
    }

    const fn kilo(self, digits: u8) -> Self {
        match self.shape {
            Shape::Number(n) => self.with(Number { kilo: Some(digits), ..n }),
            Shape::Choice { .. } => self,
        }
    }

    const fn signed(self) -> Self {
        match self.shape {
            Shape::Number(n) => self.with(Number { signed: true, ..n }),
            Shape::Choice { .. } => self,
        }
    }

    const fn start(self, start: f64) -> Self {
        Self { start, ..self }
    }

    const fn under(self, section: &'static str) -> Self {
        Self { section, ..self }
    }

    const fn side(self, side: Side) -> Self {
        Self { side, ..self }
    }
}

const fn effect(
    code: &'static str,
    name: &'static str,
    group: Group,
    about: &'static str,
    settings: &'static [Setting],
) -> Effect {
    Effect { code, name, group, about, settings, twice: false }
}

/// Two separate effects in one slot, with the same settings each.
const fn dual(
    code: &'static str,
    name: &'static str,
    group: Group,
    about: &'static str,
    settings: &'static [Setting],
) -> Effect {
    Effect { code, name, group, about, settings, twice: true }
}

const TONE: &str = "Tone";
const ECHO: &str = "Echo";
const EARLY: &str = "Early Reflections";
const CHARACTER: &str = "Character";
const FEEDBACK: &str = "Feedback";
const REVERB: &str = "Reverb";
const MOVEMENT: &str = "Movement";
const FOLLOW: &str = "Follow the Signal";

const PRE_DELAY: Setting = lin("Pre-Delay", 0.0, 200.0, 101).unit("ms");
const LEVEL: Setting = gain("Level");
const LOW_CUT: Setting = hertz("Low Cut", 10.0, 500.0, 51, 1).under(TONE);
const HIGH_CUT: Setting = hertz("High Cut", 200.0, 20_000.0, 51, 1).under(TONE).start(20_000.0);
const DAMPING: Setting = hertz("Damping", 1000.0, 20_000.0, 25, 2).under(TONE);
const MIX: Setting = percent("Mix", 51).start(100.0);
const ON: Setting = switch("On").start(1.0);
const TIME: Setting = lin("Time", 1.0, 3000.0, 3000).unit("ms");
const SPREAD: Setting = lin("Spread", 0.0, 50.0, 51).under(CHARACTER);
const SHAPE: Setting = lin("Shape", 0.0, 250.0, 51).under(CHARACTER);
const SPIN: Setting = percent("Spin", 21).under(CHARACTER);
const SPEED: Setting = log("Speed", 0.05, 5.0, 101).unit("Hz").decimals(2);
const SPEED_TO_4: Setting = log("Speed", 0.05, 4.0, 101).unit("Hz").decimals(2);
const DEPTH: Setting = percent("Depth", 21);
const PHASE: Setting = lin("Phase", 0.0, 180.0, 37).unit("°");
const WAVE: Setting = percent("Wave", 21).start(100.0);
const BALANCE: Setting = lin("Balance", -100.0, 100.0, 41).signed().start(0.0);
const FEED: Setting = lin("Feedback", -90.0, 90.0, 37).unit("%").start(70.0);
const LEVEL_BY_2: Setting = percent("Level", 51);

const FACTORS: &[&str] = &["1/4", "3/8", "1/2", "2/3", "1", "4/3", "3/2", "2", "3"];
/// The ones with an X also feed each side into the other.
const PATTERN: Setting = choice(
    "Right Side",
    &[
        "1/4", "1/3", "3/8", "1/2", "2/3", "3/4", "1", "1/4X", "1/3X", "3/8X", "1/2X", "2/3X",
        "3/4X", "1X",
    ],
    &[
        "1/4",
        "1/3",
        "3/8",
        "1/2",
        "2/3",
        "3/4",
        "1",
        "1/4 Crossed",
        "1/3 Crossed",
        "3/8 Crossed",
        "1/2 Crossed",
        "2/3 Crossed",
        "3/4 Crossed",
        "1 Crossed",
    ],
);

const fn decay(min: f64, max: f64, start: f64) -> Setting {
    log("Decay", min, max, 51).unit("s").decimals(2).start(start)
}

const fn size(min: f64, max: f64, steps: u16, start: f64) -> Setting {
    lin("Size", min, max, steps).start(start)
}

const fn diffusion(start: f64) -> Setting {
    lin("Diffusion", 1.0, 30.0, 30).under(CHARACTER).start(start)
}

const fn diffusion_percent(start: f64) -> Setting {
    percent("Diffusion", 26).under(CHARACTER).start(start)
}

const fn multiplier(label: &'static str, min: f64, max: f64, steps: u16, start: f64) -> Setting {
    log(label, min, max, steps).unit("×").decimals(2).under(TONE).start(start)
}

const HALL: &[Setting] = &[
    PRE_DELAY.start(20.0),
    decay(0.2, 5.0, 1.57),
    size(2.0, 100.0, 50, 60.0),
    DAMPING.start(5740.0),
    diffusion(25.0),
    LEVEL,
    LOW_CUT.start(83.0),
    HIGH_CUT.start(7200.0),
    multiplier("Bass Decay", 0.5, 2.0, 51, 0.95),
    SPREAD.start(25.0),
    SHAPE.start(50.0),
    lin("Movement Speed", 0.0, 100.0, 21).under(CHARACTER).start(30.0),
];

const CHAM: &[Setting] = &[
    PRE_DELAY.start(14.0),
    decay(0.3, 29.0, 1.7),
    size(4.0, 76.0, 37, 56.0).unit("m"),
    DAMPING.start(4470.0),
    diffusion_percent(100.0),
    LEVEL,
    LOW_CUT.start(60.0),
    HIGH_CUT.start(5000.0),
    multiplier("Bass Decay", 0.25, 4.0, 53, 1.0),
    SPREAD.start(33.0),
    SHAPE.start(70.0),
    SPIN.start(50.0),
    lin("Left", 0.0, 500.0, 101).unit("ms").under(EARLY).start(115.0),
    lin("Right", 0.0, 500.0, 101).unit("ms").under(EARLY).start(135.0),
    percent("Left Level", 51).under(EARLY).start(54.0),
    percent("Right Level", 51).under(EARLY).start(66.0),
];

const ECHO_TIME: Setting = lin("Left", 0.0, 1200.0, 241).unit("ms").under(ECHO);
const ECHO_BACK: Setting = lin("Left Feedback", -100.0, 100.0, 101).unit("%").under(ECHO);

const fn right(setting: Setting, label: &'static str) -> Setting {
    Setting { label, ..setting }
}

const ROOM: &[Setting] = &[
    PRE_DELAY.start(6.0),
    decay(0.3, 29.0, 0.43),
    size(4.0, 76.0, 37, 18.0).unit("m"),
    DAMPING.start(3940.0),
    diffusion_percent(68.0),
    LEVEL.start(1.5),
    LOW_CUT.start(83.0),
    HIGH_CUT.start(5000.0),
    multiplier("Bass Decay", 0.25, 4.0, 53, 1.0),
    SPREAD.start(18.0),
    SHAPE.start(40.0),
    SPIN.start(25.0),
    ECHO_TIME.start(10.0),
    right(ECHO_TIME, "Right").start(20.0),
    ECHO_BACK.start(0.0),
    right(ECHO_BACK, "Right Feedback").start(0.0),
];

const RPLT: &[Setting] = &[
    PRE_DELAY.start(10.0),
    decay(0.3, 29.0, 1.7),
    size(4.0, 39.0, 36, 27.0).unit("m"),
    DAMPING.start(4470.0),
    diffusion_percent(100.0),
    LEVEL,
    LOW_CUT.start(89.0),
    HIGH_CUT.start(5000.0),
    multiplier("Bass Decay", 0.25, 4.0, 53, 0.8),
    SPREAD.start(18.0),
    lin("Attack", 0.0, 100.0, 51).under(CHARACTER).start(26.0),
    SPIN.start(50.0),
    ECHO_TIME.start(90.0),
    right(ECHO_TIME, "Right").start(80.0),
    ECHO_BACK.start(34.0),
    right(ECHO_BACK, "Right Feedback").start(-28.0),
];

const PLAT: &[Setting] = &[
    PRE_DELAY.start(32.0),
    decay(0.5, 10.0, 2.11),
    size(2.0, 100.0, 50, 60.0),
    DAMPING.start(6500.0),
    diffusion(30.0),
    LEVEL,
    LOW_CUT.start(60.0),
    HIGH_CUT.start(7200.0),
    multiplier("Bass Decay", 0.5, 2.0, 51, 1.1),
    log("Bass Crossover", 10.0, 500.0, 51).unit("Hz").under(TONE).start(211.0),
    lin("Movement Depth", 1.0, 50.0, 50).under(CHARACTER).start(20.0),
    lin("Movement Speed", 0.0, 100.0, 21).under(CHARACTER).start(20.0),
];

const AMBI: &[Setting] = &[
    PRE_DELAY.start(4.0),
    decay(0.2, 7.3, 0.84),
    size(2.0, 100.0, 50, 60.0),
    DAMPING.start(5060.0),
    diffusion(30.0),
    LEVEL,
    LOW_CUT.start(71.0),
    HIGH_CUT.start(7900.0),
    percent("Movement", 51).under(CHARACTER).start(20.0),
    percent("Tail Level", 51).start(50.0),
];

const SHELF_HZ: Setting = hertz("High Shelf", 200.0, 20_000.0, 51, 1).under(TONE);
const SHELF_GAIN: Setting =
    lin("High Shelf Gain", -30.0, 0.0, 61).unit("dB").decimals(1).under(TONE).start(-12.0);

const GATE: &[Setting] = &[
    PRE_DELAY.start(8.0),
    lin("Decay", 140.0, 1000.0, 51).unit("ms").start(312.0),
    lin("Attack", 0.0, 30.0, 31).start(6.0),
    lin("Density", 1.0, 50.0, 50).under(CHARACTER).start(22.0),
    lin("Spread", 0.0, 100.0, 51).under(CHARACTER).start(60.0),
    LEVEL,
    LOW_CUT.start(65.0),
    SHELF_HZ.start(5000.0),
    SHELF_GAIN,
    diffusion(30.0),
];

const RVRS: &[Setting] = &[
    PRE_DELAY.start(30.0),
    log("Decay", 140.0, 1000.0, 51).unit("ms").start(624.0),
    lin("Rise", 0.0, 50.0, 51).start(28.0),
    diffusion(24.0),
    lin("Spread", 0.0, 100.0, 51).under(CHARACTER).start(78.0),
    LEVEL,
    LOW_CUT.start(105.0),
    SHELF_HZ.start(7900.0),
    SHELF_GAIN,
];

const VRM: &[Setting] = &[
    PRE_DELAY.start(20.0),
    decay(0.1, 20.0, 2.16),
    size(2.0, 100.0, 50, 24.0),
    lin("Density", 1.0, 30.0, 30).under(CHARACTER).start(30.0),
    percent("Level", 51).under(EARLY).start(22.0),
    LEVEL,
    multiplier("Low Decay", 0.1, 10.0, 51, 1.1),
    multiplier("High Decay", 0.1, 10.0, 51, 0.7),
    LOW_CUT.start(89.0),
    HIGH_CUT.start(10_400.0),
    lin("Left", 0.0, 200.0, 101).unit("ms").under(EARLY).start(28.0),
    lin("Right", 0.0, 200.0, 101).unit("ms").under(EARLY).start(34.0),
    switch("Freeze"),
];

const VREV: &[Setting] = &[
    lin("Pre-Delay", 0.0, 120.0, 61).unit("ms").start(40.0),
    lin("Decay", 0.4, 4.5, 42).unit("s").decimals(1).start(3.0),
    percent("Movement", 51).under(CHARACTER).start(100.0),
    switch("Vintage").under(CHARACTER),
    choice("Output", &["FRONT", "REAR"], &["Front", "Rear"]).under(CHARACTER),
    LEVEL,
    LOW_CUT.start(76.0),
    hertz("High Cut", 10_000.0, 20_000.0, 51, 1).under(TONE).start(12_000.0),
    multiplier("Low Decay", 0.5, 2.0, 51, 1.0),
    multiplier("High Decay", 0.25, 1.0, 51, 0.7),
];

const fn delay_to(label: &'static str, max: f64, start: f64) -> Setting {
    log(label, 0.5, max, 51).unit("ms").decimals(1).start(start)
}

const CRS: &[Setting] = &[
    SPEED.start(0.48),
    percent("Left Depth", 21).start(20.0),
    percent("Right Depth", 21).start(20.0),
    delay_to("Left Delay", 50.0, 15.1),
    delay_to("Right Delay", 50.0, 16.6),
    MIX,
    LOW_CUT.start(83.0),
    HIGH_CUT.start(10_400.0),
    PHASE.under(CHARACTER).start(120.0),
    WAVE.under(CHARACTER),
    percent("Spread", 21).under(CHARACTER).start(100.0),
];

const FLNG: &[Setting] = &[
    SPEED.start(0.32),
    percent("Left Depth", 21).start(80.0),
    percent("Right Depth", 21).start(80.0),
    delay_to("Left Delay", 20.0, 4.2),
    delay_to("Right Delay", 20.0, 4.2),
    MIX,
    LOW_CUT.start(83.0),
    HIGH_CUT.start(15_100.0),
    PHASE.start(180.0),
    LOW_CUT.under(FEEDBACK).start(122.0),
    HIGH_CUT.under(FEEDBACK).start(11_500.0),
    FEED.under(FEEDBACK),
];

const SEMITONES: Setting = lin("Semitones", -12.0, 12.0, 25).start(0.0);
const CENTS: Setting = lin("Cents", -50.0, 50.0, 101).start(0.0);
const PITCH_DELAY: Setting = log("Delay", 1.0, 500.0, 101).unit("ms").decimals(1);
const PITCH_HIGH_CUT: Setting =
    hertz("High Cut", 2000.0, 20_000.0, 51, 1).under(TONE).start(16_000.0);

const PIT: &[Setting] =
    &[SEMITONES, CENTS, PITCH_DELAY.start(5.0), LOW_CUT.start(50.0), PITCH_HIGH_CUT, MIX];

const VOICE_1: &str = "Voice 1";
const VOICE_2: &str = "Voice 2";
const PAN: Setting = lin("Pan", -100.0, 100.0, 41).unit("%");

const PIT2: &[Setting] = &[
    SEMITONES.under(VOICE_1),
    CENTS.under(VOICE_1).start(-10.0),
    PITCH_DELAY.under(VOICE_1).start(5.0),
    LEVEL_BY_2.under(VOICE_1).start(100.0),
    PAN.under(VOICE_1).start(-50.0),
    MIX,
    SEMITONES.under(VOICE_2),
    CENTS.under(VOICE_2).start(10.0),
    PITCH_DELAY.under(VOICE_2).start(7.0),
    LEVEL_BY_2.under(VOICE_2).start(100.0),
    PAN.under(VOICE_2).start(50.0),
    PITCH_HIGH_CUT.under(""),
];

const CHORUS: &str = "Chorus";
const FLANGER: &str = "Flanger";
const DELAY: &str = "Delay";
const DAMP: Setting = hertz("Damping", 1000.0, 20_000.0, 51, 1).under(REVERB);
const FEED_HIGH_CUT: Setting =
    hertz("Feedback High Cut", 1000.0, 20_000.0, 51, 1).under(DELAY).start(9700.0);
const REPEATS: Setting = percent("Feedback", 51).decimals(1);

const CR_R: &[Setting] = &[
    SPEED_TO_4.under(CHORUS).start(0.47),
    DEPTH.under(CHORUS).start(20.0),
    delay_to("Delay", 50.0, 15.1).under(CHORUS),
    PHASE.under(CHORUS).start(180.0),
    WAVE.under(CHORUS),
    BALANCE.start(10.0),
    PRE_DELAY.under(REVERB).start(20.0),
    decay(0.1, 5.0, 1.32).under(REVERB),
    size(2.0, 100.0, 50, 40.0).under(REVERB),
    DAMP.start(6400.0),
    LOW_CUT.under(REVERB).start(83.0),
    MIX,
];

const FL_R: &[Setting] = &[
    SPEED_TO_4.under(FLANGER).start(0.41),
    DEPTH.under(FLANGER).start(80.0),
    delay_to("Delay", 20.0, 2.2).under(FLANGER),
    PHASE.under(FLANGER).start(25.0),
    FEED.under(FLANGER),
    BALANCE.start(-15.0),
    PRE_DELAY.under(REVERB).start(14.0),
    decay(0.1, 5.0, 0.97).under(REVERB),
    size(2.0, 100.0, 50, 24.0).decimals(1).under(REVERB),
    DAMP.start(7200.0),
    LOW_CUT.under(REVERB).start(113.0),
    MIX,
];

const D_RV: &[Setting] = &[
    TIME.under(DELAY).start(240.0),
    PATTERN.under(DELAY).start(5.0),
    FEED_HIGH_CUT.start(7600.0),
    REPEATS.under(DELAY).start(40.0),
    percent("Delay into Reverb", 51).under(DELAY).start(40.0),
    BALANCE,
    PRE_DELAY.under(REVERB).start(24.0),
    decay(0.1, 5.0, 1.43).under(REVERB),
    size(2.0, 100.0, 50, 52.0).under(REVERB),
    DAMP.start(5600.0),
    LOW_CUT.under(REVERB).start(89.0),
    MIX,
];

const D_CR: &[Setting] = &[
    TIME.under(DELAY).start(201.0),
    PATTERN.under(DELAY).start(6.0),
    FEED_HIGH_CUT,
    REPEATS.under(DELAY).start(30.0),
    percent("Delay into Chorus", 51).under(DELAY).start(40.0),
    BALANCE.start(60.0),
    SPEED_TO_4.under(CHORUS).start(1.07),
    DEPTH.under(CHORUS).start(20.0),
    delay_to("Delay", 50.0, 15.1).under(CHORUS),
    PHASE.under(CHORUS).start(100.0),
    WAVE.under(CHORUS),
    MIX,
];

const D_FL: &[Setting] = &[
    TIME.under(DELAY).start(185.0),
    PATTERN.under(DELAY).start(6.0),
    FEED_HIGH_CUT,
    REPEATS.under(DELAY).start(38.0),
    percent("Delay into Flanger", 51).under(DELAY).start(30.0),
    BALANCE.start(50.0),
    SPEED_TO_4.under(FLANGER).start(0.56),
    DEPTH.under(FLANGER).start(80.0),
    delay_to("Delay", 20.0, 4.2).under(FLANGER),
    PHASE.under(FLANGER).start(180.0),
    FEED.under(FLANGER).start(80.0),
    MIX,
];

const MODD: &[Setting] = &[
    TIME.start(300.0),
    list("Second Delay", &["1", "1/2", "2/3", "3/2"]),
    REPEATS.under(FEEDBACK).start(30.0),
    LOW_CUT.under(FEEDBACK).start(97.0),
    HIGH_CUT.under(FEEDBACK).start(9700.0),
    DEPTH.under(MOVEMENT).start(20.0),
    log("Speed", 0.05, 10.0, 101).unit("Hz").decimals(2).under(MOVEMENT).start(1.07),
    choice("Order", &["PAR", "SER"], &["Side by Side", "One After the Other"])
        .under(REVERB)
        .start(1.0),
    choice("Type", &["AMB", "CLUB|SML", "HALL|LRG"], &["Ambience", "Club", "Hall"])
        .under(REVERB)
        .start(1.0),
    lin("Decay", 1.0, 10.0, 19).decimals(1).under(REVERB).start(5.0),
    DAMP.start(5600.0),
    BALANCE,
    MIX,
];

const DLY: &[Setting] = &[
    MIX,
    TIME.start(223.0),
    choice("Mode", &["ST", "X", "M"], &["Stereo", "Crossed", "Mono"]).start(1.0),
    list("Left Factor", FACTORS).start(4.0),
    list("Right Factor", FACTORS).start(4.0),
    lin("Left/Right Offset", -100.0, 100.0, 201).unit("ms").start(13.0),
    LOW_CUT,
    HIGH_CUT,
    LOW_CUT.under(FEEDBACK).start(97.0),
    percent("Left", 51).under(FEEDBACK).start(30.0),
    percent("Right", 51).under(FEEDBACK).start(30.0),
    HIGH_CUT.under(FEEDBACK),
];

const TAP_1: &str = "First Tap";
const TAP_A: &str = "Tap A";
const TAP_B: &str = "Tap B";
const TAP_C: &str = "Tap C";
const FACTOR: Setting = list("Factor", FACTORS);
const CROSS: Setting = switch("Cross Feedback");
const MONO: Setting = switch("Mono Input");
const DRY: Setting = switch("Dry Signal");

const TAP3: &[Setting] = &[
    TIME.start(200.0),
    LEVEL_BY_2.under(TAP_1).start(100.0),
    PAN.under(TAP_1).start(0.0),
    REPEATS.start(30.0),
    LOW_CUT,
    HIGH_CUT,
    FACTOR.under(TAP_A).start(5.0),
    LEVEL_BY_2.under(TAP_A).start(50.0),
    PAN.under(TAP_A).start(-100.0),
    FACTOR.under(TAP_B).start(6.0),
    LEVEL_BY_2.under(TAP_B).start(60.0),
    PAN.under(TAP_B).start(100.0),
    CROSS,
    MONO,
    DRY,
];

const TAP4: &[Setting] = &[
    TIME.start(200.0),
    LEVEL_BY_2.start(100.0),
    REPEATS.start(30.0),
    LOW_CUT,
    HIGH_CUT,
    lin("Spread", 0.0, 6.0, 7).start(5.0),
    FACTOR.under(TAP_A).start(5.0),
    LEVEL_BY_2.under(TAP_A).start(50.0),
    FACTOR.under(TAP_B).start(4.0),
    LEVEL_BY_2.under(TAP_B).start(50.0),
    FACTOR.under(TAP_C).start(6.0),
    LEVEL_BY_2.under(TAP_C).start(50.0),
    CROSS,
    MONO,
    DRY,
];

const fn band(label: &'static str) -> Setting {
    lin(label, -15.0, 15.0, 61).unit("dB").decimals(1).start(0.0)
}

const GRAPHIC: &[Setting] = &[
    band("20"),
    band("25"),
    band("31.5"),
    band("40"),
    band("50"),
    band("63"),
    band("80"),
    band("100"),
    band("125"),
    band("160"),
    band("200"),
    band("250"),
    band("315"),
    band("400"),
    band("500"),
    band("630"),
    band("800"),
    band("1k"),
    band("1k25"),
    band("1k6"),
    band("2k"),
    band("2k5"),
    band("3k15"),
    band("4k"),
    band("5k"),
    band("6k3"),
    band("8k"),
    band("10k"),
    band("12k5"),
    band("16k"),
    band("20k"),
    band("Level"),
];

const fn envelope(label: &'static str, min: f64, max: f64, start: f64) -> Setting {
    log(label, min, max, 51).unit("ms").under(FOLLOW).start(start)
}

const LFO_WAVE: Setting = lin("Wave", -50.0, 50.0, 21).start(0.0);

const PHAS: &[Setting] = &[
    SPEED.start(1.44),
    percent("Depth", 51).start(54.0),
    lin("Resonance", 0.0, 80.0, 41).unit("%").start(42.0),
    lin("Base", 0.0, 50.0, 26).start(28.0),
    lin("Stages", 2.0, 12.0, 11).start(4.0),
    MIX.start(70.0),
    LFO_WAVE.under(CHARACTER).start(-25.0),
    PHASE.under(CHARACTER),
    lin("Amount", -100.0, 100.0, 41).unit("%").under(FOLLOW).start(0.0),
    envelope("Attack", 10.0, 1000.0, 21.0),
    envelope("Hold", 1.0, 2000.0, 52.0),
    envelope("Release", 10.0, 1000.0, 209.0),
];

const ROTA: &[Setting] = &[
    log("Slow Speed", 0.1, 4.0, 101).unit("Hz").decimals(2).start(0.66),
    log("Fast Speed", 2.0, 10.0, 101).unit("Hz").decimals(2).start(5.01),
    percent("Acceleration", 51).start(38.0),
    percent("Distance", 51),
    lin("Horn/Drum Balance", -100.0, 100.0, 41).unit("%").start(-15.0),
    MIX,
    choice("Motor", &["RUN|OFF", "STOP|ON"], &["Run", "Stop"]),
    choice("Speed", &["SLOW|OFF", "FAST|ON"], &["Slow", "Fast"]),
];

const WAVD: &[Setting] = &[
    lin("Attack", -100.0, 100.0, 101).unit("%").start(0.0),
    lin("Sustain", -100.0, 100.0, 101).unit("%").start(0.0),
    lin("Gain", -24.0, 24.0, 97).unit("dB").decimals(1).start(0.0),
];

const LIM: &[Setting] = &[
    lin("Input Gain", 0.0, 18.0, 37).unit("dB").decimals(1),
    lin("Output Gain", -18.0, 0.0, 37).unit("dB").decimals(1).start(-0.5),
    percent("Squeeze", 51),
    lin("Knee", 0.0, 10.0, 11).unit("dB").start(3.0),
    log("Attack", 0.05, 1.0, 51).unit("ms").decimals(2),
    log("Release", 20.0, 2000.0, 51).unit("ms").start(662.0),
    switch("Stereo Link").start(1.0),
    switch("Auto Gain"),
];

const BASS: &str = "Bass";
const MIDS: &str = "Mids";
const HIGHS: &str = "Highs";
const AMOUNT: Setting = percent("Amount", 51);
const TUNE: Setting = lin("Frequency", 1.0, 50.0, 50);
const EFFECT_ONLY: Setting = switch("Effect Only");

const ENH: &[Setting] = &[
    gain("Output Gain"),
    percent("Spread", 51).start(22.0),
    AMOUNT.under(BASS).start(16.0),
    TUNE.under(BASS).start(11.0),
    AMOUNT.under(MIDS).start(16.0),
    lin("Width (Q)", 1.0, 50.0, 50).under(MIDS).start(25.0),
    AMOUNT.under(HIGHS).start(12.0),
    TUNE.under(HIGHS).start(40.0),
    EFFECT_ONLY,
];

const ENH2: &[Setting] = &[
    gain("Output Gain"),
    AMOUNT.under(BASS).start(14.0),
    TUNE.under(BASS).start(20.0),
    AMOUNT.under(MIDS).start(12.0),
    lin("Width (Q)", 1.0, 50.0, 50).under(MIDS).start(38.0),
    AMOUNT.under(HIGHS).start(16.0),
    TUNE.under(HIGHS).start(50.0),
    EFFECT_ONLY,
];

const EXC: &[Setting] = &[
    hertz("Frequency", 1000.0, 10_000.0, 51, 2).start(3310.0),
    percent("Peak", 51).start(28.0),
    percent("Zero Fill", 51).start(24.0),
    lin("Timbre", -50.0, 50.0, 51).start(14.0),
    percent("Harmonics", 51).start(30.0),
    MIX.start(30.0),
    EFFECT_ONLY,
];

const fn dial(label: &'static str) -> Setting {
    lin(label, 0.0, 10.0, 41).decimals(1).start(5.0)
}

const AMP: &[Setting] = &[
    dial("Preamp"),
    dial("Buzz"),
    dial("Punch"),
    dial("Crunch"),
    dial("Drive"),
    dial("Level"),
    dial("Low"),
    dial("High"),
    switch("Cabinet").start(1.0),
];

const DRV: &[Setting] = &[
    percent("Drive", 21).start(25.0),
    lin("Even Harmonics", 0.0, 50.0, 26).unit("%").start(20.0),
    lin("Odd Harmonics", 0.0, 50.0, 26).unit("%").start(28.0),
    gain("Gain").start(-6.5),
    log("Low Cut", 20.0, 200.0, 51).unit("Hz").under(TONE).start(55.0),
    hertz("High Cut", 4000.0, 20_000.0, 51, 1).under(TONE).start(18_700.0),
    gain("Low Gain").under(TONE),
    log("Low Frequency", 50.0, 400.0, 51).unit("Hz").under(TONE).start(154.0),
    gain("High Gain").under(TONE),
    hertz("High Frequency", 1000.0, 10_000.0, 51, 1).under(TONE).start(4100.0),
];

const IMG: &[Setting] = &[
    lin("Mono/Stereo Balance", -100.0, 100.0, 101).unit("%").start(0.0),
    lin("Mono Pan", -100.0, 100.0, 101).unit("%").start(0.0),
    lin("Stereo Pan", -100.0, 100.0, 101).unit("%").start(0.0),
    lin("Gain", 0.0, 12.0, 25).unit("dB").decimals(1).under("Shelf"),
    log("Frequency", 100.0, 1000.0, 25).unit("Hz").under("Shelf").start(250.0),
    log("Width (Q)", 1.0, 10.0, 25).decimals(2).under("Shelf").start(2.0),
    gain("Output Gain"),
];

const TREM: &[Setting] = &[
    SPEED.start(1.44),
    PHASE.start(180.0),
    LFO_WAVE,
    DEPTH.start(100.0),
    percent("Speed Amount", 21).under(FOLLOW),
    percent("Depth Amount", 21).under(FOLLOW),
    envelope("Attack", 10.0, 1000.0, 21.0),
    envelope("Hold", 1.0, 2000.0, 52.0),
    envelope("Release", 10.0, 1000.0, 209.0),
];

const FILT: &[Setting] = &[
    log("Speed", 0.05, 20.0, 151).unit("Hz").decimals(2).under(MOVEMENT).start(0.2),
    percent("Depth", 51).under(MOVEMENT),
    percent("Resonance", 21).start(70.0),
    hertz("Frequency", 20.0, 15_000.0, 101, 2).start(104.7),
    choice("Filter", &["LP", "HP", "BP", "NO"], &["Low Pass", "High Pass", "Band Pass", "Notch"]),
    MIX,
    choice(
        "Wave",
        &["TRI", "SIN", "SAW", "SAW-", "RMP", "SQU", "RND"],
        &["Triangle", "Sine", "Saw", "Saw Down", "Ramp", "Square", "Random"],
    )
    .under(MOVEMENT),
    PHASE.under(MOVEMENT).start(90.0),
    lin("Amount", -100.0, 100.0, 101).unit("%").under(FOLLOW).start(64.0),
    envelope("Attack", 10.0, 250.0, 12.0),
    envelope("Release", 10.0, 500.0, 143.0),
    percent("Drive", 51).start(60.0),
    choice("Slope", &["2POL|OFF", "4POL|ON"], &["12 dB", "24 dB"]).start(1.0),
    switch("Follow the Other Side").under(FOLLOW),
];

const fn ess(label: &'static str) -> Setting {
    lin(label, 0.0, 50.0, 51).decimals(1)
}

const VOICE: Setting = choice("Voice", &["FEM|OFF", "MALE|ON"], &["Female", "Male"]);

const DES: &[Setting] = &[
    ess("Low Band"),
    ess("High Band"),
    ess("Low Band").under("Side"),
    ess("High Band").under("Side"),
    VOICE,
    // X AIR Edit saves the words of the setting before this one here.
    choice("Works On", &["ST|FEM|OFF", "MS|M/S|MALE|ON"], &["Left and Right", "Mid and Side"]),
];

const DES2: &[Setting] = &[
    ess("Low Band").side(Side::A),
    ess("High Band").side(Side::A),
    ess("Low Band").side(Side::B),
    ess("High Band").side(Side::B),
    VOICE.side(Side::A),
    VOICE.side(Side::B),
];

const LOW: &str = "Low";
const MID: &str = "Mid";
const HIGH: &str = "High";

const fn knob(label: &'static str) -> Setting {
    lin(label, 0.0, 10.0, 101).decimals(1)
}

const TRANSFORMER: Setting = switch("Transformer").start(1.0);

const P1A: &[Setting] = &[
    ON,
    gain("Gain"),
    knob("Boost").under(LOW),
    choice("Frequency", &["20", "30", "60", "100"], &["20 Hz", "30 Hz", "60 Hz", "100 Hz"])
        .under(LOW),
    knob("Cut").under(LOW),
    knob("Boost Width").under(HIGH).start(0.6),
    knob("Boost").under(HIGH),
    choice(
        "Boost Frequency",
        &["3k", "4k", "5k", "8k", "10k", "12k", "16k"],
        &["3 kHz", "4 kHz", "5 kHz", "8 kHz", "10 kHz", "12 kHz", "16 kHz"],
    )
    .under(HIGH)
    .start(5.0),
    knob("Cut").under(HIGH),
    choice("Cut Frequency", &["5k", "10k", "20k"], &["5 kHz", "10 kHz", "20 kHz"])
        .under(HIGH)
        .start(2.0),
    TRANSFORMER,
];

const PQ5: &[Setting] = &[
    ON,
    gain("Gain"),
    choice(
        "Frequency",
        &["200", "300", "500", "700", "1000|1k"],
        &["200 Hz", "300 Hz", "500 Hz", "700 Hz", "1 kHz"],
    )
    .under(LOW),
    knob("Boost").under(LOW),
    choice(
        "Frequency",
        &["200", "300", "500", "700", "1k|1000", "1k5", "2k", "3k", "4k", "5k", "7k"],
        &[
            "200 Hz", "300 Hz", "500 Hz", "700 Hz", "1 kHz", "1.5 kHz", "2 kHz", "3 kHz", "4 kHz",
            "5 kHz", "7 kHz",
        ],
    )
    .under(MID)
    .start(5.0),
    knob("Cut").under(MID),
    choice(
        "Frequency",
        &["1k5", "2k", "3k", "4k", "5k"],
        &["1.5 kHz", "2 kHz", "3 kHz", "4 kHz", "5 kHz"],
    )
    .under(HIGH)
    .start(3.0),
    knob("Boost").under(HIGH),
    TRANSFORMER,
];

const FAC: &[Setting] = &[
    ON,
    lin("Input Gain", -20.0, 0.0, 41).unit("dB").decimals(1).start(-8.0),
    knob("Threshold").start(5.0),
    lin("Time", 1.0, 6.0, 6).start(2.0),
    percent("Bias", 51).start(50.0),
    lin("Output Gain", -18.0, 6.0, 49).unit("dB").decimals(1).start(-8.5),
    lin("Balance", -100.0, 100.0, 41).unit("%").start(55.0),
];

/// One switch for both halves, so 13 settings where Behringer's document counts 14.
const FAC1M: &[Setting] = &[
    ON,
    lin("Input Gain", -20.0, 0.0, 41).unit("dB").decimals(1).start(-8.0).side(Side::A),
    knob("Threshold").start(5.0).side(Side::A),
    lin("Time", 1.0, 6.0, 6).start(2.0).side(Side::A),
    percent("Bias", 51).start(50.0).side(Side::A),
    lin("Output Gain", -18.0, 6.0, 49).unit("dB").decimals(1).start(-8.5).side(Side::A),
    lin("Balance", -100.0, 100.0, 41).unit("%").start(55.0).side(Side::A),
    lin("Input Gain", -20.0, 0.0, 41).unit("dB").decimals(1).start(-8.0).side(Side::B),
    knob("Threshold").start(5.0).side(Side::B),
    lin("Time", 1.0, 6.0, 6).start(2.0).side(Side::B),
    percent("Bias", 51).start(50.0).side(Side::B),
    lin("Output Gain", -18.0, 6.0, 49).unit("dB").decimals(1).start(-8.5).side(Side::B),
    lin("Balance", -100.0, 100.0, 41).unit("%").start(55.0).side(Side::B),
];

const LEC: &[Setting] = &[
    ON,
    lin("Gain", 0.0, 100.0, 51).start(44.0),
    lin("Peak Reduction", 0.0, 100.0, 51).start(48.0),
    choice("Mode", &["COMP", "LIM"], &["Compressor", "Limiter"]),
    lin("Output Gain", -18.0, 6.0, 49).unit("dB").decimals(1).start(1.0),
];

const ULC: &[Setting] = &[
    ON,
    lin("Input Gain", -48.0, 0.0, 49).unit("dB").start(-24.0),
    lin("Output Gain", -48.0, 0.0, 49).unit("dB").start(-23.0),
    lin("Attack", 1.0, 7.0, 61).decimals(1).start(3.7),
    lin("Release", 1.0, 7.0, 61).decimals(1).start(1.9),
    choice("Ratio", &["4", "8", "12", "20", "ALL"], &["4:1", "8:1", "12:1", "20:1", "All In"]),
];

const SON: &[Setting] = &[
    ON,
    lin("Low Contour", 0.0, 10.0, 51).decimals(1).start(0.6),
    lin("Process", 0.0, 10.0, 51).decimals(1).start(0.8),
    gain("Gain"),
];

const STEREO: &[&str] = &["ST|OFF", "M/S|MS|ON"];
const STEREO_NAMES: &[&str] = &["Left and Right", "Mid and Side"];

const fn wide(label: &'static str) -> Setting {
    lin(label, -50.0, 50.0, 51).start(0.0)
}

const EDI: &[Setting] = &[
    ON,
    choice("Input", STEREO, STEREO_NAMES),
    choice("Output", STEREO, STEREO_NAMES),
    wide("Stereo Spread"),
    wide("Low and Mid Spread"),
    wide("Balance"),
    wide("Center Distance"),
    gain("Output Gain"),
];

const SUB: &[Setting] = &[
    ON,
    choice("Range", &["LO", "MID", "HI"], &["Low", "Mid", "High"]),
    percent("Dry", 51).start(100.0),
    percent("1 Octave Down", 51).start(30.0),
    percent("2 Octaves Down", 51),
];

const DIMC: &[Setting] = &[
    ON,
    choice("Output", &["M", "ST"], &["Mono", "Stereo"]).start(1.0),
    switch("Dry Signal"),
    switch("Mode 1").start(1.0),
    switch("Mode 2"),
    switch("Mode 3").start(1.0),
    switch("Mode 4"),
];

const fn trim(label: &'static str) -> Setting {
    lin(label, -10.0, 10.0, 41).unit("dB").decimals(1).start(0.0)
}

const THRESHOLD_TRIM: Setting = trim("Threshold");
const GAIN_TRIM: Setting = trim("Gain");
const LOCK: Setting = choice("Lock", &["0|OFF", "1|ON"], &["Off", "On"]);
const BANDS: [&str; 5] = ["Band 1", "Band 2", "Band 3", "Band 4", "Band 5"];
const XOVER: &str = "Crossover";
const LEVELER: &str = "Band Leveling";

const CMB: &[Setting] = &[
    ON,
    choice(
        "Solo Band",
        &["OFF", "Bd1", "Bd2", "Bd3", "Bd4", "Bd5"],
        &["Off", "Band 1", "Band 2", "Band 3", "Band 4", "Band 5"],
    ),
    MIX,
    lin("Attack", 0.0, 19.0, 20).start(5.0),
    log("Release", 20.0, 3000.0, 51).unit("ms").start(500.0),
    switch("Auto Release").start(1.0),
    lin("Speed", 1.0, 10.0, 10).under(LEVELER).start(5.0),
    ON.under(LEVELER),
    lin("Position", -50.0, 50.0, 51).under(XOVER).start(0.0),
    choice("Slope", &["12", "48"], &["12 dB", "48 dB"]).under(XOVER).start(1.0),
    choice(
        "Ratio",
        &[
            "1.1", "1.2", "1.3", "1.5", "1.7", "2|2.0", "2.5", "3|3.0", "3.5", "4|4.0", "5|5.0",
            "7|7.0", "10", "LIM",
        ],
        &[
            "1.1:1", "1.2:1", "1.3:1", "1.5:1", "1.7:1", "2:1", "2.5:1", "3:1", "3.5:1", "4:1",
            "5:1", "7:1", "10:1", "Limiter",
        ],
    )
    .start(7.0),
    lin("Threshold", -40.0, 0.0, 81).unit("dB").decimals(1).start(0.0),
    lin("Gain", -10.0, 10.0, 41).unit("dB").decimals(1).start(0.0),
    THRESHOLD_TRIM.under(BANDS[0]),
    GAIN_TRIM.under(BANDS[0]),
    LOCK.under(BANDS[0]),
    THRESHOLD_TRIM.under(BANDS[1]),
    GAIN_TRIM.under(BANDS[1]),
    LOCK.under(BANDS[1]),
    THRESHOLD_TRIM.under(BANDS[2]),
    GAIN_TRIM.under(BANDS[2]),
    LOCK.under(BANDS[2]),
    THRESHOLD_TRIM.under(BANDS[3]),
    GAIN_TRIM.under(BANDS[3]),
    LOCK.under(BANDS[3]),
    THRESHOLD_TRIM.under(BANDS[4]),
    GAIN_TRIM.under(BANDS[4]),
    LOCK.under(BANDS[4]),
    choice(
        "Meters Show",
        &["GR|GRA|GRB", "PEAK|PEAKA|PEAKB", "SBC|SBCA|SBCB"],
        &["Gain Reduction", "Peaks", "Band Leveling"],
    ),
];

use Group::{Combined, Delay, Drive, Dynamics, Eq, Modulation, Pitch, Reverb, Tone};

/// Every type, in the mixer's order: the place in this list is the number that the mixer
/// uses. Behringer's document has another order. This is the one X AIR Edit reads from a
/// mixer and sends to it. For the types that come in a stereo and a dual
/// version, the dual one starts with the stereo one's values. Behringer lists a few
/// others, but the mixer picks its own when a type is loaded.
#[rustfmt::skip]
pub const EFFECTS: &[Effect] = &[
    effect("HALL", "Hall Reverb", Reverb, "A large, smooth concert hall", HALL),
    effect("AMBI", "Ambience", Reverb, "A little space with no obvious tail", AMBI),
    effect("RPLT", "Rich Plate Reverb", Reverb, "A bright plate with echoes", RPLT),
    effect("ROOM", "Room Reverb", Reverb, "A real room, small to large, with echoes", ROOM),
    effect("CHAM", "Chamber Reverb", Reverb, "A dense, warm echo chamber", CHAM),
    effect("PLAT", "Plate Reverb", Reverb, "The classic bright vocal plate", PLAT),
    effect("VREV", "Vintage Reverb", Reverb, "A 1970s digital reverb", VREV),
    effect("VRM", "Vintage Room", Reverb, "An early digital room that can freeze", VRM),
    effect("GATE", "Gated Reverb", Reverb, "A big reverb that stops suddenly", GATE),
    effect("RVRS", "Reverse Reverb", Reverb, "Swells up instead of dying away", RVRS),
    effect("DLY", "Stereo Delay", Delay, "Echoes, left and right", DLY),
    effect("3TAP", "3-Tap Delay", Delay, "Three echoes placed across the stereo field", TAP3),
    effect("4TAP", "Rhythm Delay", Delay, "Four echoes in a rhythm", TAP4),
    effect("CRS", "Stereo Chorus", Modulation, "Thickens one voice into several", CRS),
    effect("FLNG", "Stereo Flanger", Modulation, "A sweeping jet sound", FLNG),
    effect("PHAS", "Stereo Phaser", Modulation, "A slow, hollow sweep", PHAS),
    effect("DIMC", "Dimensional Chorus", Modulation, "A subtle, spacious chorus with four buttons", DIMC),
    effect("FILT", "Mood Filter", Modulation, "A synthesizer's sweeping filter", FILT),
    effect("ROTA", "Rotary Speaker", Modulation, "An organ's spinning speaker", ROTA),
    effect("PAN", "Tremolo and Panner", Modulation, "Pulses the level or moves it around", TREM),
    dual("SUB", "Sub Octaver", Pitch, "Adds one and two octaves below", SUB),
    effect("D/RV", "Delay and Chamber", Combined, "Echoes with a reverb", D_RV),
    effect("CR/R", "Chorus and Chamber", Combined, "A chorus with a reverb", CR_R),
    effect("FL/R", "Flanger and Chamber", Combined, "A flanger with a reverb", FL_R),
    effect("D/CR", "Delay and Chorus", Combined, "Echoes with a chorus", D_CR),
    effect("D/FL", "Delay and Flanger", Combined, "Echoes with a flanger", D_FL),
    effect("MODD", "Modulation Delay", Delay, "Wavering echoes with a reverb", MODD),
    dual("GEQ2", "Dual Graphic EQ", Eq, "31 bands for each side", GRAPHIC),
    effect("GEQ", "Stereo Graphic EQ", Eq, "31 bands", GRAPHIC),
    dual("TEQ2", "Dual TruEQ", Eq, "31 exact bands for each side", GRAPHIC),
    effect("TEQ", "Stereo TruEQ", Eq, "31 bands that do exactly what the sliders show", GRAPHIC),
    effect("DES2", "Dual De-Esser", Dynamics, "A de-esser for each side", DES2),
    effect("DES", "Stereo De-Esser", Dynamics, "Softens a sharp S", DES),
    effect("P1A", "Stereo Xtec EQ1", Eq, "A vintage tube EQ for lows and highs", P1A),
    dual("P1A2", "Dual Xtec EQ1", Eq, "A vintage EQ for lows and highs on each side", P1A),
    effect("PQ5", "Stereo Xtec EQ5", Eq, "A vintage tube EQ for the mids", PQ5),
    dual("PQ5S", "Dual Xtec EQ5", Eq, "A vintage EQ for the mids on each side", PQ5),
    dual("WAVD", "Wave Designer", Dynamics, "More or less attack and sustain", WAVD),
    effect("LIM", "Precision Limiter", Dynamics, "A hard ceiling for the level", LIM),
    effect("CMB", "Stereo Combinator", Dynamics, "A 5-band compressor for a whole mix", CMB),
    dual("CMB2", "Dual Combinator", Dynamics, "A 5-band compressor for each side", CMB),
    effect("FAC", "Stereo Fair Compressor", Dynamics, "A smooth 1950s tube compressor", FAC),
    effect("FAC1M", "Mid/Side Fair Compressor", Dynamics, "A tube compressor for the middle and one for the sides", FAC1M),
    dual("FAC2", "Dual Fair Compressor", Dynamics, "A smooth tube compressor for each side", FAC),
    effect("LEC", "Stereo Leisure Compressor", Dynamics, "A gentle optical compressor", LEC),
    dual("LEC2", "Dual Leisure Compressor", Dynamics, "A gentle compressor for each side", LEC),
    effect("ULC", "Stereo Ultimo Compressor", Dynamics, "A very fast, punchy compressor", ULC),
    dual("ULC2", "Dual Ultimo Compressor", Dynamics, "A fast compressor for each side", ULC),
    dual("ENH2", "Dual Enhancer", Tone, "An enhancer for each side", ENH2),
    effect("ENH", "Stereo Enhancer", Tone, "Punch and clarity without more level", ENH),
    dual("EXC2", "Dual Exciter", Tone, "An exciter for each side", EXC),
    effect("EXC", "Stereo Exciter", Tone, "Adds air and presence", EXC),
    effect("IMG", "Stereo Imager", Tone, "Places mono and stereo parts separately", IMG),
    effect("EDI", "Edison EX1", Tone, "Makes a stereo sound wider or narrower", EDI),
    dual("SON", "Sound Maxer", Tone, "Clearer lows and highs", SON),
    dual("AMP2", "Dual Guitar Amp", Drive, "A guitar amp for each side", AMP),
    effect("AMP", "Stereo Guitar Amp", Drive, "A guitar amp and its cabinet", AMP),
    dual("DRV2", "Dual Tube Stage", Drive, "Warmth to distortion, set for each side", DRV),
    effect("DRV", "Stereo Tube Stage", Drive, "Warmth to full distortion", DRV),
    effect("PIT2", "Dual Pitch Shifter", Pitch, "Two shifted voices, each with its own pan", PIT2),
    effect("PIT", "Stereo Pitch Shifter", Pitch, "Up to an octave up or down", PIT),
];
