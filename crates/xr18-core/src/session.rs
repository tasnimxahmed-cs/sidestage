//! A live connection to one mixer.
//!
//! UDP gives no guarantee that anything arrives, so this layer provides it:
//!
//! - **Reads** are retried until answered, a few at a time so Wi-Fi is not flooded.
//! - **Writes** are confirmed. Once a control stops moving, its value is read back;
//!   if the mixer still holds the old value the write was lost and is sent again.
//! - **Dropouts** are noticed within seconds. Everything is re-read on recovery, and
//!   writes that were in flight are dropped, never replayed onto a live show.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use serde::Serialize;
use thiserror::Error;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, timeout};

use crate::discovery::MixerInfo;
use crate::meters;
use crate::osc::{Arg, Message, Value};
use crate::params::{Kind, ParamError, Registry, registry};

const TICK: Duration = Duration::from_millis(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// The mixer forgets a client after 10 s. Renewing at 4 s survives a lost packet.
const RENEW_EVERY: Duration = Duration::from_secs(4);
const PROBE_AFTER: Duration = Duration::from_millis(800);
const LOST_AFTER: Duration = Duration::from_millis(2_500);

const READS_PER_TICK: usize = 8;
const READS_IN_FLIGHT: usize = 32;
const READ_TIMEOUT: Duration = Duration::from_millis(250);
const READ_ATTEMPTS: u8 = 8;

/// How long a control must rest before its value is read back.
const SETTLE: Duration = Duration::from_millis(200);
const CONFIRM_TIMEOUT: Duration = Duration::from_millis(250);
const WRITE_ATTEMPTS: u8 = 4;
/// Recalling a snapshot takes the mixer a moment.
const RECALL_PAUSE: Duration = Duration::from_millis(400);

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
}

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("no mixer answered at {0}")]
    NoAnswer(Ipv4Addr),
    #[error("the network is not available: {0}")]
    Network(#[from] io::Error),
    #[error("not connected to the mixer right now")]
    Offline,
    #[error(transparent)]
    Param(#[from] ParamError),
}

enum Command {
    Set(String, Value),
    Resync,
    State(oneshot::Sender<MixerState>),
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
        let (event_tx, event_rx) = mpsc::channel(256);
        let (link_tx, link_rx) = watch::channel(Link::Online);
        let worker = Worker::new(socket, event_tx, link_tx);
        tokio::spawn(worker.run(command_rx));
        Ok((Self { commands: command_tx, link: link_rx, info }, event_rx))
    }

    /// Changes a parameter. Values are checked against the registry first.
    pub fn set(&self, address: &str, value: Value) -> Result<(), SessionError> {
        let value = registry().check(address, value)?;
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

struct Read {
    sent: Instant,
    attempts: u8,
}

struct Write {
    /// What the mixer held before. Seeing it again means our packet was lost.
    before: Option<Value>,
    wanted: Value,
    dirty: bool,
    last_sent: Instant,
    confirm_sent: Option<Instant>,
    attempts: u8,
    /// Read-backs sent without an answer.
    unanswered: u8,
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

    queue: VecDeque<String>,
    reads: HashMap<String, Read>,
    sync_total: usize,
    sync_reported: Option<usize>,

    writes: HashMap<String, Write>,
    resync_at: Option<Instant>,
    last_pump: Instant,
    last_heard: Instant,
    last_probe: Instant,
    last_renew: Option<Instant>,
}

impl Worker {
    fn new(socket: UdpSocket, events: mpsc::Sender<Event>, link: watch::Sender<Link>) -> Self {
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
            sync_total: 0,
            sync_reported: None,
            writes: HashMap::new(),
            resync_at: None,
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
                    None => return,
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
        let reading = !self.queue.is_empty() || !self.reads.is_empty() || self.resync_at.is_some();
        MixerState { values: self.known.clone(), complete: self.is_online() && !reading }
    }

    fn read_everything(&mut self) {
        self.reads.clear();
        self.queue = self
            .registry
            .iter()
            .filter(|p| !matches!(p.kind, Kind::Trigger { .. }))
            .map(|p| p.address.clone())
            .collect();
        self.sync_total = self.queue.len();
        self.sync_reported = None;
    }

    fn on_packet(&mut self, packet: &[u8]) {
        let Ok(message) = Message::decode(packet) else { return };
        self.last_heard = Instant::now();
        if !self.is_online() {
            self.link.send_replace(Link::Online);
            self.link_changed = true;
            self.last_renew = None;
            // Forget everything, so that every value is reported afresh. The
            // interface may be showing moves that never got this far.
            self.known.clear();
            self.read_everything();
        }

        if let Some(id) = message.address.strip_prefix("/meters/") {
            if let (Ok(id), Some(Arg::Blob(blob))) = (id.parse(), message.args.first())
                && let Some(values) = meters::decode(blob)
            {
                // Meters are disposable: if the interface is behind, skip a frame.
                let _ = self.events.try_send(Event::Meters { id, values });
            }
            return;
        }
        let Some(value) = message.value().cloned() else { return };
        // The mixer is trusted no more than the interface is.
        if let Ok(value) = self.registry.check(&message.address, value) {
            self.on_value(message.address, value);
        }
    }

    fn on_value(&mut self, address: String, value: Value) {
        self.reads.remove(&address);
        if let Some(write) = self.writes.get_mut(&address) {
            // Echoes of our own earlier values would make a moving fader jitter.
            if write.dirty || write.confirm_sent.is_none() {
                return;
            }
            let lost = write.before.as_ref() == Some(&value) && value != write.wanted;
            if lost && write.attempts < WRITE_ATTEMPTS {
                write.dirty = true;
                write.confirm_sent = None;
                return;
            }
            self.writes.remove(&address);
        }
        // Someone recalled a snapshot, perhaps on another device.
        if address == "/-snap/index" && self.known.get(&address).is_some_and(|v| *v != value) {
            self.resync_at = Some(Instant::now() + RECALL_PAUSE);
        }
        if self.known.get(&address) != Some(&value) {
            self.known.insert(address.clone(), value);
            self.changed.insert(address);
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
            if address == "/-snap/load" || address == "/-snap/save" {
                self.flush_writes(Instant::now());
                self.writes.clear();
                self.resync_at = Some(Instant::now() + RECALL_PAUSE);
            }
            self.transmit(&Message::with(address, value));
            return;
        }
        let now = Instant::now();
        let before = match self.writes.remove(&address) {
            Some(earlier) => earlier.before,
            None => self.known.get(&address).cloned(),
        };
        self.known.insert(address.clone(), value.clone());
        // The interface already shows this value, so there is nothing to report.
        self.changed.remove(&address);
        self.writes.insert(
            address,
            Write {
                before,
                wanted: value,
                dirty: true,
                last_sent: now,
                confirm_sent: None,
                attempts: 0,
                unanswered: 0,
            },
        );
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
                self.read_everything();
            }
            self.flush_writes(now);
            self.confirm_writes(now);
            self.pump_reads(now);
        }
        self.report();
    }

    fn watch_link(&mut self, now: Instant) {
        let silence = now - self.last_heard;
        if self.is_online() && silence >= LOST_AFTER {
            self.link.send_replace(Link::Lost);
            self.link_changed = true;
            self.writes.clear();
            self.reads.clear();
            self.queue.clear();
            self.resync_at = None;
        }
        if silence >= PROBE_AFTER && now - self.last_probe >= PROBE_AFTER {
            self.last_probe = now;
            self.transmit(&Message::query("/xinfo"));
        }
    }

    fn subscribe(&self) {
        self.transmit(&Message::query("/xremote"));
        for id in [meters::LEVELS, meters::DYNAMICS] {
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
            outgoing.push(Message::with(address.clone(), write.wanted.clone()));
        }
        for message in &outgoing {
            self.transmit(message);
        }
    }

    fn confirm_writes(&mut self, now: Instant) {
        let mut ask = Vec::new();
        self.writes.retain(|_, w| w.unanswered < READ_ATTEMPTS);
        for (address, write) in self.writes.iter_mut().filter(|(_, w)| !w.dirty) {
            let due = match write.confirm_sent {
                None => now - write.last_sent >= SETTLE,
                Some(sent) => now - sent >= CONFIRM_TIMEOUT,
            };
            if due {
                write.confirm_sent = Some(now);
                write.unanswered += 1;
                ask.push(Message::query(address.clone()));
            }
        }
        for message in &ask {
            self.transmit(message);
        }
    }

    fn pump_reads(&mut self, now: Instant) {
        let mut budget = read_budget(now - self.last_pump);
        self.last_pump = now;
        let overdue: Vec<String> = self
            .reads
            .iter()
            .filter(|(_, r)| now - r.sent >= READ_TIMEOUT)
            .map(|(a, _)| a.clone())
            .take(budget)
            .collect();
        budget -= overdue.len();
        for address in overdue {
            let Some(read) = self.reads.get_mut(&address) else { continue };
            if read.attempts >= READ_ATTEMPTS {
                // This firmware does not know the parameter. Move on.
                self.reads.remove(&address);
                continue;
            }
            read.attempts += 1;
            read.sent = now;
            self.transmit(&Message::query(address));
        }
        while budget > 0 && self.reads.len() < READS_IN_FLIGHT {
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
    fn reading_keeps_pace_with_slow_timers() {
        assert_eq!(read_budget(TICK), READS_PER_TICK);
        assert_eq!(read_budget(Duration::from_micros(15_625)), 12);
        assert_eq!(read_budget(Duration::ZERO), 1);
        assert_eq!(read_budget(Duration::from_secs(5)), 2 * READS_PER_TICK);
    }
}
