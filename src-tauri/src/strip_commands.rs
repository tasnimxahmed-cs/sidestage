//! What the interface may do with the library of strips. As with files, it never names a path.

use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

use roster::{Edit, Place, Roster};
use serde::Serialize;
use xr18_core::session::SendReport;

use crate::file_commands::{chosen, complete_state};
use crate::strips::{self, Check, Library, Load, Overview, StripProblem};
use crate::{App, AppError};

/// Runs one thing at a time on the library, in this computer's folder for the app's data.
fn with_library<T>(
    handle: &AppHandle,
    act: impl FnOnce(&Library) -> Result<T, StripProblem>,
) -> Result<T, AppError> {
    let app = handle.state::<App>();
    let _one_at_a_time = app.library();
    // So that a test build never touches the real strips.
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("SIDESTAGE_DATA") {
        return Ok(act(&Library::new(folder.into()))?);
    }
    let folder = handle.path().app_data_dir().map_err(|_| AppError::NoDataFolder)?;
    Ok(act(&Library::new(folder))?)
}

#[tauri::command]
pub fn strips(handle: AppHandle) -> Result<Overview, AppError> {
    with_library(&handle, |library| Ok(library.read()?.into()))
}

#[tauri::command]
pub fn edit_strips(handle: AppHandle, edit: Edit) -> Result<Overview, AppError> {
    with_library(&handle, |library| Ok(library.edit(edit, strips::now())?.into()))
}

#[tauri::command]
pub async fn save_strip(
    app: State<'_, App>,
    handle: AppHandle,
    channel: u8,
    place: Place,
    only_this_mic: bool,
) -> Result<Overview, AppError> {
    let state = complete_state(&*app.session()?).await?;
    let load = Load { channel, place };
    let now = strips::now();
    with_library(&handle, |library| {
        let save = |roster: &mut Roster| strips::save(roster, &load, only_this_mic, &state, now);
        Ok(library.change(now, false, save)?.into())
    })
}

#[tauri::command]
pub async fn check_strips(
    app: State<'_, App>,
    handle: AppHandle,
    loads: Vec<Load>,
) -> Result<Check, AppError> {
    let state = complete_state(&*app.session()?).await?;
    with_library(&handle, |library| strips::check(&library.read()?, &loads, &state))
}

#[tauri::command]
pub async fn load_strips(
    app: State<'_, App>,
    handle: AppHandle,
    loads: Vec<Load>,
    seen: String,
) -> Result<SendReport, AppError> {
    let session = app.session()?;
    let state = complete_state(&session).await?;
    let stages =
        with_library(&handle, |library| strips::stages(&library.read()?, &loads, &seen, &state))?;
    Ok(session.send_stages(stages).await?)
}

/// After another song was loaded: puts who is on these channels now in the lineup. Sends nothing.
#[tauri::command]
pub async fn recognize_strips(
    app: State<'_, App>,
    handle: AppHandle,
    channels: Vec<u8>,
) -> Result<Overview, AppError> {
    let state = complete_state(&*app.session()?).await?;
    with_library(&handle, |library| {
        Ok(strips::recognize(library, &channels, &state, strips::now())?.into())
    })
}

/// False if it was cancelled.
#[tauri::command]
pub async fn export_strips(handle: AppHandle, window: WebviewWindow) -> Result<bool, AppError> {
    let roster = with_library(&handle, Library::read)?;
    let (reply, answer) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export Strips")
        .set_file_name("Sidestage Strips.json")
        .add_filter("Sidestage Strips", &["json"])
        .save_file(move |path| drop(reply.send(path)));
    let Some(path) = chosen(answer).await else { return Ok(false) };
    strips::write_export(&path, &roster)?;
    Ok(true)
}

/// What is in a file that was chosen.
#[derive(Debug, Serialize)]
pub struct Import {
    name: String,
    people: usize,
    strips: usize,
}

/// Reads a file of strips and keeps it aside. `None` if it was cancelled.
#[tauri::command]
pub async fn import_strips(
    app: State<'_, App>,
    window: WebviewWindow,
) -> Result<Option<Import>, AppError> {
    let (reply, answer) = oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Import Strips")
        .add_filter("Sidestage Strips", &["json"])
        .pick_file(move |path| drop(reply.send(path)));
    let Some(path) = chosen(answer).await else { return Ok(None) };
    let roster = strips::read_import(&path)?;
    let import = Import {
        name: crate::files::name_of(&path),
        people: roster.people.len(),
        strips: roster.strip_count(),
    };
    *app.import() = Some(roster);
    Ok(Some(import))
}

/// Puts the strips that were read in place of the present ones, of which a copy is kept.
#[tauri::command]
pub fn take_import(app: State<'_, App>, handle: AppHandle) -> Result<Overview, AppError> {
    let roster = app.import().take().ok_or(StripProblem::NothingToImport)?;
    with_library(&handle, |library| Ok(library.replace(roster, strips::now())?.into()))
}
