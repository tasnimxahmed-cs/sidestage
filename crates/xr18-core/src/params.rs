//! The parameters this app knows about.
//!
//! This doubles as an allow-list. Anything not registered here cannot be sent, so
//! a bug in the interface can never factory-reset the mixer or change its network.

use std::collections::HashMap;
use std::sync::OnceLock;

use thiserror::Error;

use xr18_effects::Position;

use crate::osc::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 0.0..=1.0. The interface converts to dB, Hz, ms and so on.
    Float,
    Int {
        min: i32,
        max: i32,
    },
    Text {
        max_len: usize,
    },
    /// A setting of an effect: a Float or an Int, depending on the effect loaded.
    /// Only `xair-files` knows which. JSON cannot tell 1 from 1.0, so the
    /// interface must not write these itself.
    Effect,
    /// Causes something to happen instead of holding a value. Never read back.
    Trigger {
        min: i32,
        max: i32,
    },
}

/// Read order after connecting, most visible first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Surface,
    Detail,
    Library,
    /// Only needed for scene files, so it never holds up anything on screen.
    Files,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub address: String,
    pub kind: Kind,
    pub tier: Tier,
}

/// Parameters that the mixer also tells and takes together: `/ch/01/mix` is on, fader, to main and pan.
/// X AIR Edit only ever asks for whole lines. They are the lines of a scene file, in the same order.
#[derive(Debug, Clone)]
pub struct Line {
    pub address: String,
    pub params: Vec<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParamError {
    #[error("{0} is not a parameter this app can change")]
    Unknown(String),
    #[error("{0} was given a value of the wrong type")]
    WrongType(String),
    #[error("{0} was given a value outside its range")]
    OutOfRange(String),
}

pub struct Registry {
    ordered: Vec<Param>,
    index: HashMap<String, usize>,
    lines: HashMap<String, Line>,
}

impl Registry {
    /// The line with this address.
    pub fn line(&self, address: &str) -> Option<&Line> {
        self.lines.get(address)
    }

    /// The line that holds this parameter. None if it has no company there.
    pub fn line_of(&self, address: &str) -> Option<&Line> {
        self.lines.get(address.rsplit_once('/')?.0)
    }

    pub fn get(&self, address: &str) -> Option<&Param> {
        self.index.get(address).map(|i| &self.ordered[*i])
    }

    /// Every parameter, in the order it should be read.
    pub fn iter(&self) -> impl Iterator<Item = &Param> {
        self.ordered.iter()
    }

    /// Checks a value from the interface and converts it to the mixer's type.
    pub fn check(&self, address: &str, value: Value) -> Result<Value, ParamError> {
        let param = self.get(address).ok_or_else(|| ParamError::Unknown(address.into()))?;
        let wrong_type = || ParamError::WrongType(address.into());
        let out_of_range = || ParamError::OutOfRange(address.into());
        match (param.kind, value) {
            (Kind::Float, Value::Float(v)) if (0.0..=1.0).contains(&v) => Ok(Value::Float(v)),
            // JSON does not tell 1 from 1.0.
            (Kind::Float, Value::Int(v @ 0..=1)) => Ok(Value::Float(v as f32)),
            (Kind::Float, Value::Float(_) | Value::Int(_)) => Err(out_of_range()),
            (Kind::Effect, Value::Float(v)) if (0.0..=1.0).contains(&v) => Ok(Value::Float(v)),
            (Kind::Effect, Value::Int(v @ 0..=MAX_EFFECT_CHOICE)) => Ok(Value::Int(v)),
            (Kind::Effect, Value::Float(_) | Value::Int(_)) => Err(out_of_range()),
            (Kind::Int { min, max } | Kind::Trigger { min, max }, Value::Int(v)) => {
                if (min..=max).contains(&v) { Ok(Value::Int(v)) } else { Err(out_of_range()) }
            }
            (Kind::Text { max_len }, Value::Text(t)) => {
                if t.len() <= max_len && !t.chars().any(char::is_control) {
                    Ok(Value::Text(t))
                } else {
                    Err(out_of_range())
                }
            }
            _ => Err(wrong_type()),
        }
    }
}

/// The slot (`/fx/1`) and place, counted from 0, of an effect setting's address.
pub fn effect_setting(address: &str) -> Option<(&str, usize)> {
    let (slot, setting) = address.split_once("/par/")?;
    Some((slot, setting.parse::<usize>().ok()?.checked_sub(1)?))
}

/// Gives a value the type its address expects. Only effect settings change here: what
/// one is depends on the effect in its slot, which `read` looks up. `None` if that
/// effect is not known, or cannot have this value.
pub fn fit(address: &str, value: Value, read: impl Fn(&str) -> Option<Value>) -> Option<Value> {
    let Some((slot, place)) = effect_setting(address) else { return Some(value) };
    let Some(Value::Int(kind)) = read(&format!("{slot}/type")) else { return None };
    let setting = xr18_effects::effect(kind)?.setting(place)?;
    let number = match value {
        Value::Float(v) => f64::from(v),
        Value::Int(v) => f64::from(v),
        Value::Text(_) => return None,
    };
    Some(match setting.fit(number)? {
        Position::Float(v) => Value::Float(v),
        Position::Int(v) => Value::Int(v),
    })
}

/// Whether the mixer only knows this parameter as part of its line. Seen on an XR18 on 26 December 2026:
/// it never answered for `/ch/01/insert/fxslot`, the name in the published list, on any of its 23 strips.
pub fn only_in_line(address: &str) -> bool {
    address.ends_with("/insert/fxslot")
}

pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(build)
}

const ON_OFF: Kind = Kind::Int { min: 0, max: 1 };
const FLOAT: Kind = Kind::Float;
/// More than the longest list of choices any effect setting has.
const MAX_EFFECT_CHOICE: i32 = 19;
/// The graphic EQ's bands are named after their frequencies.
const GRAPHIC_BANDS: [&str; 31] = [
    "20", "25", "31.5", "40", "50", "63", "80", "100", "125", "160", "200", "250", "315", "400",
    "500", "630", "800", "1k", "1k25", "1k6", "2k", "2k5", "3k15", "4k", "5k", "6k3", "8k", "10k",
    "12k5", "16k", "20k",
];

/// The order of the values on each kind of line. A line can lack some of them. Those not listed here
/// are registered in their order below. `xair-files` tests this against the lines of a file.
const ORDERS: [&[&str]; 14] = [
    &["name", "color", "insrc", "rtnsrc"],
    &["rtntrim", "rtnsw", "invert", "hpon", "hpf"],
    &["on", "mode", "thr", "range", "attack", "hold", "release", "keysrc"],
    &[
        "on", "mode", "det", "env", "thr", "ratio", "knee", "mgain", "attack", "hold", "release",
        "mix", "keysrc", "auto",
    ],
    &["on", "type", "f"],
    &["on", "fxslot"],
    &["on", "mode"],
    &["type", "f", "g", "q"],
    &["on", "fader", "lr", "pan"],
    &["level", "grpon", "tap", "pan"],
    &["dca", "mute"],
    &["src", "pos"],
    &["gain", "phantom"],
    &["type", "insert"],
];

fn lines(params: &[Param]) -> HashMap<String, Line> {
    let mut lines: HashMap<String, Line> = HashMap::new();
    for param in params {
        // The mixer's own state is no part of a scene, so nothing shows how its lines look.
        let Some((base, _)) = param.address.rsplit_once('/') else { continue };
        if !base.starts_with("/-") {
            let empty = || Line { address: base.to_owned(), params: Vec::new() };
            lines.entry(base.to_owned()).or_insert_with(empty).params.push(param.address.clone());
        }
    }
    lines.retain(|_, line| line.params.len() > 1);
    for (base, line) in &mut lines {
        let leaf = |address: &str| address[base.len() + 1..].to_owned();
        let place = |order: &[&str], address: &str| order.iter().position(|l| *l == leaf(address));
        let order =
            ORDERS.iter().find(|order| line.params.iter().all(|p| place(order, p).is_some()));
        if let Some(order) = order {
            line.params.sort_by_key(|address| place(order, address));
        }
    }
    lines
}

const fn choice(max: i32) -> Kind {
    Kind::Int { min: 0, max }
}

fn build() -> Registry {
    let mut all: Vec<Param> = Vec::with_capacity(3_100);
    let mut add = |tier: Tier, base: &str, leaves: &[(&str, Kind)]| {
        for (leaf, kind) in leaves {
            all.push(Param { address: format!("{base}/{leaf}"), kind: *kind, tier });
        }
    };

    let label = [("name", Kind::Text { max_len: 16 }), ("color", choice(15))];
    let fader = [("on", ON_OFF), ("fader", FLOAT)];
    let to_main = [("lr", ON_OFF), ("pan", FLOAT)];
    let groups = [("dca", choice(15)), ("mute", choice(15))];

    let channels: Vec<String> = (1..=16).map(|n| format!("/ch/{n:02}")).collect();
    let returns: Vec<String> =
        (1..=4).map(|n| format!("/rtn/{n}")).chain(["/rtn/aux".to_owned()]).collect();
    let buses: Vec<String> = (1..=6).map(|n| format!("/bus/{n}")).collect();
    let fx_sends: Vec<String> = (1..=4).map(|n| format!("/fxsend/{n}")).collect();
    let dcas: Vec<String> = (1..=4).map(|n| format!("/dca/{n}")).collect();
    let main = "/lr".to_owned();

    for base in channels.iter().chain(&returns).chain(&buses).chain(&fx_sends).chain([&main]) {
        add(Tier::Surface, &format!("{base}/config"), &label);
        add(Tier::Surface, &format!("{base}/mix"), &fader);
        if base != &main {
            add(Tier::Detail, &format!("{base}/grp"), &groups);
        }
    }
    for base in &dcas {
        add(Tier::Surface, &format!("{base}/config"), &label);
        add(Tier::Surface, base, &fader);
    }
    for base in channels.iter().chain(&returns).chain(&buses) {
        add(Tier::Surface, &format!("{base}/mix"), &to_main);
    }
    add(Tier::Surface, "/lr/mix", &[("pan", FLOAT)]);

    for base in channels.iter().chain(&returns) {
        for send in 1..=10 {
            add(Tier::Surface, &format!("{base}/mix/{send:02}"), &[("level", FLOAT)]);
            add(
                Tier::Detail,
                &format!("{base}/mix/{send:02}"),
                &[("tap", choice(if send <= 6 { 5 } else { 4 }))],
            );
        }
    }

    for base in &channels {
        add(Tier::Detail, &format!("{base}/config"), &[("insrc", choice(18))]);
        add(
            Tier::Detail,
            &format!("{base}/preamp"),
            &[("invert", ON_OFF), ("hpon", ON_OFF), ("hpf", FLOAT)],
        );
        add(
            Tier::Detail,
            &format!("{base}/gate"),
            &[
                ("on", ON_OFF),
                ("mode", choice(4)),
                ("thr", FLOAT),
                ("range", FLOAT),
                ("attack", FLOAT),
                ("hold", FLOAT),
                ("release", FLOAT),
            ],
        );
    }

    for base in channels.iter().chain(&buses).chain([&main]) {
        add(
            Tier::Detail,
            &format!("{base}/dyn"),
            &[
                ("on", ON_OFF),
                ("mode", choice(1)),
                ("det", choice(1)),
                ("env", choice(1)),
                ("thr", FLOAT),
                ("ratio", choice(11)),
                ("knee", FLOAT),
                ("mgain", FLOAT),
                ("attack", FLOAT),
                ("hold", FLOAT),
                ("release", FLOAT),
                ("mix", FLOAT),
                ("auto", ON_OFF),
            ],
        );
    }

    let four = channels.iter().chain(&returns).map(|b| (b, 4));
    let six = buses.iter().chain([&main]).map(|b| (b, 6));
    for (base, bands) in four.chain(six) {
        add(Tier::Detail, &format!("{base}/eq"), &[("on", ON_OFF)]);
        if bands == 6 {
            add(Tier::Detail, &format!("{base}/eq"), &[("mode", choice(2))]);
        }
        for band in 1..=bands {
            add(
                Tier::Detail,
                &format!("{base}/eq/{band}"),
                &[("type", choice(5)), ("f", FLOAT), ("g", FLOAT), ("q", FLOAT)],
            );
        }
    }

    for input in 1..=18 {
        add(Tier::Detail, &format!("/headamp/{input:02}"), &[("gain", FLOAT)]);
        if input <= 16 {
            add(Tier::Detail, &format!("/headamp/{input:02}"), &[("phantom", ON_OFF)]);
        }
    }

    for group in 1..=4 {
        add(Tier::Surface, "/config/mute", &[(&group.to_string(), ON_OFF)]);
    }
    for strip in 1..=54 {
        add(Tier::Surface, "/-stat/solosw", &[(&format!("{strip:02}"), ON_OFF)]);
    }
    add(Tier::Surface, "/-action", &[("clearsolo", Kind::Trigger { min: 1, max: 1 })]);

    let slot = Kind::Trigger { min: 1, max: 64 };
    add(
        Tier::Surface,
        "/-snap",
        &[
            ("index", Kind::Int { min: 0, max: 64 }),
            ("name", Kind::Text { max_len: 31 }),
            ("load", slot),
            ("save", slot),
        ],
    );
    for snap in 1..=64 {
        add(Tier::Library, &format!("/-snap/{snap:02}"), &[("name", Kind::Text { max_len: 31 })]);
    }

    // From here on: what a scene file holds beyond the above.
    let filter = [("on", ON_OFF), ("type", choice(8)), ("f", FLOAT)];
    for base in channels.iter().chain(&returns) {
        for send in 1..=10 {
            add(Tier::Files, &format!("{base}/mix/{send:02}"), &[("grpon", ON_OFF)]);
            // Sends 1 to 6 are buses. The odd one of each pair holds the pan.
            if send <= 6 && send % 2 == 1 {
                add(Tier::Files, &format!("{base}/mix/{send:02}"), &[("pan", FLOAT)]);
            }
        }
        add(Tier::Detail, &format!("{base}/preamp"), &[("rtntrim", FLOAT), ("rtnsw", ON_OFF)]);
    }
    for base in &channels {
        add(Tier::Detail, &format!("{base}/config"), &[("rtnsrc", choice(17))]);
        add(Tier::Files, &format!("{base}/gate"), &[("keysrc", choice(22))]);
        add(Tier::Files, &format!("{base}/gate/filter"), &filter);
        add(Tier::Files, &format!("{base}/automix"), &[("group", choice(2)), ("weight", FLOAT)]);
    }
    for base in &returns {
        add(Tier::Detail, &format!("{base}/config"), &[("rtnsrc", choice(8))]);
    }
    for base in channels.iter().chain(&buses).chain([&main]) {
        let slots = if base == &main { 4 } else { 8 };
        add(Tier::Files, &format!("{base}/dyn/filter"), &filter);
        add(Tier::Detail, &format!("{base}/insert"), &[("on", ON_OFF), ("fxslot", choice(slots))]);
        if base != &main {
            add(Tier::Files, &format!("{base}/dyn"), &[("keysrc", choice(22))]);
        }
    }
    for base in buses.iter().chain([&main]) {
        add(Tier::Files, &format!("{base}/geq"), &GRAPHIC_BANDS.map(|band| (band, FLOAT)));
    }
    for input in 19..=24 {
        add(Tier::Files, &format!("/headamp/{input:02}"), &[("gain", FLOAT)]);
    }

    for pair in ["1-2", "3-4", "5-6", "7-8", "9-10", "11-12", "13-14", "15-16"] {
        add(Tier::Files, "/config/chlink", &[(pair, ON_OFF)]);
    }
    for pair in ["1-2", "3-4", "5-6"] {
        add(Tier::Files, "/config/buslink", &[(pair, ON_OFF)]);
    }
    for what in ["preamp", "eq", "dyn", "fdrmute"] {
        add(Tier::Files, "/config/linkcfg", &[(what, ON_OFF)]);
    }
    for group in ["amixenable", "amixlock"] {
        add(Tier::Files, &format!("/config/{group}"), &[("X", ON_OFF), ("Y", ON_OFF)]);
    }
    add(
        Tier::Files,
        "/config/solo",
        &[
            ("level", FLOAT),
            ("source", choice(14)),
            ("sourcetrim", FLOAT),
            ("chmode", choice(1)),
            ("busmode", choice(1)),
            ("dimatt", FLOAT),
            ("dim", ON_OFF),
            ("mono", ON_OFF),
            ("mute", ON_OFF),
            ("dimpfl", ON_OFF),
        ],
    );

    for output in 1..=2 {
        add(Tier::Detail, &format!("/routing/main/{output:02}"), &[("src", choice(10))]);
    }
    for (group, count, sources) in [("aux", 6, 55), ("p16", 16, 55), ("usb", 18, 37)] {
        for output in 1..=count {
            let route = [("src", choice(sources)), ("pos", choice(10))];
            add(Tier::Detail, &format!("/routing/{group}/{output:02}"), &route);
        }
    }

    for slot in 1..=4 {
        add(Tier::Detail, &format!("/fx/{slot}"), &[("type", choice(60)), ("insert", ON_OFF)]);
    }
    // Last of all, in case a mixer does not answer for settings an effect lacks.
    for slot in 1..=4 {
        for setting in 1..=64 {
            add(
                Tier::Files,
                &format!("/fx/{slot}/par"),
                &[(&format!("{setting:02}"), Kind::Effect)],
            );
        }
    }

    all.sort_by_key(|p| p.tier);
    let index = all.iter().enumerate().map(|(i, p)| (p.address.clone(), i)).collect();
    let lines = lines(&all);
    Registry { ordered: all, index, lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_unique() {
        let registry = registry();
        assert_eq!(registry.index.len(), registry.ordered.len());
    }

    #[test]
    fn visible_things_are_read_first() {
        let tiers: Vec<Tier> = registry().iter().map(|p| p.tier).collect();
        assert!(tiers.is_sorted());
    }

    #[test]
    fn dangerous_addresses_are_refused() {
        for address in ["/-action/initall", "/-prefs/lan/mode", "/-snap/delete", "/-action/updnet"]
        {
            assert!(matches!(
                registry().check(address, Value::Int(1)),
                Err(ParamError::Unknown(_))
            ));
        }
    }

    #[test]
    fn effect_settings_follow_the_effect_in_their_slot() {
        // A sub octaver: On is a choice, Dry a number. The interface sends 1 for both.
        let sub = |address: &str| (address == "/fx/1/type").then_some(Value::Int(20));
        assert_eq!(fit("/fx/1/par/01", Value::Int(1), sub), Some(Value::Int(1)));
        assert_eq!(fit("/fx/1/par/03", Value::Int(1), sub), Some(Value::Float(1.0)));
        assert_eq!(fit("/fx/1/par/01", Value::Float(0.4), sub), None);
        assert_eq!(fit("/fx/1/par/11", Value::Int(0), sub), None);
        assert_eq!(fit("/fx/2/par/01", Value::Int(1), sub), None);
        assert_eq!(fit("/ch/01/mix/on", Value::Int(1), sub), Some(Value::Int(1)));
    }

    #[test]
    fn values_are_checked() {
        let r = registry();
        assert_eq!(r.check("/ch/01/mix/fader", Value::Int(1)), Ok(Value::Float(1.0)));
        assert!(r.check("/ch/01/mix/fader", Value::Float(1.01)).is_err());
        assert!(r.check("/ch/01/mix/fader", Value::Float(f32::NAN)).is_err());
        assert!(r.check("/ch/01/mix/on", Value::Int(2)).is_err());
        assert!(r.check("/ch/01/mix/on", Value::Text("on".into())).is_err());
        assert!(r.check("/ch/01/config/name", Value::Text("x".repeat(17))).is_err());
        assert!(r.check("/-snap/load", Value::Int(0)).is_err());
        assert_eq!(r.check("/fx/1/par/01", Value::Float(0.5)), Ok(Value::Float(0.5)));
        assert_eq!(r.check("/fx/1/par/01", Value::Int(4)), Ok(Value::Int(4)));
        assert!(r.check("/fx/1/par/01", Value::Int(20)).is_err());
        assert!(r.check("/fx/1/par/01", Value::Text("HALL".into())).is_err());
    }
}
