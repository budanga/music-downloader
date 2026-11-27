use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::db::{settings, Db};
use crate::downloader::ytdlp::YtDlp;
use crate::error::Result;

/// Opens the file with its default app (Electron's shell.openPath)
#[tauri::command(async)]
pub fn system_open_file(file_path: String) {
    if let Err(e) = tauri_plugin_opener::open_path(&file_path, None::<&str>) {
        eprintln!("Failed to open {file_path}: {e}");
    }
}

/// Opens Explorer with the file selected (Electron's shell.showItemInFolder)
#[tauri::command(async)]
pub fn system_show_in_folder(file_path: String) {
    if let Err(e) = tauri_plugin_opener::reveal_item_in_dir(&file_path) {
        eprintln!("Failed to show {file_path}: {e}");
    }
}

#[tauri::command(async)]
pub fn system_choose_directory(window: WebviewWindow) -> Option<String> {
    window
        .dialog()
        .file()
        .set_parent(&window)
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn system_choose_file(window: WebviewWindow) -> Option<String> {
    window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Executable", &["exe"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

fn ytdlp(db: &Db) -> YtDlp {
    let s = settings::get_all_settings(&db.conn()).unwrap_or_else(|_| settings::defaults());
    let get = |key: &str| s.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    YtDlp::new(&get("ytdlpPath"), &get("ffmpegPath"))
}

#[tauri::command(async)]
pub fn system_check_ytdlp(db: State<'_, Db>) -> Value {
    match ytdlp(&db).check_availability() {
        Ok(version) => json!({ "available": true, "version": version }),
        Err(e) => json!({ "available": false, "error": e.0 }),
    }
}

#[tauri::command(async)]
pub fn system_update_ytdlp(db: State<'_, Db>) -> Value {
    match ytdlp(&db).self_update() {
        Ok(result) => json!({ "success": true, "result": result }),
        Err(e) => json!({ "success": false, "error": e.0 }),
    }
}

/// <Music folder>\MusicDownloader, like app.getPath('music') in Electron
#[tauri::command]
pub fn system_get_default_download_path(app: AppHandle) -> Result<String> {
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

/// Goes through the window's close request, so "minimize to tray" applies
#[tauri::command]
pub fn system_close_window(window: WebviewWindow) {
    let _ = window.close();
}
