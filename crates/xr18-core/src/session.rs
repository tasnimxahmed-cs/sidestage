//! A live connection to one mixer.
//!
//! UDP gives no guarantee that anything arrives, so this layer provides it:
//!
//! - **Reads** are retried until answered, a few at a time so Wi-Fi is not flooded. They ask for
//!   whole lines, as X AIR Edit does: about 550 questions instead of 2,900.
//! - **Writes** are confirmed. Once a control stops moving, its value is read back;
//!   if the mixer still holds the old value the write was lost and is sent again.
//! - **Files** are sent in stages. A stage starts once the one before it is confirmed.
//! - **Dropouts** are noticed within seconds. Everything is re-read on recovery, and
//!   writes that were in flight are dropped, never replayed onto a live show.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, timeout};

use crate::discovery::MixerInfo;
use crate::meters;
use crate::osc::{Arg, Message, Value};
use crate::pace::{Health, Monitor, Pace};
use crate::params::{
    Kind, ParamError, Registry, Tier, effect_setting, fit, only_in_line, registry,
};

const TICK: Duration = Duration::from_millis(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// The mixer forgets a client after 10 s. Renewing at 4 s survives a lost packet.
const RENEW_EVERY: Duration = Duration::from_secs(4);
const PROBE_AFTER: Duration = Duration::from_millis(800);
/// Levels come every 50 ms.
const INTERRUPTED_AFTER: Duration = Duration::from_millis(300);
const LOST_AFTER: Duration = Duration::from_millis(2_500);

const READS_PER_TICK: usize = 8;
const READ_ATTEMPTS: u8 = 8;
/// If no line at all was answered after this many, this mixer does not know lines.
const FIRST_LINE_ATTEMPTS: u8 = 2;

/// How long a control must rest before its value is read back.
const SETTLE: Duration = Duration::from_millis(200);
const WRITE_ATTEMPTS: u8 = 4;
/// Values from a file are not being dragged, so they are read back sooner. They are
/// also tried more often: among hundreds, one unlucky value is likely.
const BATCH_SETTLE: Duration = Duration::from_millis(10);
const BATCH_ATTEMPTS: u8 = 8;
const BATCH_IN_FLIGHT: usize = 64;
/// The mixer rounds to its own steps. The finest are about 0.001 apart.
const SAME_POSITION: f32 = 0.002;
/// Recalling a snapshot takes the mixer a moment.
const RECALL_PAUSE: Duration = Duration::from_millis(400);
const HEALTH_EVERY: Duration = Duration::from_secs(1);
/// Levels are only worth showing at once. If this much is waiting for the interface, they are skipped.
const EVENTS_WAITING: usize = 8;
const EVENTS: usize = 256;
/// How long saving a snapshot waits for the mixer to confirm its name.
const NAME_WAIT: Duration = Duration::from_millis(1_000);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Online,
    Lost,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Link {
        link: Link,
    },
    /// Values the mixer reports, newest only.
    Params {
        values: Vec<(String, Value)>,
    },
    Meters {
        id: u8,
        values: Vec<i16>,
    },
    /// Progress of reading the mixer's state.
    Sync {
        done: usize,
        total: usize,
    },
    /// Progress of sending a file. Skipped if the interface is behind, so the end
    /// is known from the [`SendReport`], not from here.
    Sending {
        done: usize,
        total: usize,
    },
    Health {
        health: Health,
    },
}

/// Values that may be sent in any order, once the stage before has arrived.
#[derive(Debug, Clone, Default)]
pub struct Stage {
    pub values: Vec<(String, Value)>,
    /// Stop after this stage if any of it did not arrive.
    pub must_arrive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SendEnd {
    /// Everything was sent. See [`SendReport::failed`] for what did not arrive.
    Finished,
    /// Something that had to arrive did not, so the rest was not sent.
    NotSafe,
    /// Stopped on request, or because a snapshot was loaded.
    Stopped,
    /// The mixer stopped answering. The rest is dropped, not kept for later.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SendReport {
    pub end: SendEnd,
    pub confirmed: usize,
    pub total: usize,
    /// What the mixer did not accept, or never confirmed.
    pub failed: Vec<String>,
}

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("no mixer answered at {0}")]
    NoAnswer(Ipv4Addr),
    #[error("the network is not available: {0}")]
    Network(#[from] io::Error),
    #[error("not connected to the mixer right now")]
    Offline,
    #[error("a file is still being sent to the mixer")]
    Busy,
    #[error("{0} cannot be sent as part of a file")]
    NotAValue(String),
    #[error(transparent)]
    Param(#[from] ParamError),
}

enum Command {
    Set(String, Value),
    Resync,
    State(oneshot::Sender<MixerState>),
    SendStages(Vec<Stage>, oneshot::Sender<SendReport>),
    StopSending,
}

/// Everything known about the mixer at one moment.
#[derive(Debug, Clone)]
pub struct MixerState {
    pub values: HashMap<String, Value>,
    /// False while the mixer is still being read, for example after a snapshot was
    /// loaded. Some values are then missing or old.
    pub complete: bool,
}

/// Handle to a running session. Dropping it closes the connection.
#[derive(Debug)]
pub struct Session {
    commands: mpsc::Sender<Command>,
    link: watch::Receiver<Link>,
    sending: Arc<AtomicBool>,
    pub info: MixerInfo,
}

impl Session {
    /// Connects, waiting briefly for the mixer to identify itself.
    pub async fn connect(
        ip: Ipv4Addr,
        port: u16,
    ) -> Result<(Self, mpsc::Receiver<Event>), SessionError> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
        // A connected socket only accepts packets from this one address.
        socket.connect((ip, port)).await?;
        let info =
            greet(&socket, SocketAddr::from((ip, port))).await.ok_or(SessionError::NoAnswer(ip))?;

        let (command_tx, command_rx) = mpsc::channel(1_024);
        let (event_tx, event_rx) = mpsc::channel(EVENTS);
        let (link_tx, link_rx) = watch::channel(Link::Online);
        let sending = Arc::new(AtomicBool::new(false));
        let worker = Worker::new(socket, event_tx, link_tx, Arc::clone(&sending));
        tokio::spawn(worker.run(command_rx));
        Ok((Self { commands: command_tx, link: link_rx, sending, info }, event_rx))
    }

    /// Changes a parameter. Values are checked against the registry first.
    pub fn set(&self, address: &str, value: Value) -> Result<(), SessionError> {
        let value = registry().check(address, value)?;
        // A snapshot saved now would hold half of the old mix and half of the new.
        if address == "/-snap/save" && self.sending.load(Ordering::Acquire) {
            return Err(SessionError::Busy);
        }
        self.send(Command::Set(address.to_owned(), value))
    }

    /// Reads everything from the mixer again.
    pub fn resync(&self) -> Result<(), SessionError> {
        self.send(Command::Resync)
    }

    /// The mixer's present values, for comparing with a file.
    pub async fn state(&self) -> Result<MixerState, SessionError> {
        let (reply, answer) = oneshot::channel();
        self.send(Command::State(reply))?;
        answer.await.map_err(|_| SessionError::Offline)
    }

    /// Sends many values, stage by stage, and waits until they are confirmed.
    /// Everything is checked first: if one value is not valid, nothing is sent.
    ///
    /// Afterwards the whole mixer is read again, so comparing the file with
    /// [`Self::state`] once more shows what really arrived.
    pub async fn send_stages(&self, stages: Vec<Stage>) -> Result<SendReport, SessionError> {
        let registry = registry();
        let mut checked = Vec::with_capacity(stages.len());
        for stage in stages {
            let mut values = Vec::with_capacity(stage.values.len());
            for (address, value) in stage.values {
                // These are the mixer's own state and actions, never part of a mix.
                if address.starts_with("/-") {
                    return Err(SessionError::NotAValue(address));
                }
                let value = registry.check(&address, value)?;
                values.push((address, value));
            }
            checked.push(Stage { values, must_arrive: stage.must_arrive });
        }
        if self.sending.swap(true, Ordering::AcqRel) {
            return Err(SessionError::Busy);
        }
        let (reply, answer) = oneshot::channel();
        if let Err(error) = self.send(Command::SendStages(checked, reply)) {
            self.sending.store(false, Ordering::Release);
            return Err(error);
        }
        answer.await.map_err(|_| SessionError::Offline)
    }

    /// Stops sending a file. What already arrived stays as it is.
    pub fn stop_sending(&self) -> Result<(), SessionError> {
        self.send(Command::StopSending)
    }

    fn send(&self, command: Command) -> Result<(), SessionError> {
        if *self.link.borrow() != Link::Online {
            return Err(SessionError::Offline);
        }
        self.commands.try_send(command).map_err(|_| SessionError::Offline)
    }
}

async fn greet(socket: &UdpSocket, mixer: SocketAddr) -> Option<MixerInfo> {
    let hello = Message::query("/xinfo").encode();
    let ask = async {
        let mut buffer = [0_u8; 1024];
        loop {
            let _ = socket.send(&hello).await;
            let reply = timeout(Duration::from_millis(400), socket.recv(&mut buffer)).await;
            match reply {
                Ok(Ok(len)) => {
                    let message = Message::decode(&buffer[..len]).ok();
                    if let Some(info) = message.and_then(|m| MixerInfo::from_reply(&m, mixer)) {
                        return info;
                    }
                }
                // Nothing listening there yet. Pause so this does not spin.
                Ok(Err(_)) => tokio::time::sleep(Duration::from_millis(200)).await,
                Err(_) => {}
            }
        }
    };
    timeout(CONNECT_TIMEOUT, ask).await.ok()
}

/// Windows timers fire about every 15.6 ms, not every 10. Counting real time
/// keeps reading equally fast there. The limit stops a burst after a stall.
fn read_budget(elapsed: Duration) -> usize {
    let earned = READS_PER_TICK as u128 * elapsed.as_micros() / TICK.as_micros();
    earned.clamp(1, 2 * READS_PER_TICK as u128) as usize
}

/// The slot (`/fx/1`) if this address says which effect is in it.
fn loaded_effect(address: &str) -> Option<&str> {
    address.strip_suffix("/type").filter(|slot| slot.starts_with("/fx/"))
}

/// Whether the mixer answers for whole lines.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lines {
    NotKnown,
    Yes,
    No,
}

struct Read {
    sent: Instant,
    attempts: u8,
}

/// Enough for any run of moves that can be lost before the link itself is.
const EARLIER_MOVES: usize = 32;

struct Write {
    /// What the mixer held before. Seeing it again means our packet was lost.
    before: Option<Value>,
    /// Sent earlier in the same move. The mixer holding one of these means that a later packet was lost.
    earlier: VecDeque<Value>,
    wanted: Value,
    dirty: bool,
    last_sent: Instant,
    confirm_sent: Option<Instant>,
    attempts: u8,
    /// Read-backs sent without an answer.
    unanswered: u8,
    /// A value that is neither the old nor the new one. It counts if it is there twice: on a slow
    /// network, the first can be an answer from the middle of a move.
    doubt: Option<Value>,
    /// Part of a file, not a control being moved.
    from_file: bool,
}

impl Write {
    fn new(before: Option<Value>, wanted: Value, now: Instant, from_file: bool) -> Self {
        Self {
            before,
            earlier: VecDeque::new(),
            wanted,
            dirty: true,
            last_sent: now,
            confirm_sent: None,
            attempts: 0,
            unanswered: 0,
            doubt: None,
            from_file,
        }
    }

    fn arrived(&self, value: &Value) -> bool {
        same(&self.wanted, value)
    }

    /// Whether to send it again, given what the mixer holds.
    fn was_lost(&self, value: &Value) -> bool {
        let unchanged = self.before.as_ref() == Some(value) && *value != self.wanted;
        if self.from_file {
            // The old value can be so close that it looks like the new one, rounded.
            self.attempts < BATCH_ATTEMPTS && (unchanged || !self.arrived(value))
        } else {
            // Any other value means someone else moved the same control.
            let halfway = !self.arrived(value) && self.earlier.iter().any(|v| same(v, value));
            self.attempts < WRITE_ATTEMPTS && (unchanged || halfway)
        }
    }
}

/// The mixer rounds positions to its own steps.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => (a - b).abs() <= SAME_POSITION,
        (a, b) => a == b,
    }
}

/// A file on its way to the mixer.
struct Batch {
    stages: VecDeque<Stage>,
    /// Sent from the current stage and not confirmed yet.
    waiting: HashSet<String>,
    total: usize,
    confirmed: usize,
    failed: Vec<String>,
    /// How many had failed when the current stage began.
    failed_before: usize,
    reported: Option<usize>,
    /// What to read again afterwards.
    touched: HashSet<String>,
    reply: oneshot::Sender<SendReport>,
}

impl Batch {
    fn new(stages: Vec<Stage>, reply: oneshot::Sender<SendReport>) -> Self {
        Self {
            total: stages.iter().map(|stage| stage.values.len()).sum(),
            stages: stages.into(),
            waiting: HashSet::new(),
            confirmed: 0,
            failed: Vec::new(),
            failed_before: 0,
            reported: None,
            touched: HashSet::new(),
            reply,
        }
    }

    /// Someone moved this control by hand. Their value stands.
    fn give_up_on(&mut self, address: &str) {
        let mut left = usize::from(self.waiting.remove(address));
        for stage in &mut self.stages {
            let before = stage.values.len();
            stage.values.retain(|(a, _)| a != address);
            left += before - stage.values.len();
        }
        self.total -= left;
    }
}

/// A snapshot to be saved as soon as the mixer has its name.
struct Save {
    slot: Value,
    /// The mix matters more than the name, so it does not wait forever.
    latest: Instant,
}

struct Worker {
    socket: UdpSocket,
    events: mpsc::Sender<Event>,
    link: watch::Sender<Link>,
    registry: &'static Registry,

    known: HashMap<String, Value>,
    /// Changed since the interface was last told.
    changed: HashSet<String>,
    link_changed: bool,

    /// Lines and single parameters to ask for.
    queue: VecDeque<String>,
    reads: HashMap<String, Read>,
    lines: Lines,
    /// Lines that this mixer does not answer as expected. Their parameters are asked for one by one.
    odd_lines: HashSet<String>,
    pace: Pace,
    monitor: Monitor,
    last_health: Instant,
    reading_since: Option<Instant>,
    reading_took: Option<Duration>,
    sync_total: usize,
    sync_reported: Option<usize>,

    writes: HashMap<String, Write>,
    batch: Option<Batch>,
    sending: Arc<AtomicBool>,
    resync_at: Option<Instant>,
    save: Option<Save>,
    /// The name of the slot that was saved to. Reading the mix leaves names out.
    saved_name: Option<String>,
    last_pump: Instant,
    last_heard: Instant,
    last_probe: Instant,
    last_renew: Option<Instant>,
}

impl Worker {
    fn new(
        socket: UdpSocket,
        events: mpsc::Sender<Event>,
        link: watch::Sender<Link>,
        sending: Arc<AtomicBool>,
    ) -> Self {
        let now = Instant::now();
        let mut worker = Self {
            socket,
            events,
            link,
            registry: registry(),
            known: HashMap::new(),
            changed: HashSet::new(),
            link_changed: true,
            queue: VecDeque::new(),
            reads: HashMap::new(),
            lines: Lines::NotKnown,
            odd_lines: HashSet::new(),
            pace: Pace::default(),
            monitor: Monitor::default(),
            last_health: now,
            reading_since: None,
            reading_took: None,
            sync_total: 0,
            sync_reported: None,
            writes: HashMap::new(),
            batch: None,
            sending,
            resync_at: None,
            save: None,
            saved_name: None,
            last_pump: now,
            last_heard: now,
            last_probe: now,
            last_renew: None,
        };
        worker.read_everything();
        worker
    }

    async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut tick = interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut buffer = vec![0_u8; 65_536];
        loop {
            tokio::select! {
                received = self.socket.recv(&mut buffer) => match received {
                    Ok(len) => self.on_packet(&buffer[..len]),
                    // Typically "port unreachable" while the mixer reboots. The
                    // dropout timer handles it; just avoid spinning here.
                    Err(_) => tokio::time::sleep(TICK).await,
                },
                command = commands.recv() => match command {
                    Some(Command::Set(address, value)) => self.on_set(address, value),
                    Some(Command::Resync) => self.read_everything(),
                    // Nobody is listening if the question was abandoned.
                    Some(Command::State(reply)) => drop(reply.send(self.state())),
                    Some(Command::SendStages(stages, reply)) => {
                        self.batch = Some(Batch::new(stages, reply));
                        // The link may have dropped a moment ago. Never keep it for later.
                        if !self.is_online() {
                            self.end_batch(SendEnd::Lost);
                        }
                    }
                    Some(Command::StopSending) => self.end_batch(SendEnd::Stopped),
                    // Disconnected right after pressing Save.
                    None => return self.save_now(Instant::now()),
                },
                _ = tick.tick() => {
                    if self.events.is_closed() {
                        return;
                    }
                    self.on_tick(Instant::now());
                }
            }
        }
    }

    fn is_online(&self) -> bool {
        *self.link.borrow() == Link::Online
    }

    /// Sends without waiting. A full buffer is the same as a lost packet, and
    /// everything here already copes with those.
    fn transmit(&self, message: &Message) {
        let _ = self.socket.try_send(&message.encode());
    }

    fn state(&self) -> MixerState {
        let busy = !self.queue.is_empty()
            || !self.reads.is_empty()
            || self.resync_at.is_some()
            || self.batch.is_some();
        MixerState { values: self.known.clone(), complete: self.is_online() && !busy }
    }

    fn read_everything(&mut self) {
        self.read_from_start(|_| true);
    }

    /// All but the names of the snapshots, which loading one does not change.
    fn read_mix(&mut self) {
        self.read_from_start(|tier| tier != Tier::Library);
    }

    fn read_from_start(&mut self, wanted: impl Fn(Tier) -> bool) {
        self.reads.clear();
        self.queue.clear();
        let registry = self.registry;
        let params = registry.iter().filter(|p| !matches!(p.kind, Kind::Trigger { .. }));
        let addresses = params.filter(|p| wanted(p.tier)).map(|p| p.address.as_str());
        self.ask_later(addresses);
        self.sync_total = self.queue.len();
        self.sync_reported = None;
        self.reading_since = Some(Instant::now());
    }

    /// What to ask to learn this parameter: its whole line, if the mixer tells it.
    fn question<'a>(&self, address: &'a str) -> &'a str {
        match self.registry.line_of(address) {
            Some(line) if self.lines != Lines::No && !self.odd_lines.contains(&line.address) => {
                // The same text, borrowed from the address.
                &address[..line.address.len()]
            }
            _ => address,
        }
    }

    /// Asks for each of these once, however many of them share a line.
    fn ask_later<'a>(&mut self, addresses: impl Iterator<Item = &'a str>) {
        let mut waiting: HashSet<String> =
            self.queue.iter().chain(self.reads.keys()).cloned().collect();
        for address in addresses {
            let question = self.question(address);
            if waiting.insert(question.to_owned()) {
                self.queue.push_back(question.to_owned());
            }
        }
        // More to read than was counted, unless this happened in the middle of a sync.
        self.sync_total = self.sync_total.max(self.queue.len() + self.reads.len());
    }

    /// The parameters of a line that are worth asking for one by one: an effect only has as many settings
    /// as its type.
    fn ask_singly(&mut self, line: &str, from: usize) {
        let Some(line) = self.registry.line(line) else { return };
        self.odd_lines.insert(line.address.clone());
        let exists = |address: &str| {
            let Some((slot, place)) = effect_setting(address) else { return true };
            let Some(Value::Int(kind)) = self.known.get(&format!("{slot}/type")) else {
                return true;
            };
            xr18_effects::effect(*kind).is_none_or(|effect| place < effect.len())
        };
        let left: Vec<&str> =
            line.params.iter().skip(from).map(String::as_str).filter(|a| exists(a)).collect();
        self.ask_later(left.into_iter());
    }

    fn on_packet(&mut self, packet: &[u8]) {
        let Ok(message) = Message::decode(packet) else { return };
        let now = Instant::now();
        self.last_heard = now;
        if !self.is_online() {
            self.link.send_replace(Link::Online);
            self.link_changed = true;
            self.last_renew = None;
            // Forget everything, so that every value is reported afresh. The
            // interface may be showing moves that never got this far.
            self.known.clear();
            if self.lines == Lines::No {
                self.lines = Lines::NotKnown;
            }
            self.read_everything();
        }

        if let Some(id) = message.address.strip_prefix("/meters/") {
            if let (Ok(id), Some(Arg::Blob(blob))) = (id.parse(), message.args.first())
                && let Some(values) = meters::decode(blob)
            {
                if id == meters::LEVELS {
                    self.monitor.levels_came(now);
                }
                // Meters are disposable: if the interface is behind, skip a frame, or it would show
                // the past.
                if self.events.capacity() + EVENTS_WAITING >= EVENTS {
                    let _ = self.events.try_send(Event::Meters { id, values });
                }
            }
            return;
        }
        if message.address == "/xinfo" {
            // The only sure sign that a fast network became slow: after a second question for the same
            // value it is not known which one was answered.
            if let Some(took) = self.monitor.answered(now) {
                self.pace.answered(took);
            }
            return;
        }
        if message.args.is_empty() {
            return;
        }
        let asked = self.reads.remove(&message.address);
        if let Some(Read { sent, attempts: 1 }) = asked {
            self.pace.answered(now - sent);
        }
        if let Some(line) = self.registry.line(&message.address) {
            self.on_line(&line.address, &line.params, message, asked.is_some());
            return;
        }
        let Some(value) = message.value().cloned() else { return };
        // The mixer is trusted no more than the interface is.
        if let Ok(value) = self.registry.check(&message.address, value) {
            self.on_value(message.address, value);
        }
    }

    fn on_line(&mut self, line: &str, params: &[String], message: Message, asked: bool) {
        let values = message.values().unwrap_or_default();
        let count = values.len();
        let checked: Vec<_> = params
            .iter()
            .zip(values)
            .map(|(address, value)| (address, self.registry.check(address, value)))
            .collect();
        // Another firmware may have other lines. A value in the wrong place would be worse than a slow start.
        let strange = |v: &Result<Value, ParamError>| matches!(v, Err(ParamError::WrongType(_)));
        if count == 0 || count > params.len() || checked.iter().any(|(_, value)| strange(value)) {
            self.ask_singly(line, 0);
            return;
        }
        self.lines = Lines::Yes;
        for (address, value) in checked {
            if let Ok(value) = value {
                self.on_value(address.clone(), value);
            }
        }
        if asked && count < params.len() {
            self.ask_singly(line, count);
        }
    }

    fn on_value(&mut self, address: String, value: Value) {
        let mut settled = false;
        if let Some(write) = self.writes.get_mut(&address) {
            // Echoes of our own earlier values would make a moving fader jitter.
            if write.dirty || write.confirm_sent.is_none() {
                return;
            }
            if write.was_lost(&value) {
                write.dirty = true;
                write.confirm_sent = None;
                write.unanswered = 0;
                return;
            }
            let arrived = write.arrived(&value);
            if !arrived && !write.from_file && write.doubt.as_ref() != Some(&value) {
                write.doubt = Some(value);
                write.confirm_sent = None;
                write.unanswered = 0;
                return;
            }
            self.writes.remove(&address);
            self.settle_in_batch(&address, arrived);
            settled = true;
        }
        // Someone recalled a snapshot, perhaps on another device.
        if address == "/-snap/index" && self.known.get(&address).is_some_and(|v| *v != value) {
            self.end_batch(SendEnd::Stopped);
            self.resync_at = Some(Instant::now() + RECALL_PAUSE);
        }
        let is_new = self.known.get(&address) != Some(&value);
        if let Some(slot) = loaded_effect(&address).filter(|_| is_new || settled) {
            self.read_effect(slot);
        }
        if is_new {
            self.known.insert(address.clone(), value);
            self.changed.insert(address);
        }
    }

    /// Another type of effect has other settings. The old ones mean nothing now.
    fn forget_effect(&mut self, slot: &str) {
        let of_slot = |address: &str| effect_setting(address).is_some_and(|(s, _)| s == slot);
        self.known.retain(|address, _| !of_slot(address));
        self.changed.retain(|address| !of_slot(address));
        // Settings from a file belong to the new effect. They are sent after its type.
        self.writes.retain(|address, write| write.from_file || !of_slot(address));
    }

    fn read_effect(&mut self, slot: &str) {
        self.forget_effect(slot);
        let line = format!("{slot}/par");
        // Also what was asked already: the answer may still be about the old effect.
        let of_slot = |a: &str| a == line || effect_setting(a).is_some_and(|(s, _)| s == slot);
        self.queue.retain(|address| !of_slot(address));
        self.reads.retain(|address, _| !of_slot(address));
        if self.lines == Lines::No || self.odd_lines.contains(&line) {
            self.ask_singly(&line, 0);
        } else {
            self.ask_later([format!("{line}/01")].iter().map(String::as_str));
        }
    }

    fn on_set(&mut self, address: String, value: Value) {
        if !self.is_online() {
            return;
        }
        let is_trigger =
            self.registry.get(&address).is_some_and(|p| matches!(p.kind, Kind::Trigger { .. }));
        if is_trigger {
            // Never repeated automatically: recalling twice could undo a change
            // made in between.
            let now = Instant::now();
            // Anything asked for before this comes first.
            self.save_now(now);
            if address == "/-snap/save" {
                self.end_batch(SendEnd::Stopped);
                self.save = Some(Save { slot: value, latest: now + NAME_WAIT });
                return self.save_when_named(now);
            }
            if address == "/-snap/load" {
                self.end_batch(SendEnd::Stopped);
                self.flush_writes(now);
                self.writes.clear();
                self.resync_at = Some(now + RECALL_PAUSE);
            }
            self.transmit(&Message::with(address, value));
            return;
        }
        let Some(value) = fit(&address, value, |a| self.known.get(a).cloned()) else {
            // Meant for an effect that is no longer there. Tell the interface the truth.
            if self.known.contains_key(&address) {
                self.changed.insert(address);
            }
            return;
        };
        if let Some(slot) = loaded_effect(&address) {
            self.forget_effect(slot);
        }
        if let Some(batch) = &mut self.batch {
            batch.give_up_on(&address);
        }
        let now = Instant::now();
        let (before, earlier) = match self.writes.remove(&address) {
            Some(mut last) => {
                // Not sent yet, so the mixer cannot hold it.
                if last.attempts > 0 {
                    last.earlier.push_back(last.wanted);
                }
                if last.earlier.len() > EARLIER_MOVES {
                    last.earlier.pop_front();
                }
                (last.before, last.earlier)
            }
            None => (self.known.get(&address).cloned(), VecDeque::new()),
        };
        self.known.insert(address.clone(), value.clone());
        // The interface already shows this value, so there is nothing to report.
        self.changed.remove(&address);
        let write = Write { earlier, ..Write::new(before, value, now, false) };
        self.writes.insert(address, write);
    }

    /// The mixer saves under the name it holds at that moment, which would be the last song's if ours was lost.
    fn save_when_named(&mut self, now: Instant) {
        let named = !self.writes.contains_key("/-snap/name");
        if self.save.as_ref().is_some_and(|save| named || now >= save.latest) {
            self.save_now(now);
        }
    }

    /// Sent once, like every action.
    fn save_now(&mut self, now: Instant) {
        let Some(Save { slot, .. }) = self.save.take() else { return };
        self.flush_writes(now);
        if let Value::Int(slot) = &slot {
            self.saved_name = Some(format!("/-snap/{slot:02}/name"));
        }
        self.transmit(&Message::with("/-snap/save", slot));
        self.resync_at = Some(now + RECALL_PAUSE);
    }

    /// Sends the next values of a file, a few at a time, or moves to its next stage.
    fn pump_batch(&mut self, now: Instant, budget: usize) {
        let Some(batch) = &mut self.batch else { return };
        let unsafe_to_go_on = |batch: &Batch, stage: &Stage| {
            stage.must_arrive && batch.failed.len() > batch.failed_before
        };
        while batch.waiting.is_empty() {
            match batch.stages.front() {
                None => return self.end_batch(SendEnd::Finished),
                Some(stage) if !stage.values.is_empty() => break,
                Some(stage) if unsafe_to_go_on(batch, stage) => {
                    return self.end_batch(SendEnd::NotSafe);
                }
                Some(_) => {
                    batch.stages.pop_front();
                    batch.failed_before = batch.failed.len();
                }
            }
        }
        let Some(stage) = batch.stages.front_mut() else { return };
        let room = BATCH_IN_FLIGHT.saturating_sub(batch.waiting.len()).min(budget);
        for _ in 0..room {
            let Some((address, value)) = stage.values.pop() else { break };
            // Unlike a move made here, the interface does not know this value yet.
            // It is reported once the mixer confirms it.
            let before = self.known.get(&address).cloned();
            batch.waiting.insert(address.clone());
            batch.touched.insert(address.clone());
            self.writes.insert(address, Write::new(before, value, now, true));
        }
    }

    fn settle_in_batch(&mut self, address: &str, arrived: bool) {
        let Some(batch) = &mut self.batch else { return };
        if !batch.waiting.remove(address) {
            return;
        }
        if arrived {
            batch.confirmed += 1;
        } else {
            batch.failed.push(address.to_owned());
        }
    }

    fn end_batch(&mut self, end: SendEnd) {
        let Some(batch) = self.batch.take() else { return };
        // Nothing of an ended batch may be sent again.
        self.writes.retain(|_, write| !write.from_file);
        self.sending.store(false, Ordering::Release);
        let Batch { confirmed, total, failed, reply, touched, .. } = batch;
        let done = confirmed + failed.len();
        let _ = self.events.try_send(Event::Sending { done, total });
        // Nobody is listening if the sender went away.
        drop(reply.send(SendReport { end, confirmed, total, failed }));
        if end == SendEnd::Lost {
            return;
        }
        // Links change the other channel of a pair as well.
        if touched.iter().any(|address| address.starts_with("/config/") && address.contains("link"))
        {
            self.read_mix();
        } else {
            self.ask_later(touched.iter().map(String::as_str));
        }
    }

    fn on_tick(&mut self, now: Instant) {
        self.watch_link(now);
        if self.is_online() {
            if self.last_renew.is_none_or(|t| now - t >= RENEW_EVERY) {
                self.last_renew = Some(now);
                self.subscribe();
            }
            if self.resync_at.is_some_and(|t| now >= t) {
                self.resync_at = None;
                self.read_mix();
                if let Some(name) = self.saved_name.take() {
                    self.ask_later([name.as_str()].into_iter());
                }
            }
            self.save_when_named(now);
            let mut budget = read_budget(now - self.last_pump);
            self.last_pump = now;
            if self.batch.is_some() {
                let half = (budget / 2).max(1);
                self.pump_batch(now, half);
                budget -= half;
            }
            self.flush_writes(now);
            self.confirm_writes(now);
            self.pump_reads(now, budget);
            if self.monitor.due(now) {
                self.transmit(&Message::query("/xinfo"));
            }
            if self.queue.is_empty()
                && self.reads.is_empty()
                && let Some(since) = self.reading_since.take()
            {
                self.reading_took = Some(now - since);
            }
        }
        self.report();
        if now - self.last_health >= HEALTH_EVERY && self.is_online() {
            self.last_health = now;
            if let Some(health) = self.monitor.health(now, self.reading_took) {
                let _ = self.events.try_send(Event::Health { health });
            }
        }
    }

    fn watch_link(&mut self, now: Instant) {
        let silence = now - self.last_heard;
        if self.is_online() && silence >= LOST_AFTER {
            self.link.send_replace(Link::Lost);
            self.link_changed = true;
            self.end_batch(SendEnd::Lost);
            self.writes.clear();
            self.reads.clear();
            self.queue.clear();
            self.resync_at = None;
            (self.save, self.saved_name) = (None, None);
        }
        if silence >= INTERRUPTED_AFTER && self.lines == Lines::NotKnown {
            self.monitor.interrupted();
        }
        if silence >= PROBE_AFTER && now - self.last_probe >= PROBE_AFTER {
            self.last_probe = now;
            if !self.is_online() {
                self.follow_network();
            }
            self.transmit(&Message::query("/xinfo"));
        }
    }

    /// A socket keeps the address that this computer had when it connected. After changing from a cable to
    /// Wi-Fi, answers would go to an address that is gone.
    fn follow_network(&mut self) {
        let fresh = || -> io::Result<Option<UdpSocket>> {
            let fresh = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
            fresh.connect(self.socket.peer_addr()?)?;
            // Otherwise the present one stays: an answer may still be on its way to it.
            if fresh.local_addr()?.ip() == self.socket.local_addr()?.ip() {
                return Ok(None);
            }
            fresh.set_nonblocking(true)?;
            UdpSocket::from_std(fresh).map(Some)
        };
        // Without any network it is tried again with the next probe.
        if let Ok(Some(socket)) = fresh() {
            self.socket = socket;
        }
    }

    fn subscribe(&self) {
        self.transmit(&Message::query("/xremote"));
        for id in [meters::LEVELS, meters::EFFECTS, meters::DYNAMICS] {
            let which = Value::Text(format!("/meters/{id}"));
            self.transmit(&Message::with("/meters", which));
        }
    }

    /// Sends the newest value of everything that moved. A fast drag therefore
    /// costs one packet per tick, however many events the mouse produced.
    fn flush_writes(&mut self, now: Instant) {
        let mut outgoing = Vec::new();
        for (address, write) in self.writes.iter_mut().filter(|(_, w)| w.dirty) {
            write.dirty = false;
            write.last_sent = now;
            write.attempts += 1;
            outgoing.push((address.clone(), write.wanted.clone()));
        }
        let outgoing: Vec<Message> = outgoing
            .into_iter()
            .filter_map(|(address, value)| self.write(address, value))
            .collect();
        for message in &outgoing {
            self.transmit(message);
        }
    }

    /// How to tell the mixer this value. In a line, the others keep what they are to be. `None` if that
    /// is not known yet: it is tried again, like a packet that was lost.
    fn write(&self, address: String, value: Value) -> Option<Message> {
        if !only_in_line(&address) {
            return Some(Message::with(address, value));
        }
        let line = self.registry.line_of(&address)?;
        let present = |a: &String| match self.writes.get(a) {
            Some(write) => Some(write.wanted.clone()),
            None => self.known.get(a).cloned(),
        };
        let values: Option<Vec<Value>> = line.params.iter().map(present).collect();
        Some(Message::with_all(line.address.clone(), values?))
    }

    fn confirm_writes(&mut self, now: Instant) {
        let mut ask = HashSet::new();
        // When the mixer answers nothing at all, it is the link that failed, not
        // these values. The dropout timer deals with that.
        let silent = now - self.last_heard >= PROBE_AFTER;
        let abandoned: Vec<String> = self
            .writes
            .iter()
            .filter(|(_, w)| w.unanswered >= READ_ATTEMPTS && !(w.from_file && silent))
            .map(|(address, _)| address.clone())
            .collect();
        for address in abandoned {
            self.writes.remove(&address);
            self.settle_in_batch(&address, false);
        }
        for (address, write) in self.writes.iter_mut().filter(|(_, w)| !w.dirty) {
            let due = match write.confirm_sent {
                None => {
                    let settle = if write.from_file { BATCH_SETTLE } else { SETTLE };
                    now - write.last_sent >= settle
                }
                Some(sent) => now - sent >= self.pace.timeout(write.unanswered),
            };
            if due {
                write.confirm_sent = Some(now);
                write.unanswered = write.unanswered.saturating_add(1);
                ask.insert(address.clone());
            }
        }
        // One question can confirm several values of a line.
        let questions: HashSet<&str> = ask.iter().map(|address| self.question(address)).collect();
        for question in questions {
            self.transmit(&Message::query(question));
        }
    }

    fn pump_reads(&mut self, now: Instant, mut budget: usize) {
        let overdue: Vec<String> = self
            .reads
            .iter()
            .filter(|(_, r)| now - r.sent >= self.pace.timeout(r.attempts))
            .map(|(a, _)| a.clone())
            .take(budget)
            .collect();
        budget -= overdue.len();
        for address in overdue {
            self.pace.missed(now);
            let is_line = self.registry.line(&address).is_some();
            let Some(read) = self.reads.get_mut(&address) else { continue };
            // A mixer that answers other questions meanwhile. A network that stands still answers none.
            if is_line
                && self.lines == Lines::NotKnown
                && read.attempts >= FIRST_LINE_ATTEMPTS
                && self.monitor.answered_around(read.sent)
            {
                self.lines = Lines::No;
                self.read_everything();
                return;
            }
            if read.attempts >= READ_ATTEMPTS {
                // This firmware does not know the parameter. Move on.
                self.reads.remove(&address);
                if is_line {
                    self.ask_singly(&address, 0);
                }
                continue;
            }
            read.attempts += 1;
            read.sent = now;
            self.transmit(&Message::query(address));
        }
        while budget > 0 && self.reads.len() < self.pace.window() {
            let Some(address) = self.queue.pop_front() else { break };
            self.transmit(&Message::query(address.clone()));
            self.reads.insert(address, Read { sent: now, attempts: 1 });
            budget -= 1;
        }
    }

    /// Passes news to the interface. If its queue is full, everything stays
    /// pending and goes out, already merged, on a later tick.
    fn report(&mut self) {
        if self.link_changed {
            let link = *self.link.borrow();
            if self.events.try_send(Event::Link { link }).is_err() {
                return;
            }
            self.link_changed = false;
        }
        if !self.changed.is_empty() {
            let Ok(slot) = self.events.try_reserve() else { return };
            let values = self
                .changed
                .drain()
                .filter_map(|a| self.known.get(&a).cloned().map(|v| (a, v)))
                .collect();
            slot.send(Event::Params { values });
        }
        if let Some(batch) = &mut self.batch {
            let done = batch.confirmed + batch.failed.len();
            if batch.reported != Some(done) {
                let event = Event::Sending { done, total: batch.total };
                if self.events.try_send(event).is_ok() {
                    batch.reported = Some(done);
                }
            }
        }
        let done = self.sync_total - self.queue.len() - self.reads.len().min(self.sync_total);
        if self.is_online() && self.sync_reported != Some(done) {
            let event = Event::Sync { done, total: self.sync_total };
            if self.events.try_send(event).is_ok() {
                self.sync_reported = Some(done);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_value_close_to_the_new_one_is_not_mistaken_for_it() {
        let (old, new) = (Value::Float(0.58), Value::Float(0.5813));
        let mut write = Write::new(Some(old.clone()), new, Instant::now(), true);
        assert!(write.was_lost(&old));
        // Rounded by the mixer to its nearest step.
        assert!(!write.was_lost(&Value::Float(0.5806)));
        // If it stays, both are the same step to the mixer.
        write.attempts = BATCH_ATTEMPTS;
        assert!(!write.was_lost(&old) && write.arrived(&old));
    }

    #[tokio::test]
    // A Mac only has 127.0.0.1.
    #[cfg(not(target_os = "macos"))]
    async fn it_follows_this_computer_to_another_address() {
        let mixer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let old = UdpSocket::bind("127.0.0.2:0").await.unwrap();
        old.connect(mixer.local_addr().unwrap()).await.unwrap();
        let (events, _keep) = mpsc::channel(EVENTS);
        let (link, _link) = watch::channel(Link::Lost);
        let mut worker = Worker::new(old, events, link, Arc::default());
        worker.follow_network();
        let moved = worker.socket.local_addr().unwrap();
        assert_eq!(moved.ip(), Ipv4Addr::LOCALHOST);
        assert_eq!(worker.socket.peer_addr().unwrap(), mixer.local_addr().unwrap());
        // Nothing changes while the address is right.
        worker.follow_network();
        assert_eq!(worker.socket.local_addr().unwrap(), moved);
    }

    #[test]
    fn reading_keeps_pace_with_slow_timers() {
        assert_eq!(read_budget(TICK), READS_PER_TICK);
        assert_eq!(read_budget(Duration::from_micros(15_625)), 12);
        assert_eq!(read_budget(Duration::ZERO), 1);
        assert_eq!(read_budget(Duration::from_secs(5)), 2 * READS_PER_TICK);
    }
}
