use serde_json::{json, Value};
use tauri::State;

use super::ok;
use crate::db::{settings, Db};
use crate::downloader::types::{DownloadItem, DownloadRequest};
use crate::downloader::url::is_valid_youtube_url;
use crate::downloader::{search, DownloadManager};

#[tauri::command(async)]
pub fn download_start(manager: State<'_, DownloadManager>, request: DownloadRequest) -> Value {
    // Validated here too, not only in the renderer
    let url = request.url.unwrap_or_default();
    if url.is_empty() || !is_valid_youtube_url(&url) {
        return json!({ "success": false, "error": "Invalid YouTube URL" });
    }
    let ids = manager.enqueue(&url, request.playlist_id);
    json!({ "success": true, "ids": ids })
}

#[tauri::command(async)]
pub fn download_pause(manager: State<'_, DownloadManager>, id: Option<String>) -> Value {
    match id {
        Some(id) => manager.pause(&id),
        None => manager.pause_all(),
    }
    ok()
}

#[tauri::command(async)]
pub fn download_resume(manager: State<'_, DownloadManager>, id: Option<String>) -> Value {
    match id {
        Some(id) => manager.resume(&id),
        None => manager.resume_all(),
    }
    ok()
}

#[tauri::command(async)]
pub fn download_cancel(manager: State<'_, DownloadManager>, id: String) -> Value {
    manager.cancel(&id);
    ok()
}

#[tauri::command(async)]
pub fn download_retry(manager: State<'_, DownloadManager>, id: String) -> Value {
    manager.retry(&id);
    ok()
}

#[tauri::command(async)]
pub fn download_get_queue(manager: State<'_, DownloadManager>) -> Vec<DownloadItem> {
    manager.get_queue()
}

#[tauri::command(async)]
pub fn download_clear_completed(manager: State<'_, DownloadManager>) -> Value {
    manager.clear_completed();
    ok()
}

#[tauri::command(async)]
pub fn download_search(db: State<'_, Db>, query: Value) -> Value {
    let query = match query.as_str() {
        Some(q) if !q.trim().is_empty() && q.chars().count() <= 200 => q.trim().to_string(),
        _ => return json!({ "success": false, "error": "Invalid search" }),
    };
    let s = match settings::get_all_settings(&db.conn()) {
        Ok(s) => s,
        Err(e) => return json!({ "success": false, "error": e.0 }),
    };
    let source = s.get("searchSource").and_then(Value::as_str).unwrap_or("youtube");
    let ytdlp_path = s.get("ytdlpPath").and_then(Value::as_str).unwrap_or("yt-dlp");
    match search::search(&query, source, ytdlp_path) {
        Ok(results) => json!({ "success": true, "results": results }),
        Err(e) => {
            eprintln!("Search failed: {e}");
            json!({ "success": false, "error": e.0 })
        }
    }
}
