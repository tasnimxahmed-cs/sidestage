//! The desktop shell: a thin layer that hands the interface's requests to
//! `xr18-core` and streams events back. No mixer logic belongs here.

use std::net::Ipv4Addr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serializer;
use tauri::State;
use tauri::ipc::Channel;
use xr18_core::MIXER_PORT;
use xr18_core::discovery::{self, MixerInfo};
use xr18_core::osc::Value;
use xr18_core::session::{Event, Session, SessionError};
use xr18_sim::Sim;

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error("That is not a valid address. It should look like 192.168.1.50.")]
    BadAddress,
    #[error(
        "No mixer answered at {0}. Check that it is on and that this computer is on its network."
    )]
    NoAnswer(Ipv4Addr),
    #[error("Not connected to a mixer.")]
    NotConnected,
    #[error("The network is not available: {0}")]
    Network(#[from] std::io::Error),
    #[error("{0}")]
    Session(SessionError),
}

impl From<SessionError> for AppError {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::NoAnswer(ip) => Self::NoAnswer(ip),
            SessionError::Offline => Self::NotConnected,
            SessionError::Network(error) => Self::Network(error),
            other => Self::Session(other),
        }
    }
}

impl serde::Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

struct Active {
    session: Session,
    /// Keeps the demo mixer running for as long as it is in use.
    _demo: Option<Sim>,
}

#[derive(Default)]
struct App {
    active: Mutex<Option<Active>>,
}

impl App {
    fn active(&self) -> MutexGuard<'_, Option<Active>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn open(
        &self,
        ip: Ipv4Addr,
        port: u16,
        demo: Option<Sim>,
        events: Channel<Event>,
    ) -> Result<MixerInfo, AppError> {
        // Close the old connection before opening another.
        self.active().take();
        let (session, mut incoming) = Session::connect(ip, port).await?;
        let info = session.info.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(event) = incoming.recv().await {
                if events.send(event).is_err() {
                    break;
                }
            }
        });
        *self.active() = Some(Active { session, _demo: demo });
        Ok(info)
    }
}

#[tauri::command]
async fn discover() -> Result<Vec<MixerInfo>, AppError> {
    Ok(discovery::discover(Duration::from_millis(1_200)).await?)
}

#[tauri::command]
async fn connect(
    app: State<'_, App>,
    ip: String,
    events: Channel<Event>,
) -> Result<MixerInfo, AppError> {
    let ip: Ipv4Addr = ip.trim().parse().map_err(|_| AppError::BadAddress)?;
    // Public ranges are allowed: universities and venues often use them internally.
    if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
        return Err(AppError::BadAddress);
    }
    app.open(ip, MIXER_PORT, None, events).await
}

#[tauri::command]
async fn connect_demo(app: State<'_, App>, events: Channel<Event>) -> Result<MixerInfo, AppError> {
    let demo = Sim::start(Ipv4Addr::LOCALHOST, 0).await?;
    let port = demo.port();
    app.open(Ipv4Addr::LOCALHOST, port, Some(demo), events).await
}

#[tauri::command]
fn disconnect(app: State<'_, App>) {
    app.active().take();
}

#[tauri::command]
fn set_param(app: State<'_, App>, address: String, value: Value) -> Result<(), AppError> {
    let guard = app.active();
    let active = guard.as_ref().ok_or(AppError::NotConnected)?;
    Ok(active.session.set(&address, value)?)
}

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            discover,
            connect,
            connect_demo,
            disconnect,
            set_param
        ])
        .run(tauri::generate_context!())
}
