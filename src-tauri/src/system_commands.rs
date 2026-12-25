//! What the settings may do with the window and the computer.

use std::process::Command;

use tauri::{AppHandle, LogicalSize, WebviewWindow};

use crate::{AppError, data_folder, strips};

/// The smallest window at the usual size. The same as in `tauri.conf.json`.
const SMALLEST: (f64, f64) = (720.0, 480.0);

/// Makes everything in the window larger. The smallest window grows along, so that the layout still fits.
#[tauri::command]
pub fn set_size(window: WebviewWindow, percent: u16) -> Result<(), AppError> {
    let zoom = f64::from(percent.clamp(100, 130)) / 100.0;
    let smallest = LogicalSize::new(SMALLEST.0 * zoom, SMALLEST.1 * zoom);
    window.set_zoom(zoom)?;
    window.set_min_size(Some(smallest))?;
    let now = window.inner_size()?.to_logical::<f64>(window.scale_factor()?);
    if now.width < smallest.width || now.height < smallest.height {
        let (width, height) = (now.width.max(smallest.width), now.height.max(smallest.height));
        window.set_size(LogicalSize::new(width, height))?;
    }
    Ok(())
}

/// Shows the folder with copies of the strips in Explorer or Finder. The interface never names a path.
#[tauri::command]
pub fn show_backups(handle: AppHandle) -> Result<(), AppError> {
    let folder = data_folder(&handle)?.join(strips::BACKUPS);
    if !folder.is_dir() {
        return Err(AppError::NoBackups);
    }
    let program = if cfg!(target_os = "macos") { "open" } else { "explorer" };
    Command::new(program).arg(folder).spawn()?;
    Ok(())
}
