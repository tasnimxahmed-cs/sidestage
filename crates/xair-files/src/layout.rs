//! Which lines a file has, in X AIR Edit's order, and which values each one holds.

use std::collections::HashMap;
use std::iter::once;
use std::sync::OnceLock;

use crate::effects;
use crate::format::{Format, Law, Spelling};

/// One value on a line.
#[derive(Debug, Clone)]
pub struct Field {
    /// The parameter's full address, such as `/ch/01/mix/fader`.
    pub address: String,
    pub format: Format,
}

/// One line.
#[derive(Debug, Clone)]
pub struct Node {
    pub path: String,
    pub fields: Vec<Field>,
    /// Understood when present, but never missed and never written by us.
    pub optional: bool,
}

#[derive(Debug)]
pub struct Layout {
    pub nodes: Vec<Node>,
    paths: HashMap<String, usize>,
    addresses: HashMap<String, (usize, usize)>,
}

impl Layout {
    fn new(nodes: Vec<Node>) -> Self {
        let paths = nodes.iter().enumerate().map(|(i, n)| (n.path.clone(), i)).collect();
        let addresses = nodes
            .iter()
            .enumerate()
            .flat_map(|(i, n)| {
                n.fields.iter().enumerate().map(move |(j, f)| (f.address.clone(), (i, j)))
            })
            .collect();
        Self { nodes, paths, addresses }
    }

    /// The position in `nodes` of the line that starts with this path.
    pub fn node(&self, path: &str) -> Option<usize> {
        self.paths.get(path).copied()
    }

    /// The line and the field on it that hold a parameter.
    pub fn field(&self, address: &str) -> Option<(usize, usize)> {
        self.addresses.get(address).copied()
    }

    /// How a parameter is spelled.
    pub fn format(&self, address: &str) -> Option<Format> {
        let (node, field) = self.field(address)?;
        Some(self.nodes[node].fields[field].format)
    }
}

/// A complete XR18 scene: 693 lines.
pub fn scene() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| Layout::new(scene_nodes()))
}

/// A channel preset. Addresses are relative: add `/ch/01` for channel 1.
pub fn channel_preset() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| Layout::new(preset_nodes()))
}

pub(crate) const ON_OFF: Format = Format::Choice(&["OFF", "ON"]);
const NAME: Format = Format::Name { max_len: 16 };
const COLOR: Format = Format::Whole { max: 15 };

const INPUTS: &[&str] = &[
    "In01", "In02", "In03", "In04", "In05", "In06", "In07", "In08", "In09", "In10", "In11", "In12",
    "In13", "In14", "In15", "In16", "L", "R", "OFF",
];
const KEYS: &[&str] = &[
    "SELF", "Ch01", "Ch02", "Ch03", "Ch04", "Ch05", "Ch06", "Ch07", "Ch08", "Ch09", "Ch10", "Ch11",
    "Ch12", "Ch13", "Ch14", "Ch15", "Ch16", "Bus1", "Bus2", "Bus3", "Bus4", "Bus5", "Bus6",
];
const USB: &[&str] = &[
    "U01", "U02", "U03", "U04", "U05", "U06", "U07", "U08", "U09", "U10", "U11", "U12", "U13",
    "U14", "U15", "U16", "U17", "U18",
];
const USB_PAIRS: &[&str] =
    &["U0102", "U0304", "U0506", "U0708", "U0910", "U1112", "U1314", "U1516", "U1718"];
/// The first 38 can also feed USB. The USB returns after them can only go to
/// the aux outputs and Ultranet.
const SOURCES: &[&str] = &[
    "Ch01", "Ch02", "Ch03", "Ch04", "Ch05", "Ch06", "Ch07", "Ch08", "Ch09", "Ch10", "Ch11", "Ch12",
    "Ch13", "Ch14", "Ch15", "Ch16", "AuxL", "AuxR", "Fx1L", "Fx1R", "Fx2L", "Fx2R", "Fx3L", "Fx3R",
    "Fx4L", "Fx4R", "Bus1", "Bus2", "Bus3", "Bus4", "Bus5", "Bus6", "Send1", "Send2", "Send3",
    "Send4", "L", "R", "U01", "U02", "U03", "U04", "U05", "U06", "U07", "U08", "U09", "U10", "U11",
    "U12", "U13", "U14", "U15", "U16", "U17", "U18",
];
const USB_SOURCES: &[&str] = SOURCES.split_at(38).0;
const POINTS: &[&str] = &[
    "AIN", "AIN+M", "IN", "IN+M", "PREEQ", "PREEQ+M", "POSTEQ", "POSTEQ+M", "PRE", "PRE+M", "POST",
];
const FILTERS: &[&str] = &["LC6", "LC12", "HC6", "HC12", "1.0", "2.0", "3.0", "5.0", "10.0"];
const RATIOS: &[&str] =
    &["1.1", "1.3", "1.5", "2.0", "2.5", "3.0", "4.0", "5.0", "7.0", "10", "20", "100"];
/// The graphic EQ's bands, which are also the last part of their addresses.
pub const GRAPHIC_BANDS: [&str; 31] = [
    "20", "25", "31.5", "40", "50", "63", "80", "100", "125", "160", "200", "250", "315", "400",
    "500", "630", "800", "1k", "1k25", "1k6", "2k", "2k5", "3k15", "4k", "5k", "6k3", "8k", "10k",
    "12k5", "16k", "20k",
];

const fn linear(min: f64, max: f64, steps: u16, spelling: Spelling) -> Format {
    Format::Number { law: Law::Linear { min, max }, steps, spelling }
}

const fn log(min: f64, max: f64, steps: u16, spelling: Spelling) -> Format {
    Format::Number { law: Law::Log { min, max }, steps, spelling }
}

const WHOLE: Spelling = Spelling::Plain { decimals: 0 };
const ONE_DECIMAL: Spelling = Spelling::Plain { decimals: 1 };
const SIGNED: Spelling = Spelling::Signed { decimals: 1 };

const FADER: Format = Format::Number { law: Law::Fader, steps: 1024, spelling: Spelling::Level };
const SEND_LEVEL: Format =
    Format::Number { law: Law::Fader, steps: 161, spelling: Spelling::Level };
const PAN: Format = linear(-100.0, 100.0, 101, Spelling::Signed { decimals: 0 });
const TRIM: Format = linear(-18.0, 18.0, 145, SIGNED);
const ATTACK: Format = linear(0.0, 120.0, 121, WHOLE);
const HOLD: Format = log(0.02, 2000.0, 101, Spelling::Hold);
const RELEASE: Format = log(5.0, 4000.0, 101, WHOLE);
const FREQUENCY: Format = log(20.0, 20_000.0, 201, Spelling::Hertz { below: 1, above: 2 });

fn node(path: impl Into<String>, fields: &[(&str, Format)]) -> Node {
    let path = path.into();
    let fields = fields
        .iter()
        .map(|(leaf, format)| Field { address: format!("{path}/{leaf}"), format: *format })
        .collect();
    Node { path, fields, optional: false }
}

fn filter(base: &str) -> Node {
    let fields = [("on", ON_OFF), ("type", Format::Choice(FILTERS)), ("f", FREQUENCY)];
    node(format!("{base}/filter"), &fields)
}

fn gate(base: &str) -> [Node; 2] {
    let gate = format!("{base}/gate");
    let fields = [
        ("on", ON_OFF),
        ("mode", Format::Choice(&["EXP2", "EXP3", "EXP4", "GATE", "DUCK"])),
        ("thr", linear(-80.0, 0.0, 161, ONE_DECIMAL)),
        ("range", linear(3.0, 60.0, 58, ONE_DECIMAL)),
        ("attack", ATTACK),
        ("hold", HOLD),
        ("release", RELEASE),
        ("keysrc", Format::Choice(KEYS)),
    ];
    [node(&gate, &fields), filter(&gate)]
}

fn compressor(base: &str) -> [Node; 2] {
    let dyn_ = format!("{base}/dyn");
    let mut fields = vec![
        ("on", ON_OFF),
        ("mode", Format::Choice(&["COMP", "EXP"])),
        ("det", Format::Choice(&["PEAK", "RMS"])),
        ("env", Format::Choice(&["LIN", "LOG"])),
        ("thr", linear(-60.0, 0.0, 121, ONE_DECIMAL)),
        ("ratio", Format::Choice(RATIOS)),
        ("knee", linear(0.0, 5.0, 6, WHOLE)),
        ("mgain", linear(0.0, 24.0, 49, Spelling::Plain { decimals: 2 })),
        ("attack", ATTACK),
        ("hold", HOLD),
        ("release", RELEASE),
        ("mix", linear(0.0, 100.0, 51, WHOLE)),
        ("keysrc", Format::Choice(KEYS)),
        ("auto", ON_OFF),
    ];
    if base == "/lr" {
        fields.retain(|(leaf, _)| *leaf != "keysrc");
    }
    [node(&dyn_, &fields), filter(&dyn_)]
}

fn insert(base: &str) -> Node {
    let slots: &[&str] = if base == "/lr" {
        &["OFF", "Fx1", "Fx2", "Fx3", "Fx4"]
    } else {
        &["OFF", "Fx1A", "Fx1B", "Fx2A", "Fx2B", "Fx3A", "Fx3B", "Fx4A", "Fx4B"]
    };
    node(format!("{base}/insert"), &[("on", ON_OFF), ("fxslot", Format::Choice(slots))])
}

/// The switch line, then one line per band.
fn eq(base: &str, bands: usize) -> Vec<Node> {
    let mode = ("mode", Format::Choice(&["PEQ", "GEQ", "TEQ"]));
    let switches = [("on", ON_OFF), mode];
    let band = [
        ("type", Format::Choice(&["LCut", "LShv", "PEQ", "VEQ", "HShv", "HCut"])),
        ("f", FREQUENCY),
        ("g", linear(-15.0, 15.0, 121, Spelling::Signed { decimals: 2 })),
        ("q", log(10.0, 0.3, 72, Spelling::Q)),
    ];
    // Only the six-band EQs of the buses and main have a graphic mode.
    let shown = if bands == 6 { &switches[..] } else { &switches[..1] };
    once(node(format!("{base}/eq"), shown))
        .chain((1..=bands).map(|n| node(format!("{base}/eq/{n}"), &band)))
        .collect()
}

fn graphic_eq(base: &str) -> Node {
    let level = linear(-15.0, 15.0, 61, ONE_DECIMAL);
    node(format!("{base}/geq"), &GRAPHIC_BANDS.map(|band| (band, level)))
}

/// On, fader, to main and pan, then the ten sends.
fn mix_and_sends(base: &str) -> Vec<Node> {
    let sends = (1..=10).map(|n| {
        // Only a bus can be a subgroup. X AIR Edit turns `GRP` on an FX send into `POST`.
        let tap: &[&str] = if n <= 6 {
            &["IN", "PREEQ", "POSTEQ", "PRE", "POST", "GRP"]
        } else {
            &["IN", "PREEQ", "POSTEQ", "PRE", "POST|GRP"]
        };
        let tap = Format::Choice(tap);
        let send = [("level", SEND_LEVEL), ("grpon", ON_OFF), ("tap", tap), ("pan", PAN)];
        // Sends 1 to 6 are buses. The odd one of each pair holds the pan.
        let has_pan = n <= 6 && n % 2 == 1;
        node(format!("{base}/mix/{n:02}"), if has_pan { &send[..] } else { &send[..3] })
    });
    once(mix(base)).chain(sends).collect()
}

fn mix(base: &str) -> Node {
    let fields = [("on", ON_OFF), ("fader", FADER), ("lr", ON_OFF), ("pan", PAN)];
    node(format!("{base}/mix"), &fields)
}

fn groups(base: &str) -> Node {
    node(format!("{base}/grp"), &[("dca", Format::Groups), ("mute", Format::Groups)])
}

fn return_config(base: &str) -> [Node; 2] {
    let config = [("name", NAME), ("color", COLOR), ("rtnsrc", Format::Choice(USB_PAIRS))];
    [
        node(format!("{base}/config"), &config),
        node(format!("{base}/preamp"), &[("rtntrim", TRIM), ("rtnsw", ON_OFF)]),
    ]
}

fn channel(base: &str) -> Vec<Node> {
    let config = [
        ("name", NAME),
        ("color", COLOR),
        ("insrc", Format::Choice(INPUTS)),
        ("rtnsrc", Format::Choice(USB)),
    ];
    let preamp = [
        ("rtntrim", TRIM),
        ("rtnsw", ON_OFF),
        ("invert", ON_OFF),
        ("hpon", ON_OFF),
        ("hpf", log(20.0, 400.0, 101, Spelling::Padded { width: 3 })),
    ];
    let automix = [
        ("group", Format::Choice(&["OFF", "X", "Y"])),
        ("weight", linear(-12.0, 12.0, 49, Spelling::Weight)),
    ];
    let mut nodes =
        vec![node(format!("{base}/config"), &config), node(format!("{base}/preamp"), &preamp)];
    nodes.extend(gate(base));
    nodes.extend(compressor(base));
    nodes.push(insert(base));
    nodes.extend(eq(base, 4));
    nodes.extend(mix_and_sends(base));
    nodes.push(groups(base));
    nodes.push(node(format!("{base}/automix"), &automix));
    nodes
}

fn config_nodes() -> Vec<Node> {
    let switches = |path: &str, leaves: &[&str]| {
        node(path, &leaves.iter().map(|leaf| (*leaf, ON_OFF)).collect::<Vec<_>>())
    };
    let listen = Format::Choice(&["PFL", "AFL"]);
    let sources = Format::Choice(&[
        "OFF", "LR", "LRPFL", "LRAFL", "AUX", "U1718", "Bus1", "Bus2", "Bus3", "Bus4", "Bus5",
        "Bus6", "Bus12", "Bus34", "Bus56",
    ]);
    let solo = [
        ("level", SEND_LEVEL),
        ("source", sources),
        ("sourcetrim", linear(-18.0, 18.0, 73, ONE_DECIMAL)),
        ("chmode", listen),
        ("busmode", listen),
        // The parameter list says 40 steps, but then the -20 in real files could not exist.
        ("dimatt", linear(-40.0, 0.0, 41, WHOLE)),
        ("dim", ON_OFF),
        ("mono", ON_OFF),
        ("mute", ON_OFF),
        ("dimpfl", ON_OFF),
    ];
    vec![
        switches(
            "/config/chlink",
            &["1-2", "3-4", "5-6", "7-8", "9-10", "11-12", "13-14", "15-16"],
        ),
        switches("/config/buslink", &["1-2", "3-4", "5-6"]),
        switches("/config/linkcfg", &["preamp", "eq", "dyn", "fdrmute"]),
        node("/config/solo", &solo),
        switches("/config/amixenable", &["X", "Y"]),
        switches("/config/amixlock", &["X", "Y"]),
        switches("/config/mute", &["1", "2", "3", "4"]),
    ]
}

fn output_nodes() -> Vec<Node> {
    let label = [("name", NAME), ("color", COLOR)];
    let mut nodes = Vec::new();
    for base in (1..=6).map(|n| format!("/bus/{n}")) {
        nodes.push(node(format!("{base}/config"), &label));
        nodes.extend(compressor(&base));
        nodes.push(insert(&base));
        nodes.extend(eq(&base, 6));
        nodes.push(graphic_eq(&base));
        nodes.push(mix(&base));
        nodes.push(groups(&base));
    }
    for base in (1..=4).map(|n| format!("/fxsend/{n}")) {
        nodes.push(node(format!("{base}/config"), &label));
        nodes.push(node(format!("{base}/mix"), &[("on", ON_OFF), ("fader", FADER)]));
        nodes.push(groups(&base));
    }
    nodes.push(node("/lr/config", &label));
    nodes.extend(compressor("/lr"));
    nodes.push(insert("/lr"));
    nodes.extend(eq("/lr", 6));
    nodes.push(graphic_eq("/lr"));
    nodes.push(node("/lr/mix", &[("on", ON_OFF), ("fader", FADER), ("pan", PAN)]));
    for base in (1..=4).map(|n| format!("/dca/{n}")) {
        nodes.push(node(&base, &[("on", ON_OFF), ("fader", FADER)]));
        nodes.push(node(format!("{base}/config"), &label));
    }
    nodes
}

fn effect_and_routing_nodes() -> Vec<Node> {
    let kind = Format::Choice(effects::TYPES);
    let numbers: Vec<String> = (1..=64).map(|n| format!("{n:02}")).collect();
    let settings: Vec<(&str, Format)> = numbers
        .iter()
        .enumerate()
        .map(|(i, leaf)| (leaf.as_str(), Format::EffectSetting(i)))
        .collect();
    let mut nodes = Vec::new();
    for slot in 1..=4 {
        nodes.push(node(format!("/fx/{slot}"), &[("type", kind), ("insert", ON_OFF)]));
        nodes.push(node(format!("/fx/{slot}/par"), &settings));
    }

    let main = Format::Choice(&[
        "LR", "MON", "U0102", "U0304", "U0506", "U0708", "U0910", "U1112", "U1314", "U1516",
        "U1718",
    ]);
    nodes.extend((1..=2).map(|n| node(format!("/routing/main/{n:02}"), &[("src", main)])));
    for (output, count, sources) in
        [("aux", 6, SOURCES), ("p16", 16, SOURCES), ("usb", 18, USB_SOURCES)]
    {
        let route = [("src", Format::Choice(sources)), ("pos", Format::Choice(POINTS))];
        nodes.extend((1..=count).map(|n| node(format!("/routing/{output}/{n:02}"), &route)));
    }

    let mic = [("gain", linear(-12.0, 60.0, 145, SIGNED)), ("phantom", ON_OFF)];
    let line = [("gain", linear(-12.0, 20.0, 65, SIGNED))];
    nodes.extend((1..=16).map(|n| node(format!("/headamp/{n:02}"), &mic)));
    nodes.extend((17..=24).map(|n| node(format!("/headamp/{n:02}"), &line)));
    nodes
}

fn scene_nodes() -> Vec<Node> {
    let mut nodes = config_nodes();
    for n in 1..=16 {
        nodes.extend(channel(&format!("/ch/{n:02}")));
    }
    for base in once("/rtn/aux".to_owned()).chain((1..=4).map(|n| format!("/rtn/{n}"))) {
        nodes.extend(return_config(&base));
        nodes.extend(eq(&base, 4));
        nodes.extend(mix_and_sends(&base));
        nodes.push(groups(&base));
    }
    nodes.extend(output_nodes());
    nodes.extend(effect_and_routing_nodes());
    nodes
}

fn preset_nodes() -> Vec<Node> {
    // The name and color have a line each here, so the line is the parameter.
    let single = |path: &str, format| Node {
        path: path.into(),
        fields: vec![Field { address: path.into(), format }],
        optional: false,
    };
    let mut nodes = vec![single("/config/name", NAME), single("/config/color", COLOR)];
    let rest: Vec<Node> = channel("").into_iter().filter(|n| n.path != "/config").collect();
    let expected =
        |path: &str| ["/preamp", "/gate", "/eq", "/dyn"].iter().any(|p| path.starts_with(p));
    for group in ["/preamp", "/gate", "/eq", "/dyn"] {
        nodes.extend(rest.iter().filter(|n| n.path.starts_with(group)).cloned());
    }
    // X AIR Edit's own presets also hold sends and more. They are accepted, but
    // ours leave them out so that loading one never moves a fader.
    nodes.extend(
        rest.into_iter().filter(|n| !expected(&n.path)).map(|n| Node { optional: true, ..n }),
    );
    nodes
}
