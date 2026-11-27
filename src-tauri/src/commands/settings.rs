use serde_json::{Map, Value};
use tauri::{AppHandle, Manager, State, Theme};

use super::ok;
use crate::db::{settings, Db};
use crate::error::{Error, Result};

/// Applies the theme setting to the window, which drives the renderer's
/// prefers-color-scheme (Electron's nativeTheme.themeSource)
pub fn apply_theme(app: &AppHandle, theme: &str) {
    let theme = match theme {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None, // follow the system
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_theme(theme);
    }
}

#[tauri::command(async)]
pub fn settings_get_all(db: State<'_, Db>) -> Result<Map<String, Value>> {
    settings::get_all_settings(&db.conn())
}

#[tauri::command(async)]
pub fn settings_get(db: State<'_, Db>, key: String) -> Result<Value> {
    settings::get_setting(&db.conn(), &key)
}

#[tauri::command(async)]
pub fn settings_set(app: AppHandle, db: State<'_, Db>, key: String, value: Value) -> Result<Value> {
    if key == "theme" {
        let theme = value.as_str().filter(|t| matches!(*t, "light" | "dark" | "system"));
        let Some(theme) = theme else {
            return Err(Error::msg("Invalid theme"));
        };
        apply_theme(&app, theme);
    }
    settings::set_setting(&db.conn(), &key, &value)?;
    Ok(ok())
}
