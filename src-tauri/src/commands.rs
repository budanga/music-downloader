//! Commands invoked by the renderer through `window.api` (src/renderer/src/api.ts).
//! Each one mirrors an Electron IPC handler from src/main/ipc/handlers.ts.
//!
//! Phase 1: library, playlist, download and settings commands are stubs that return
//! empty data so the UI can boot. Later phases replace them with the real ports.

use serde_json::{json, Value};
use tauri::WebviewWindow;

type CmdResult<T> = Result<T, String>;

fn ok() -> Value {
    json!({ "success": true })
}

// ─── Library ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn library_get_songs(filters: Option<Value>, sort: Option<Value>) -> CmdResult<Value> {
    let _ = (filters, sort);
    Ok(json!([]))
}

#[tauri::command]
pub fn library_get_artists() -> CmdResult<Value> {
    Ok(json!([]))
}

#[tauri::command]
pub fn library_get_albums() -> CmdResult<Value> {
    Ok(json!([]))
}

#[tauri::command]
pub fn library_search(query: String) -> CmdResult<Value> {
    let _ = query;
    Ok(json!([]))
}

#[tauri::command]
pub fn library_get_song(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(Value::Null)
}

#[tauri::command]
pub fn library_update_song(id: String, updates: Value) -> CmdResult<Value> {
    let _ = (id, updates);
    Ok(Value::Null)
}

#[tauri::command]
pub fn library_delete_song(id: String, delete_file: Option<bool>) -> CmdResult<Value> {
    let _ = (id, delete_file);
    Ok(ok())
}

#[tauri::command]
pub fn library_delete_artist(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn library_delete_album(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn library_cleanup() -> CmdResult<Value> {
    Ok(ok())
}

#[tauri::command]
pub fn library_toggle_favorite(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(Value::Null)
}

#[tauri::command]
pub fn library_increment_play_count(id: String) -> CmdResult<()> {
    let _ = id;
    Ok(())
}

#[tauri::command]
pub fn library_get_recently_played(limit: Option<u32>) -> CmdResult<Value> {
    let _ = limit;
    Ok(json!([]))
}

#[tauri::command]
pub fn library_get_most_played(limit: Option<u32>) -> CmdResult<Value> {
    let _ = limit;
    Ok(json!([]))
}

// ─── Playlists ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn playlist_list() -> CmdResult<Value> {
    Ok(json!([]))
}

#[tauri::command]
pub fn playlist_get(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(Value::Null)
}

#[tauri::command]
pub fn playlist_create(
    name: String,
    description: Option<String>,
    thumbnail: Option<String>,
) -> CmdResult<Value> {
    let _ = (name, description, thumbnail);
    Err("Not implemented yet".into())
}

#[tauri::command]
pub fn playlist_update(id: String, updates: Value) -> CmdResult<Value> {
    let _ = (id, updates);
    Ok(Value::Null)
}

#[tauri::command]
pub fn playlist_delete(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn playlist_get_songs(playlist_id: String) -> CmdResult<Value> {
    let _ = playlist_id;
    Ok(json!([]))
}

#[tauri::command]
pub fn playlist_add_song(playlist_id: String, song_id: String) -> CmdResult<Value> {
    let _ = (playlist_id, song_id);
    Ok(ok())
}

#[tauri::command]
pub fn playlist_remove_song(playlist_id: String, song_id: String) -> CmdResult<Value> {
    let _ = (playlist_id, song_id);
    Ok(ok())
}

#[tauri::command]
pub fn playlist_reorder(playlist_id: String, song_id: String, new_index: i64) -> CmdResult<Value> {
    let _ = (playlist_id, song_id, new_index);
    Ok(ok())
}

// ─── Downloads ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn download_start(request: Value) -> CmdResult<Value> {
    let _ = request;
    Ok(json!({ "success": false, "error": "Not implemented yet" }))
}

#[tauri::command]
pub fn download_pause(id: Option<String>) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn download_resume(id: Option<String>) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn download_cancel(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn download_retry(id: String) -> CmdResult<Value> {
    let _ = id;
    Ok(ok())
}

#[tauri::command]
pub fn download_get_queue() -> CmdResult<Value> {
    Ok(json!([]))
}

#[tauri::command]
pub fn download_clear_completed() -> CmdResult<Value> {
    Ok(ok())
}

#[tauri::command]
pub fn download_search(query: Value) -> CmdResult<Value> {
    let _ = query;
    Ok(json!({ "success": false, "error": "Not implemented yet" }))
}

// ─── Settings ─────────────────────────────────────────────────────────────────

fn default_settings() -> Value {
    let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\User".into());
    json!({
        "downloadPath": format!("{profile}\\Music\\MusicDownloader"),
        "audioFormat": "mp3",
        "audioQuality": "best",
        "embedThumbnail": true,
        "embedMetadata": true,
        "maxConcurrentDownloads": 2,
        "ytdlpPath": "yt-dlp",
        "ffmpegPath": "ffmpeg",
        "theme": "system",
        "searchSource": "youtube",
        "autoUpdateYtdlp": false,
        "showNotifications": true,
        "minimizeToTray": false
    })
}

#[tauri::command]
pub fn settings_get_all() -> CmdResult<Value> {
    Ok(default_settings())
}

#[tauri::command]
pub fn settings_get(key: String) -> CmdResult<Value> {
    Ok(default_settings().get(&key).cloned().unwrap_or(Value::Null))
}

#[tauri::command]
pub fn settings_set(key: String, value: Value) -> CmdResult<Value> {
    let _ = (key, value);
    Ok(ok())
}

// ─── System ───────────────────────────────────────────────────────────────────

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

#[tauri::command]
pub fn system_get_default_download_path() -> String {
    default_settings()["downloadPath"].as_str().unwrap_or_default().to_string()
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
