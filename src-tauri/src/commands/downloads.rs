//! Phase 1 stubs; the real download manager arrives in phase 4.

use serde_json::{json, Value};

use super::ok;

#[tauri::command]
pub fn download_start(request: Value) -> Value {
    let _ = request;
    json!({ "success": false, "error": "Not implemented yet" })
}

#[tauri::command]
pub fn download_pause(id: Option<String>) -> Value {
    let _ = id;
    ok()
}

#[tauri::command]
pub fn download_resume(id: Option<String>) -> Value {
    let _ = id;
    ok()
}

#[tauri::command]
pub fn download_cancel(id: String) -> Value {
    let _ = id;
    ok()
}

#[tauri::command]
pub fn download_retry(id: String) -> Value {
    let _ = id;
    ok()
}

#[tauri::command]
pub fn download_get_queue() -> Value {
    json!([])
}

#[tauri::command]
pub fn download_clear_completed() -> Value {
    ok()
}

#[tauri::command]
pub fn download_search(query: Value) -> Value {
    let _ = query;
    json!({ "success": false, "error": "Not implemented yet" })
}
