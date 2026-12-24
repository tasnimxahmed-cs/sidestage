//! The parameters this app knows about.
//!
//! This doubles as an allow-list. Anything not registered here cannot be sent, so
//! a bug in the interface can never factory-reset the mixer or change its network.

use std::collections::HashMap;
use std::sync::OnceLock;

use thiserror::Error;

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
}

#[derive(Debug, Clone)]
pub struct Param {
    pub address: String,
    pub kind: Kind,
    pub tier: Tier,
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
}

impl Registry {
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

pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(build)
}

const ON_OFF: Kind = Kind::Int { min: 0, max: 1 };
const FLOAT: Kind = Kind::Float;

const fn choice(max: i32) -> Kind {
    Kind::Int { min: 0, max }
}

fn build() -> Registry {
    let mut all: Vec<Param> = Vec::with_capacity(2_400);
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
            add(Tier::Detail, &format!("{base}/mix/{send:02}"), &[("tap", choice(5))]);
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

    all.sort_by_key(|p| p.tier);
    let index = all.iter().enumerate().map(|(i, p)| (p.address.clone(), i)).collect();
    Registry { ordered: all, index }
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
    fn values_are_checked() {
        let r = registry();
        assert_eq!(r.check("/ch/01/mix/fader", Value::Int(1)), Ok(Value::Float(1.0)));
        assert!(r.check("/ch/01/mix/fader", Value::Float(1.01)).is_err());
        assert!(r.check("/ch/01/mix/fader", Value::Float(f32::NAN)).is_err());
        assert!(r.check("/ch/01/mix/on", Value::Int(2)).is_err());
        assert!(r.check("/ch/01/mix/on", Value::Text("on".into())).is_err());
        assert!(r.check("/ch/01/config/name", Value::Text("x".repeat(17))).is_err());
        assert!(r.check("/-snap/load", Value::Int(0)).is_err());
    }
}
