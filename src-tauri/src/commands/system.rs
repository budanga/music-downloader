//! Window controls are real; the rest are phase 1 stubs until phase 5.

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, WebviewWindow};

#[tauri::command]
pub fn system_open_file(file_path: String) {
    let _ = file_path;
}

#[tauri::command]
pub fn system_show_in_folder(file_path: String) {
    let _ = file_path;
}

#[tauri::command]
pub fn system_choose_directory() -> Option<String> {
    None
}

#[tauri::command]
pub fn system_choose_file() -> Option<String> {
    None
}

#[tauri::command]
pub fn system_check_ytdlp() -> Value {
    json!({ "available": false, "error": "Not implemented yet" })
}

#[tauri::command]
pub fn system_update_ytdlp() -> Value {
    json!({ "success": false, "error": "Not implemented yet" })
}

/// <Music folder>\MusicDownloader, like app.getPath('music') in Electron
#[tauri::command]
pub fn system_get_default_download_path(app: AppHandle) -> crate::error::Result<String> {
    Ok(app.path().audio_dir()?.join("MusicDownloader").to_string_lossy().into_owned())
}

#[tauri::command]
pub fn system_minimize_window(window: WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
pub fn system_maximize_window(window: WebviewWindow) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

#[tauri::command]
pub fn system_close_window(window: WebviewWindow) {
    let _ = window.close();
}
