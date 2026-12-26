//! The desktop shell: a thin layer that hands the interface's requests to
//! `xr18-core` and streams events back. No mixer logic belongs here.

mod file_commands;
mod files;
mod recognize;
mod remote_commands;
mod setlist;
mod strip_commands;
mod strips;
mod system_commands;

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use phone_remote::{Remote, Song, Stage};
use serde::Serializer;
use tauri::State;
use tauri::ipc::Channel;
use tauri::menu::{Menu, MenuItem, MenuItemKind};
use tauri::{AppHandle, Manager, RunEvent, Window, WindowEvent};
use xr18_core::MIXER_PORT;
use xr18_core::discovery::{self, MixerInfo};
use xr18_core::osc::Value;
use xr18_core::session::{Event, Session, SessionError};
use xr18_sim::Sim;

use files::{FileProblem, OpenFile};
use setlist::SetlistProblem;
use strips::StripProblem;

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
    #[error("The mixer is still being read. Try again in a few seconds.")]
    StillReading,
    #[error("{0}")]
    Session(SessionError),
    #[error("{0}")]
    File(#[from] FileProblem),
    #[error("{0}")]
    Strips(#[from] StripProblem),
    #[error("{0}")]
    Setlist(#[from] SetlistProblem),
    #[error("This computer has no folder for the app's data, so nothing can be kept.")]
    NoDataFolder,
    #[error("There are no backups yet. The first one is made when a strip changes.")]
    NoBackups,
    #[error("The window could not be changed: {0}")]
    Window(#[from] tauri::Error),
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
    /// Shared only with a command that is using it at that moment.
    session: Arc<Session>,
    /// Keeps the demo mixer running for as long as it is in use.
    _demo: Option<Sim>,
}

#[derive(Default)]
struct App {
    active: Mutex<Option<Active>>,
    file: Mutex<Option<OpenFile>>,
    /// Muted only for as long as this app runs.
    unmute: Mutex<Vec<String>>,
    /// Held while the library of strips or the song order is read or saved.
    library: Mutex<()>,
    /// Strips read from a file, until someone says that they may replace the library.
    import: Mutex<Option<roster::Roster>>,
    /// What a phone may know. Up to date even while the remote is off.
    stage: Arc<Stage>,
    remote: Mutex<Option<Remote>>,
    /// Counts connections, so that late news of an earlier mixer is not taken for this one's.
    connection: Arc<AtomicU64>,
}

impl App {
    fn active(&self) -> MutexGuard<'_, Option<Active>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self) -> MutexGuard<'_, Option<OpenFile>> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn unmute(&self) -> MutexGuard<'_, Vec<String>> {
        self.unmute.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn library(&self) -> MutexGuard<'_, ()> {
        self.library.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn import(&self) -> MutexGuard<'_, Option<roster::Roster>> {
        self.import.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remote(&self) -> MutexGuard<'_, Option<Remote>> {
        self.remote.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn disconnect(&self) {
        self.unmute().clear();
        self.connection.fetch_add(1, Ordering::AcqRel);
        self.stage.update(remote_commands::forget);
        if let Some(active) = self.active().take() {
            // A file on its way would otherwise keep the old connection alive.
            let _ = active.session.stop_sending();
        }
    }

    async fn open(
        &self,
        ip: Ipv4Addr,
        port: u16,
        demo: Option<Sim>,
        events: Channel<Event>,
    ) -> Result<MixerInfo, AppError> {
        // Close the old connection before opening another.
        self.disconnect();
        let (session, mut incoming) = Session::connect(ip, port).await?;
        let info = session.info.clone();
        let (stage, connection) = (Arc::clone(&self.stage), Arc::clone(&self.connection));
        let mine = connection.fetch_add(1, Ordering::AcqRel) + 1;
        stage.update(remote_commands::begin);
        tauri::async_runtime::spawn(async move {
            while let Some(event) = incoming.recv().await {
                stage.update(|show| {
                    if connection.load(Ordering::Acquire) == mine {
                        remote_commands::hear(show, &event);
                    }
                });
                if events.send(event).is_err() {
                    break;
                }
            }
        });
        *self.active() = Some(Active { session: Arc::new(session), _demo: demo });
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
    app.disconnect();
}

#[tauri::command]
fn set_param(app: State<'_, App>, address: String, value: Value) -> Result<(), AppError> {
    let guard = app.active();
    let active = guard.as_ref().ok_or(AppError::NotConnected)?;
    Ok(active.session.set(&address, value)?)
}

/// Solo in PA mutes strips. If the window closes meanwhile, nobody would be left to unmute them.
#[tauri::command]
fn unmute_on_close(app: State<'_, App>, addresses: Vec<String>) {
    *app.unmute() = addresses.into_iter().filter(|a| a.ends_with("/mix/on")).collect();
}

/// Where this computer keeps the strips and the song order.
fn data_folder(handle: &AppHandle) -> Result<PathBuf, AppError> {
    // So that a test build never touches the real ones.
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("SIDESTAGE_DATA") {
        return Ok(folder.into());
    }
    handle.path().app_data_dir().map_err(|_| AppError::NoDataFolder)
}

#[tauri::command]
fn setlist(app: State<'_, App>, handle: AppHandle, mixer: String) -> Result<Vec<Song>, AppError> {
    let _one_at_a_time = app.library();
    Ok(setlist::read(&data_folder(&handle)?, &mixer)?)
}

#[tauri::command]
fn save_setlist(
    app: State<'_, App>,
    handle: AppHandle,
    mixer: String,
    songs: Vec<Song>,
) -> Result<(), AppError> {
    let _one_at_a_time = app.library();
    Ok(setlist::save(&data_folder(&handle)?, &mixer, songs)?)
}

/// Long enough for the unmutes to be sent and, if one is lost, sent again.
const UNMUTE_TIME: Duration = Duration::from_millis(600);

/// Unmutes what `unmute_on_close` named. False if there is nothing to do.
fn unmute(app: &App) -> bool {
    let addresses = std::mem::take(&mut *app.unmute());
    if addresses.is_empty() {
        return false;
    }
    if let Some(active) = app.active().as_ref() {
        for address in &addresses {
            let _ = active.session.set(address, Value::Int(1));
        }
    }
    true
}

/// The same, then closes the window.
fn unmute_first(window: &Window) -> bool {
    if !unmute(&window.state::<App>()) {
        return false;
    }
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UNMUTE_TIME).await;
        let _ = window.destroy();
    });
    true
}

/// Closes without asking anything. Nobody stays muted because of it.
fn close(window: &Window) {
    if !unmute_first(window) {
        let _ = window.destroy();
    }
}

const QUIT: &str = "quit";

/// A Mac's own Quit ends the app without closing the window, so nothing would ask about unsaved work.
/// This is the usual menu, with a Quit that closes the window.
fn mac_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let items = menu.items()?;
    if let Some(MenuItemKind::Submenu(first)) = items.first() {
        // The last one is Quit.
        let count = first.items()?.len();
        first.remove_at(count.saturating_sub(1))?;
        first.append(&MenuItem::with_id(app, QUIT, "Quit Sidestage", true, Some("Cmd+Q"))?)?;
    }
    Ok(menu)
}

pub fn run() -> tauri::Result<()> {
    let mut builder = tauri::Builder::default();
    if cfg!(target_os = "macos") {
        builder = builder.menu(mac_menu).on_menu_event(|app, event| {
            if event.id() == QUIT {
                for window in app.webview_windows().values() {
                    let _ = window.close();
                }
            }
        });
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && (file_commands::keep_open(window.app_handle(), window.label())
                    || unmute_first(window))
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            discover,
            connect,
            connect_demo,
            disconnect,
            set_param,
            unmute_on_close,
            setlist,
            save_setlist,
            remote_commands::remote,
            remote_commands::set_remote,
            remote_commands::remote_songs,
            system_commands::set_size,
            system_commands::show_backups,
            file_commands::open_file,
            file_commands::capture_file,
            file_commands::save_file,
            file_commands::close_file,
            file_commands::file_values,
            file_commands::set_file_param,
            file_commands::compare_file,
            file_commands::check_file,
            file_commands::send_file,
            file_commands::stop_sending,
            strip_commands::strips,
            strip_commands::edit_strips,
            strip_commands::save_strip,
            strip_commands::check_strips,
            strip_commands::load_strips,
            strip_commands::recognize_strips,
            strip_commands::export_strips,
            strip_commands::import_strips,
            strip_commands::take_import,
        ])
        .build(tauri::generate_context!())?;
    app.run(|app, event| {
        // Quit from the Dock and logging out come here without closing the window.
        if matches!(event, RunEvent::Exit) && unmute(&app.state::<App>()) {
            std::thread::sleep(UNMUTE_TIME);
        }
    });
    Ok(())
}
