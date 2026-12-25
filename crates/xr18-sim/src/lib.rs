//! A pretend XR18: answers reads and writes, pushes changes to other clients,
//! streams meters and recalls snapshots. It can also misbehave on purpose.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior, interval};
use xr18_core::meters;
use xr18_core::osc::{Arg, Message, Value};
use xr18_core::params::{Kind, only_in_line, registry};
use xr18_core::scale::fader_to_db;
use xr18_effects::Position;

const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CLIENTS: usize = 8;

pub type Params = HashMap<String, Value>;

struct Shared {
    params: Mutex<Params>,
    silent: AtomicBool,
    /// Ignore every n-th incoming packet. 0 ignores none.
    drop_every: AtomicU32,
    received: AtomicU32,
    refused: Mutex<HashSet<String>>,
    /// How long an answer takes, in milliseconds, and up to how much longer.
    delay: AtomicU32,
    jitter: AtomicU32,
    /// Lines such as `/ch/01/mix` get no answer.
    no_lines: AtomicBool,
}

impl Shared {
    fn params(&self) -> MutexGuard<'_, Params> {
        self.params.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Sim {
    shared: Arc<Shared>,
    port: u16,
    task: JoinHandle<()>,
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Sim {
    /// Starts the mixer. Port 0 picks a free one.
    pub async fn start(ip: Ipv4Addr, port: u16) -> std::io::Result<Self> {
        let socket = UdpSocket::bind((ip, port)).await?;
        let port = socket.local_addr()?.port();
        let shared = Arc::new(Shared {
            params: Mutex::new(opening_state()),
            silent: AtomicBool::new(false),
            drop_every: AtomicU32::new(0),
            received: AtomicU32::new(0),
            refused: Mutex::new(HashSet::new()),
            delay: AtomicU32::new(0),
            jitter: AtomicU32::new(0),
            no_lines: AtomicBool::new(false),
        });
        let desk = Desk {
            socket: Arc::new(socket),
            shared: Arc::clone(&shared),
            remotes: HashMap::new(),
            meter_clients: HashMap::new(),
            snapshots: HashMap::new(),
            sent: AtomicU32::new(0),
            frame: 0,
        };
        Ok(Self { shared, port, task: tokio::spawn(desk.run()) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Reads a value straight from the desk, bypassing the network.
    pub fn get(&self, address: &str) -> Option<Value> {
        self.shared.params().get(address).cloned()
    }

    /// Pulls the network cable out, or plugs it back in.
    pub fn set_silent(&self, silent: bool) {
        self.shared.silent.store(silent, Ordering::Relaxed);
    }

    /// Loses every n-th incoming packet. 0 loses none.
    pub fn set_drop_every(&self, n: u32) {
        self.shared.drop_every.store(n, Ordering::Relaxed);
    }

    /// Answers this many milliseconds later, or up to `jitter` more, like a poor Wi-Fi.
    pub fn set_delay(&self, delay: u32, jitter: u32) {
        self.shared.delay.store(delay, Ordering::Relaxed);
        self.shared.jitter.store(jitter, Ordering::Relaxed);
    }

    /// How many packets came in so far, lost ones included.
    pub fn received(&self) -> u32 {
        self.shared.received.load(Ordering::Relaxed)
    }

    /// Answers for single parameters only.
    pub fn set_no_lines(&self) {
        self.shared.no_lines.store(true, Ordering::Relaxed);
    }
}

impl Sim {
    /// Ignores every attempt to change this parameter.
    pub fn refuse(&self, address: &str) {
        let mut refused = self.shared.refused.lock().unwrap_or_else(PoisonError::into_inner);
        refused.insert(address.to_owned());
    }
}

struct Desk {
    socket: Arc<UdpSocket>,
    shared: Arc<Shared>,
    remotes: HashMap<SocketAddr, Instant>,
    meter_clients: HashMap<(SocketAddr, u8), Instant>,
    snapshots: HashMap<i32, Params>,
    sent: AtomicU32,
    frame: u32,
}

impl Desk {
    async fn run(mut self) {
        let mut tick = interval(Duration::from_millis(50));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut buffer = vec![0_u8; 4_096];
        loop {
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let Ok((len, from)) = received else { continue };
                    let received = self.shared.received.fetch_add(1, Ordering::Relaxed) + 1;
                    let n = self.shared.drop_every.load(Ordering::Relaxed);
                    if n > 0 && received.is_multiple_of(n) {
                        continue;
                    }
                    if let Ok(message) = Message::decode(&buffer[..len]) {
                        self.on_message(message, from).await;
                    }
                }
                _ = tick.tick() => self.send_meters().await,
            }
        }
    }

    async fn send(&self, message: &Message, to: SocketAddr) {
        if self.shared.silent.load(Ordering::Relaxed) {
            return;
        }
        let (packet, socket) = (message.encode(), Arc::clone(&self.socket));
        let delay = self.shared.delay.load(Ordering::Relaxed);
        if delay == 0 {
            let _ = socket.send_to(&packet, to).await;
            return;
        }
        let jitter = self.shared.jitter.load(Ordering::Relaxed);
        // Uneven, but the same in every run.
        let extra = self.sent.fetch_add(1, Ordering::Relaxed).wrapping_mul(2_654_435_761) >> 8;
        let wait = Duration::from_millis(u64::from(delay + extra % (jitter + 1)));
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = socket.send_to(&packet, to).await;
        });
    }

    async fn on_message(&mut self, message: Message, from: SocketAddr) {
        if self.shared.silent.load(Ordering::Relaxed) {
            return;
        }
        match message.address.as_str() {
            "/xinfo" => {
                let args = ["127.0.0.1", "Demo Mixer", "XR18", "1.22"]
                    .map(|t| Arg::Value(Value::Text(t.into())));
                self.send(&Message { address: "/xinfo".into(), args: args.into() }, from).await;
            }
            "/xremote" => {
                let now = Instant::now();
                self.remotes.retain(|_, seen| now - *seen < CLIENT_TIMEOUT);
                if self.remotes.contains_key(&from) || self.remotes.len() < MAX_CLIENTS {
                    self.remotes.insert(from, now);
                }
            }
            "/meters" => {
                let id = message.text(0).and_then(|t| t.strip_prefix("/meters/"));
                if let Some(id) = id.and_then(|t| t.parse().ok()) {
                    self.meter_clients.insert((from, id), Instant::now());
                }
            }
            address => match registry().line(address) {
                Some(_) if self.shared.no_lines.load(Ordering::Relaxed) => {}
                Some(line) => self.on_line(&line.params, message, from).await,
                None if only_in_line(address) => {}
                None => self.on_param(message, from).await,
            },
        }
    }

    /// All values of a line at once: tells them, or takes them and repeats them.
    async fn on_line(&mut self, params: &[String], message: Message, from: SocketAddr) {
        for (address, value) in params.iter().zip(message.values().unwrap_or_default()) {
            self.on_param(Message::with(address.clone(), value), from).await;
        }
        let values: Vec<Value> = params.iter().filter_map(|address| self.get(address)).collect();
        self.send(&Message::with_all(message.address, values), from).await;
    }

    async fn on_param(&mut self, message: Message, from: SocketAddr) {
        let address = message.address.clone();
        let Some(value) = message.value().cloned() else {
            let current = self.shared.params().get(&address).cloned();
            if let Some(value) = current {
                self.send(&Message::with(address, value), from).await;
            }
            return;
        };
        let Ok(value) = registry().check(&address, value) else { return };
        let refused = |shared: &Shared| {
            shared.refused.lock().unwrap_or_else(PoisonError::into_inner).contains(&address)
        };
        if refused(&self.shared) {
            return;
        }
        match (address.as_str(), &value) {
            ("/-snap/load", Value::Int(slot)) => self.recall(*slot).await,
            ("/-snap/save", Value::Int(slot)) => self.store(*slot).await,
            ("/-action/clearsolo", _) => {
                let solos: Vec<String> = self
                    .shared
                    .params()
                    .iter()
                    .filter(|(a, v)| a.starts_with("/-stat/solosw/") && **v != Value::Int(0))
                    .map(|(a, _)| a.clone())
                    .collect();
                for solo in solos {
                    self.change(solo, Value::Int(0), None).await;
                }
            }
            _ => {
                self.send(&message, from).await;
                let differs = self.shared.params().get(&address) != Some(&value);
                self.change(address.clone(), value, Some(from)).await;
                if differs && address.starts_with("/fx/") && address.ends_with("/type") {
                    self.reset_effect(address.trim_end_matches("/type")).await;
                }
            }
        }
    }

    /// Applies a change and tells every subscribed client except its author.
    async fn change(&self, address: String, value: Value, author: Option<SocketAddr>) {
        self.shared.params().insert(address.clone(), value.clone());
        let message = Message::with(address, value);
        for (client, seen) in &self.remotes {
            if Some(*client) != author && seen.elapsed() < CLIENT_TIMEOUT {
                self.send(&message, *client).await;
            }
        }
    }

    /// A new effect starts with its own settings. Whether a real mixer does this, and
    /// whether it says so, is on the hardware list.
    async fn reset_effect(&self, slot: &str) {
        let Some(Value::Int(kind)) = self.get(&format!("{slot}/type")) else { return };
        for (address, value) in initial_settings(slot, kind) {
            self.change(address, value, None).await;
        }
    }

    fn get(&self, address: &str) -> Option<Value> {
        self.shared.params().get(address).cloned()
    }

    async fn store(&mut self, slot: i32) {
        let saved: Params = self
            .shared
            .params()
            .iter()
            .filter(|(a, _)| !a.starts_with("/-"))
            .map(|(a, v)| (a.clone(), v.clone()))
            .collect();
        self.snapshots.insert(slot, saved);
        let name = self.shared.params().get("/-snap/name").cloned();
        if let Some(name) = name {
            self.change(format!("/-snap/{slot:02}/name"), name, None).await;
        }
        self.change("/-snap/index".into(), Value::Int(slot), None).await;
    }

    async fn recall(&mut self, slot: i32) {
        let stored = self.snapshots.get(&slot).cloned().unwrap_or_else(|| invented_snapshot(slot));
        for (address, value) in stored {
            let differs = self.shared.params().get(&address) != Some(&value);
            if differs {
                self.change(address, value, None).await;
            }
        }
        let name = self.shared.params().get(&format!("/-snap/{slot:02}/name")).cloned();
        if let Some(name) = name {
            self.change("/-snap/name".into(), name, None).await;
        }
        self.change("/-snap/index".into(), Value::Int(slot), None).await;
    }

    async fn send_meters(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.meter_clients.retain(|_, seen| seen.elapsed() < CLIENT_TIMEOUT);
        for (client, id) in self.meter_clients.keys() {
            let values = match *id {
                meters::LEVELS => self.levels(),
                meters::EFFECTS => self.effects(),
                meters::DYNAMICS => self.dynamics(),
                _ => continue,
            };
            let message = Message {
                address: format!("/meters/{id}"),
                args: vec![Arg::Blob(meters::encode(&values))],
            };
            self.send(&message, *client).await;
        }
    }

    /// A made-up but musical level in dB for one channel.
    fn channel_db(&self, channel: usize) -> f32 {
        let t = self.frame as f32 * 0.05;
        let c = channel as f32;
        match channel {
            // Vocal percussion: sharp hits on the beat.
            0 => {
                let beat = (t * 2.0).fract();
                -8.0 - beat * 38.0
            }
            1 => -17.0 + 4.0 * (t * 1.1).sin(),
            2..=12 => {
                let phrase = (t * 0.35 + c * 0.7).sin();
                let wobble = (t * (3.0 + c * 0.37)).sin() * 2.5;
                if phrase > -0.55 { -20.0 + phrase * 7.0 + wobble } else { -58.0 }
            }
            _ => -85.0,
        }
    }

    fn levels(&self) -> Vec<i16> {
        let params = self.shared.params();
        let float = |a: String| match params.get(&a) {
            Some(Value::Float(v)) => *v,
            _ => 0.0,
        };
        let is_on = |a: String| params.get(&a) == Some(&Value::Int(1));
        let power = |db: f32| 10_f32.powf(db / 10.0);
        let db = |p: f32| if p > 0.0 { (10.0 * p.log10()).max(-128.0) } else { -128.0 };

        let channels: Vec<f32> = (0..16).map(|c| self.channel_db(c)).collect();
        let mix = |fader: &dyn Fn(String) -> f32| -> f32 {
            channels
                .iter()
                .enumerate()
                .filter(|(c, _)| is_on(format!("/ch/{:02}/mix/on", c + 1)))
                .map(|(c, level)| {
                    let position = fader(format!("/ch/{:02}", c + 1));
                    if position > 0.0 { power(level + fader_to_db(position)) } else { 0.0 }
                })
                .sum()
        };

        let main_fader = float("/lr/mix/fader".into());
        let main = if is_on("/lr/mix/on".into()) && main_fader > 0.0 {
            db(mix(&|base| float(format!("{base}/mix/fader")))) + fader_to_db(main_fader)
        } else {
            -128.0
        };

        let mut out = channels.clone();
        out.extend([-128.0; 2]);
        out.extend([-26.0, -27.0, -34.0, -33.0, -128.0, -128.0, -128.0, -128.0]);
        for send in 1..=10 {
            out.push(db(mix(&|base| {
                let own = float(format!("{base}/mix/{send:02}/level"));
                if send > 6 { own * 0.9 } else { own }
            })));
        }
        out.extend([main, main - 0.8, main, main - 0.8]);
        out.iter().map(|v| (v.clamp(-128.0, 0.0) * 256.0) as i16).collect()
    }

    /// Each effect hears its send, or as an insert the strips that use it.
    fn effects(&self) -> Vec<i16> {
        let levels = self.levels();
        let int = |address: String| match self.get(&address) {
            Some(Value::Int(v)) => v,
            _ => 0,
        };
        let mut out = Vec::with_capacity(56);
        for slot in 1..=4_i32 {
            let inserted = int(format!("/fx/{slot}/insert")) == 1;
            let sides = [2 * slot - 1, 2 * slot].map(|side| {
                if !inserted {
                    return levels[31 + slot as usize];
                }
                let user = (1..=16).find(|n| int(format!("/ch/{n:02}/insert/fxslot")) == side);
                user.map_or(i16::MIN, |n| levels[n as usize - 1])
            });
            out.extend(sides);
            out.extend([0; 10]);
            out.extend(sides.map(|level| level.saturating_sub(3 * 256)));
        }
        out
    }

    fn dynamics(&self) -> Vec<i16> {
        let params = self.shared.params();
        let is_on = |a: String| params.get(&a) == Some(&Value::Int(1));
        let mut out = [0.0_f32; 39];
        for c in 0..16 {
            let level = self.channel_db(c);
            if is_on(format!("/ch/{:02}/gate/on", c + 1)) && level < -45.0 {
                out[c] = -24.0;
            }
            if is_on(format!("/ch/{:02}/dyn/on", c + 1)) {
                out[16 + c] = -((level + 22.0).max(0.0) * 0.6);
            }
        }
        out.iter().map(|v| (v * 256.0) as i16).collect()
    }
}

const SINGERS: [(&str, i32); 16] = [
    ("Beatbox", 1),
    ("Bass", 4),
    ("Bari 2", 6),
    ("Bari 1 A", 6),
    ("Bari 1 B", 6),
    ("Tenor 2", 2),
    ("Alto 2", 3),
    ("Alto 1", 3),
    ("Mezzo 2", 5),
    ("Mezzo 1 A", 5),
    ("Mezzo 1 B", 5),
    ("Sop 2", 7),
    ("Sop 1", 7),
    ("Talk mic", 0),
    ("", 0),
    ("", 0),
];
const SNAPSHOT_NAMES: [&str; 6] =
    ["Walk-in", "Opener", "Ballad", "Beatbox solo", "Closer", "Everything muted"];

/// The values an effect starts with. Settings it does not have are 0.
fn initial_settings(slot: &str, kind: i32) -> Vec<(String, Value)> {
    let effect = xr18_effects::effect(kind);
    let value = |i: usize| match effect.and_then(|e| e.setting(i)).map(|s| s.initial()) {
        Some(Position::Int(v)) => Value::Int(v),
        Some(Position::Float(v)) => Value::Float(v),
        None => Value::Float(0.0),
    };
    (0..64).map(|i| (format!("{slot}/par/{:02}", i + 1), value(i))).collect()
}

/// The state the desk powers up with.
pub fn opening_state() -> Params {
    let mut params: Params = registry()
        .iter()
        .filter_map(|p| {
            let value = match p.kind {
                Kind::Float | Kind::Effect => Value::Float(0.0),
                Kind::Int { min, .. } => Value::Int(min),
                Kind::Text { .. } => Value::Text(String::new()),
                Kind::Trigger { .. } => return None,
            };
            Some((p.address.clone(), value))
        })
        .collect();

    let mut put = |address: String, value: Value| {
        params.insert(address, value);
    };
    let int = Value::Int;
    let float = Value::Float;
    let text = |t: &str| Value::Text(t.into());

    for (i, (name, color)) in SINGERS.iter().enumerate() {
        let ch = format!("/ch/{:02}", i + 1);
        put(format!("{ch}/config/name"), text(name));
        put(format!("{ch}/config/color"), int(*color));
        put(format!("{ch}/config/insrc"), int(i as i32));
        put(format!("{ch}/mix/on"), int(i32::from(i < 13)));
        put(format!("{ch}/mix/lr"), int(1));
        let spread = if !(2..13).contains(&i) { 0.0 } else { ((i as f32 - 7.0) / 6.0) * 0.25 };
        put(format!("{ch}/mix/pan"), float((0.5 + spread).clamp(0.0, 1.0)));
        put(
            format!("{ch}/mix/fader"),
            float(if i < 13 { 0.62 + (i % 4) as f32 * 0.03 } else { 0.0 }),
        );
        for send in 1..=2 {
            put(format!("{ch}/mix/{send:02}/level"), float(if i < 13 { 0.5 } else { 0.0 }));
        }
        put(format!("{ch}/mix/08/level"), float(if (2..13).contains(&i) { 0.45 } else { 0.0 }));
        // Low end, Mens or Womens.
        let group = [1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 4, 4].get(i).copied().unwrap_or(0);
        put(format!("{ch}/grp/dca"), int(group));
        put(format!("{ch}/preamp/hpon"), int(i32::from(i >= 2)));
        put(format!("{ch}/preamp/hpf"), float(0.55));
        put(format!("/headamp/{:02}/gain", i + 1), float(0.55));
        for (leaf, value) in
            [("thr", 0.4), ("range", 0.6), ("attack", 0.1), ("hold", 0.6), ("release", 0.5)]
        {
            put(format!("{ch}/gate/{leaf}"), float(value));
        }
        put(format!("{ch}/gate/mode"), int(3));
        put(format!("{ch}/dyn/on"), int(i32::from(i < 13)));
    }
    for input in 17..=24 {
        put(format!("/headamp/{input:02}/gain"), float(0.375));
    }

    let strips = (1..=16).map(|n| format!("/ch/{n:02}"));
    let masters = (1..=6).map(|n| format!("/bus/{n}")).chain(["/lr".to_owned()]);
    for base in strips.chain(masters.clone()) {
        for (leaf, value) in [
            ("thr", 0.65),
            ("knee", 0.4),
            ("mgain", 0.12),
            ("attack", 0.12),
            ("hold", 0.4),
            ("release", 0.5),
            ("mix", 1.0),
        ] {
            put(format!("{base}/dyn/{leaf}"), float(value));
        }
        put(format!("{base}/dyn/ratio"), int(5));
    }

    let returns = (1..=4).map(|n| format!("/rtn/{n}")).chain(["/rtn/aux".to_owned()]);
    let channels = (1..=16).map(|n| format!("/ch/{n:02}"));
    let four = channels.chain(returns.clone()).map(|b| (b, 4));
    for (base, bands) in four.chain(masters.clone().map(|b| (b, 6))) {
        put(format!("{base}/eq/on"), int(1));
        for band in 1..=bands {
            let eq = format!("{base}/eq/{band}");
            let kind = if band == 1 {
                1
            } else if band == bands {
                4
            } else {
                2
            };
            put(format!("{eq}/type"), int(kind));
            put(format!("{eq}/f"), float(band as f32 / (bands as f32 + 1.0)));
            put(format!("{eq}/g"), float(0.5));
            put(format!("{eq}/q"), float(0.45));
        }
    }
    for i in 3..=13 {
        put(format!("/ch/{i:02}/eq/2/g"), float(0.4));
        put(format!("/ch/{i:02}/eq/4/g"), float(0.58));
    }
    put("/ch/01/eq/1/g".into(), float(0.68));
    put("/ch/01/eq/3/g".into(), float(0.63));
    put("/ch/02/eq/1/g".into(), float(0.6));

    let fx = ["Sub", "Hall", "Room", "Delay"];
    for n in 1..=4 {
        put(format!("/rtn/{n}/config/name"), text(fx[n - 1]));
        put(format!("/fxsend/{n}/config/name"), text(fx[n - 1]));
        put(format!("/rtn/{n}/grp/dca"), int(8));
        put(format!("/rtn/{n}/mix/fader"), float(if n == 2 || n == 3 { 0.6 } else { 0.0 }));
        put(format!("/fxsend/{n}/mix/fader"), float(0.75));
        put(format!("/fxsend/{n}/mix/on"), int(1));
    }
    put("/rtn/aux/config/name".into(), text("Phone"));
    for base in returns {
        put(format!("{base}/mix/on"), int(1));
        put(format!("{base}/mix/lr"), int(1));
        put(format!("{base}/mix/pan"), float(0.5));
    }
    for (i, name) in ["Wedge L", "Wedge R", "Side fill", "Ears", "", ""].iter().enumerate() {
        let bus = format!("/bus/{}", i + 1);
        put(format!("{bus}/config/name"), text(name));
        put(format!("{bus}/config/color"), int(6));
        put(format!("{bus}/mix/fader"), float(0.75));
        put(format!("{bus}/mix/on"), int(1));
        put(format!("{bus}/mix/pan"), float(0.5));
    }
    for (i, name) in ["Low end", "Mens", "Womens", "FX"].iter().enumerate() {
        let dca = format!("/dca/{}", i + 1);
        put(format!("{dca}/config/name"), text(name));
        put(format!("{dca}/fader"), float(0.75));
        put(format!("{dca}/on"), int(1));
    }
    put("/lr/config/name".into(), text("Main"));
    put("/lr/mix/on".into(), int(1));
    put("/lr/mix/fader".into(), float(0.7));
    put("/lr/mix/pan".into(), float(0.5));

    put_file_values(&mut put);

    for (i, name) in SNAPSHOT_NAMES.iter().enumerate() {
        put(format!("/-snap/{:02}/name", i + 1), text(name));
    }
    put("/-snap/index".into(), int(2));
    put("/-snap/name".into(), text(SNAPSHOT_NAMES[1]));
    params
}

/// Sensible values for what only scene files use: trims at 0 dB, pans centered,
/// inputs and outputs patched one to one.
fn put_file_values(put: &mut impl FnMut(String, Value)) {
    let centered = |leaf: &str| {
        ["/rtntrim", "/automix/weight", "/mix/01/pan", "/mix/03/pan", "/mix/05/pan"]
            .iter()
            .any(|end| leaf.ends_with(end))
            || leaf.contains("/geq/")
    };
    for param in registry().iter().filter(|p| centered(&p.address)) {
        put(param.address.clone(), Value::Float(0.5));
    }
    for n in 1..=16 {
        put(format!("/ch/{n:02}/config/rtnsrc"), Value::Int(n - 1));
        put(format!("/routing/p16/{n:02}/src"), Value::Int(n - 1));
        put(format!("/routing/usb/{n:02}/src"), Value::Int(n - 1));
    }
    for n in 1..=4 {
        put(format!("/rtn/{n}/config/rtnsrc"), Value::Int(n - 1));
    }
    // Monitors from before the fader, effects from after it.
    for param in registry().iter().filter(|p| p.address.ends_with("/tap")) {
        let to_bus = (1..=6).any(|bus| param.address.ends_with(&format!("/mix/{bus:02}/tap")));
        put(param.address.clone(), Value::Int(if to_bus { 2 } else { 4 }));
    }
    put("/rtn/aux/config/rtnsrc".into(), Value::Int(8));
    for n in 1..=6 {
        put(format!("/routing/aux/{n:02}/src"), Value::Int(25 + n));
        put(format!("/routing/aux/{n:02}/pos"), Value::Int(10));
    }
    put("/routing/main/02/src".into(), Value::Int(1));
    put("/routing/usb/17/src".into(), Value::Int(36));
    put("/routing/usb/18/src".into(), Value::Int(37));
    put("/config/solo/source".into(), Value::Int(3));
    put("/config/solo/sourcetrim".into(), Value::Float(0.5));
    put("/config/solo/dimatt".into(), Value::Float(0.5));

    // A sub octaver inserted on the beatboxer and the bass, then hall, room and delay.
    for (slot, kind) in [(1, 20), (2, 0), (3, 3), (4, 10)] {
        put(format!("/fx/{slot}/type"), Value::Int(kind));
        for (address, value) in initial_settings(&format!("/fx/{slot}"), kind) {
            put(address, value);
        }
    }
    put("/fx/1/insert".into(), Value::Int(1));
    for (ch, side) in [("01", 1), ("02", 2)] {
        put(format!("/ch/{ch}/insert/fxslot"), Value::Int(side));
        put(format!("/ch/{ch}/insert/on"), Value::Int(1));
    }
}

/// Something visibly different for each snapshot that was never really saved.
fn invented_snapshot(slot: i32) -> Params {
    let mut snapshot = Params::new();
    for ch in 1..=13_i32 {
        let live = match slot {
            1 | 6 => false,
            4 => ch == 1,
            _ => true,
        };
        let wave = ((ch * slot) as f32 * 0.9).sin() * 0.08;
        snapshot.insert(format!("/ch/{ch:02}/mix/on"), Value::Int(i32::from(live)));
        snapshot.insert(format!("/ch/{ch:02}/mix/fader"), Value::Float(0.66 + wave));
    }
    snapshot
}
