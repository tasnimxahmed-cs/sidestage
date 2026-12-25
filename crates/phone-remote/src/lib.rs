//! A page for a phone on the same network: the song that is on, Next, and Previous. It can do
//! nothing else to the mixer. No windows here, and no mixer: whoever starts it says what is on, and
//! loads the snapshots it asks for.

mod http;
mod rules;

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use rules::Guard;

/// Easy to type for who cannot scan. Another one is used if this is taken.
pub const PORT: u16 = 1818;
/// Without I, O, 0 and 1, which look alike.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CODE_LENGTH: usize = 8;
/// A phone asks at least once a second while its page is open.
const PHONE_GONE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub slot: u8,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Online,
    /// The mixer does not answer the laptop.
    Lost,
    /// The laptop is not connected to a mixer.
    #[default]
    None,
}

/// What is on at the laptop.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Show {
    pub link: Link,
    /// In the order of the show. Empty until all of them are known.
    pub songs: Vec<Song>,
    /// The slot that the mixer says is loaded.
    pub current: Option<u8>,
    /// Goes up with every change, so that a phone can wait for the next one.
    version: u64,
}

/// Kept for as long as the app runs, whether the remote is on or not.
#[derive(Debug, Default)]
pub struct Stage(watch::Sender<Show>);

impl Stage {
    pub fn update(&self, change: impl FnOnce(&mut Show)) {
        self.0.send_if_modified(|show| {
            let before = show.clone();
            change(show);
            let changed = *show != before;
            show.version = before.version + u64::from(changed);
            changed
        });
    }
}

/// Asks the mixer for a snapshot, once. False if there is no connection.
type Load = Box<dyn Fn(u8) -> bool + Send + Sync>;

struct Shared {
    code: String,
    show: watch::Receiver<Show>,
    load: Load,
    guard: Mutex<Guard>,
    phones: Mutex<HashMap<IpAddr, Instant>>,
    started: Instant,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// Milliseconds on this side's clock. The phone reckons with it, because the clocks of a phone
    /// and a laptop can be minutes apart.
    fn clock(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn saw(&self, phone: IpAddr) {
        let mut phones = lock(&self.phones);
        phones.retain(|_, seen| seen.elapsed() < PHONE_GONE);
        phones.insert(phone, Instant::now());
    }
}

/// The running remote. Dropping it switches it off, with everyone still connected.
pub struct Remote {
    shared: Arc<Shared>,
    port: u16,
    server: JoinHandle<()>,
}

/// What the laptop shows, so that a phone can find the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Invitation {
    /// Without the code. `None` if this computer is on no network.
    pub address: Option<String>,
    pub code: String,
    pub picture: Option<Picture>,
    pub phones: usize,
}

/// A QR code as the path of an SVG, of one unit per square.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picture {
    pub size: i32,
    pub path: String,
}

impl Remote {
    /// Tries this port first, and then any other.
    pub async fn start(
        port: u16,
        stage: &Stage,
        load: impl Fn(u8) -> bool + Send + Sync + 'static,
    ) -> io::Result<Self> {
        // On every address: the laptop's own can change when its Wi-Fi comes back.
        let any = Ipv4Addr::UNSPECIFIED;
        let listener = match TcpListener::bind((any, port)).await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind((any, 0)).await?,
        };
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            code: new_code()?,
            show: stage.0.subscribe(),
            load: Box::new(load),
            guard: Mutex::default(),
            phones: Mutex::default(),
            started: Instant::now(),
        });
        let server = tokio::spawn(http::serve(listener, Arc::clone(&shared)));
        Ok(Self { shared, port, server })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `mixer` tells which of this computer's networks is meant, if it is on several.
    pub fn invitation(&self, mixer: Option<Ipv4Addr>) -> Invitation {
        let address = own_address(mixer).map(|ip| format!("http://{ip}:{}", self.port));
        let code = self.shared.code.clone();
        let picture = address.as_ref().and_then(|address| picture(&format!("{address}/#{code}")));
        let mut phones = lock(&self.shared.phones);
        phones.retain(|_, seen| seen.elapsed() < PHONE_GONE);
        Invitation { address, code, picture, phones: phones.len() }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn new_code() -> io::Result<String> {
    let mut bytes = [0_u8; CODE_LENGTH];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    // 32 letters, so each is equally likely.
    Ok(bytes.iter().map(|byte| char::from(LETTERS[usize::from(byte % 32)])).collect())
}

/// The address that the others on the network reach this computer at.
fn own_address(mixer: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
    // Reserved for examples, so it stands for "anywhere else". Connecting UDP sends nothing.
    let elsewhere = Ipv4Addr::new(192, 0, 2, 1);
    [mixer, Some(elsewhere)].into_iter().flatten().find_map(|to| {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        socket.connect((to, 9)).ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
            _ => None,
        }
    })
}

fn picture(text: &str) -> Option<Picture> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let size = code.size();
    let dark = (0..size).flat_map(|y| (0..size).map(move |x| (x, y)));
    let path = dark
        .filter(|&(x, y)| code.get_module(x, y))
        .map(|(x, y)| format!("M{x} {y}h1v1h-1z"))
        .collect();
    Some(Picture { size, path })
}
