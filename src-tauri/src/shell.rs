//! Window and system tray behavior (src/main/index.ts in the Electron build).

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme, WebviewWindow, WindowEvent};

use crate::db::{settings, Db};

/// Brings the main window back: from the tray, minimized, or behind other windows
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Paints the window with the app's background before the page draws,
/// so it doesn't flash white (Electron's backgroundColor)
pub fn set_background(window: &WebviewWindow) {
    let dark = window.theme().map(|t| t == Theme::Dark).unwrap_or(false);
    let color = if dark { Color(0x19, 0x17, 0x14, 0xff) } else { Color(0xF5, 0xF2, 0xEB, 0xff) };
    let _ = window.set_background_color(Some(color));
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show App", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &separator, &quit])?;

    let icon = tauri::image::Image::from_bytes(include_bytes!("../../resources/tray-icon.png"))?;
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Music Downloader")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// With "minimize to tray" on, closing the window hides it instead of quitting
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    let app = window.app_handle();
    let to_tray = app
        .try_state::<Db>()
        .and_then(|db| settings::get_setting(&db.conn(), "minimizeToTray").ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if to_tray {
        api.prevent_close();
        let _ = window.hide();
    }
}
