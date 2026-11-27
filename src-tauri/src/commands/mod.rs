//! Commands invoked by the renderer through `window.api` (src/renderer/src/api.ts).
//! Each one mirrors an Electron IPC handler from src/main/ipc/handlers.ts and returns
//! the same JSON. DB commands run off the main thread (`async`) so a query never
//! blocks the window.

pub mod downloads;
pub mod library;
pub mod playlists;
pub mod settings;
pub mod system;

use serde_json::{json, Value};

/// `{ success: true }`, the usual reply of mutating handlers
pub fn ok() -> Value {
    json!({ "success": true })
}
