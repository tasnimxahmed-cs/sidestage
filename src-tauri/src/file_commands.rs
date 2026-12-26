//! What the interface may do with files. It never names a path: only the system's
//! own dialogs do, so a bug in the interface cannot read or overwrite anything.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};
use tokio::sync::oneshot;
use xair_files::compare::Warning;
use xr18_core::osc::Value;
use xr18_core::session::{MixerState, SendReport, Session};

use crate::files::{Difference, FileInfo, FileKind, FileProblem, OpenFile};
use crate::{App, AppError};

/// Reading the whole mixer takes about 4 s.
const STATE_PATIENCE: Duration = Duration::from_secs(12);

/// Waits until the mixer has been read completely.
pub async fn complete_state(session: &Session) -> Result<MixerState, AppError> {
    let wait = async {
        loop {
            let state = session.state().await?;
            if state.complete {
                return Ok(state);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(STATE_PATIENCE, wait).await.unwrap_or(Err(AppError::StillReading))
}

impl App {
    pub fn session(&self) -> Result<Arc<Session>, AppError> {
        let active = self.active();
        let active = active.as_ref().ok_or(AppError::NotConnected)?;
        Ok(Arc::clone(&active.session))
    }

    fn with_file<T>(
        &self,
        act: impl FnOnce(&mut OpenFile) -> Result<T, FileProblem>,
    ) -> Result<T, AppError> {
        let mut file = self.file();
        Ok(act(file.as_mut().ok_or(FileProblem::NoneOpen)?)?)
    }
}

/// Shows the system's own dialog for opening a file. `None` if it was cancelled.
#[tauri::command]
pub async fn open_file(
    app: State<'_, App>,
    window: WebviewWindow,
    kind: FileKind,
) -> Result<Option<FileInfo>, AppError> {
    let (title, filter) = match kind {
        FileKind::Scene => ("Load Scene", "Scenes"),
        FileKind::Preset => ("Load Channel Strip", "Channel Strips"),
    };
    let (reply, answer) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(title)
        .add_filter(filter, &[kind.extension()])
        .pick_file(move |path| drop(reply.send(path)));
    let Some(path) = chosen(answer).await else { return Ok(None) };
    let file = OpenFile::read(&path)?;
    let info = file.info();
    *app.file() = Some(file);
    Ok(Some(info))
}

/// A new file from the mixer: a scene, or a preset of one channel.
#[tauri::command]
pub async fn capture_file(app: State<'_, App>, channel: Option<u8>) -> Result<FileInfo, AppError> {
    let session = app.session()?;
    let state = complete_state(&session).await?;
    let file = OpenFile::from_mixer(channel, &state)?;
    let info = file.info();
    *app.file() = Some(file);
    Ok(info)
}

#[tauri::command]
pub async fn save_file(
    app: State<'_, App>,
    window: WebviewWindow,
    ask: bool,
) -> Result<Option<FileInfo>, AppError> {
    save(&app, &window, ask).await
}

/// Saves, asking for a place if there is none yet. `None` if that was cancelled.
async fn save(app: &App, window: &WebviewWindow, ask: bool) -> Result<Option<FileInfo>, AppError> {
    let (name, folder, extension) = app.with_file(|file| {
        let folder = file.path().and_then(|path| path.parent()).map(PathBuf::from);
        Ok((file.name().to_owned(), folder, file.kind().extension()))
    })?;
    if folder.is_some() && !ask {
        return app.with_file(|file| file.save().map(|()| Some(file.info())));
    }
    let (reply, answer) = oneshot::channel();
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Save As")
        .set_file_name(&name)
        .add_filter("X AIR Edit File", &[extension]);
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    dialog.save_file(move |path| drop(reply.send(path)));
    let Some(path) = chosen(answer).await else { return Ok(None) };
    app.with_file(|file| file.save_as(path).map(|()| Some(file.info())))
}

pub async fn chosen(
    answer: oneshot::Receiver<Option<tauri_plugin_dialog::FilePath>>,
) -> Option<PathBuf> {
    answer.await.ok().flatten().and_then(|path| path.into_path().ok())
}

#[tauri::command]
pub fn close_file(app: State<'_, App>) {
    app.file().take();
}

#[tauri::command]
pub fn file_values(app: State<'_, App>) -> Result<Vec<(String, Value)>, AppError> {
    app.with_file(|file| Ok(file.values()))
}

#[tauri::command]
pub fn set_file_param(app: State<'_, App>, address: String, value: Value) -> Result<(), AppError> {
    app.with_file(|file| file.set(&address, value))
}

#[tauri::command]
pub async fn compare_file(app: State<'_, App>, channel: u8) -> Result<Vec<Difference>, AppError> {
    let session = app.session()?;
    let state = complete_state(&session).await?;
    app.with_file(|file| file.compare(channel, &state))
}

#[tauri::command]
pub async fn check_file(
    app: State<'_, App>,
    channel: u8,
    addresses: Vec<String>,
) -> Result<Vec<Warning>, AppError> {
    let session = app.session()?;
    let state = complete_state(&session).await?;
    app.with_file(|file| file.check(channel, &addresses, &state))
}

#[tauri::command]
pub async fn send_file(
    app: State<'_, App>,
    channel: u8,
    addresses: Vec<String>,
) -> Result<SendReport, AppError> {
    let session = app.session()?;
    let state = complete_state(&session).await?;
    let stages = app.with_file(|file| file.stages(channel, &addresses, &state))?;
    Ok(session.send_stages(stages).await?)
}

#[tauri::command]
pub fn stop_sending(app: State<'_, App>) -> Result<(), AppError> {
    Ok(app.session()?.stop_sending()?)
}

/// Asks before unsaved work is lost with the window. True if it must stay open.
pub fn keep_open(app: &AppHandle, label: &str) -> bool {
    const SAVE: &str = "Save and Close";
    const DISCARD: &str = "Close Without Saving";
    let name = match app.state::<App>().file().as_ref() {
        Some(file) if file.changed() => file.name().to_owned(),
        _ => return false,
    };
    let Some(window) = app.get_webview_window(label) else { return false };
    app.dialog()
        .message(format!("{name} has changes that are not saved."))
        .title("Close Sidestage?")
        .kind(MessageDialogKind::Warning)
        .parent(&window)
        // Enter picks the first. Escape counts as the last, so that one must be harmless.
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            SAVE.into(),
            DISCARD.into(),
            "Keep Open".into(),
        ))
        .show_with_result(move |answer| match answer {
            MessageDialogResult::Custom(text) if text == DISCARD => close(&window),
            MessageDialogResult::Custom(text) if text == SAVE => {
                tauri::async_runtime::spawn(save_and_close(window));
            }
            _ => {}
        });
    true
}

fn close(window: &WebviewWindow) {
    crate::close(&window.as_ref().window());
}

async fn save_and_close(window: WebviewWindow) {
    match save(&window.state::<App>(), &window, false).await {
        Ok(Some(_)) => close(&window),
        Ok(None) => {}
        Err(error) => {
            let dialog = window.dialog().message(error.to_string()).title("Not Saved");
            dialog.kind(MessageDialogKind::Error).parent(&window).show(|_| {});
        }
    }
}
