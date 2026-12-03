//! Window and system tray behavior (src/main/index.ts in the Electron build).

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme, WebviewWindow, WindowEvent};

use crate::db::{settings, Db};

/// Out of sight (in the tray or minimized) the page stops rendering and WebView2 is asked
/// to give memory back; in view again, both are undone. Hiding the window alone doesn't tell
/// WebView2, so the page would keep animating (and growing) in the tray.
pub fn set_page_visible(window: &WebviewWindow, visible: bool) {
    if PAGE_VISIBLE.swap(visible, Ordering::SeqCst) == visible {
        return;
    }
    #[cfg(windows)]
    let _ = window.with_webview(move |webview| unsafe {
        let _ = webview.controller().SetIsVisible(visible);
    });
    set_memory_target(window, visible);
}

/// Whether the page is in view (not in the tray, not minimized)
static PAGE_VISIBLE: AtomicBool = AtomicBool::new(true);

/// Low asks WebView2 to give memory back (it does so only while the page is hidden)
fn set_memory_target(window: &WebviewWindow, normal: bool) {
    #[cfg(windows)]
    let _ = window.with_webview(move |webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;

        let level = if normal {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        };
        let core = webview.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>());
        if let Ok(core) = core {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
}

/// Brings the main window back: from the tray, minimized, or behind other windows
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        set_page_visible(&window, true);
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

pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    let Some(webview) = app.get_webview_window(window.label()) else { return };
    match event {
        // With "minimize to tray" on, closing the window hides it instead of quitting
        WindowEvent::CloseRequested { api, .. } => {
            let to_tray = app
                .try_state::<Db>()
                .and_then(|db| settings::get_setting(&db.conn(), "minimizeToTray").ok())
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if to_tray {
                api.prevent_close();
                set_page_visible(&webview, false);
                let _ = window.hide();
            }
        }
        // Minimizing and restoring both arrive as resizes
        WindowEvent::Resized(_) => {
            set_page_visible(&webview, !window.is_minimized().unwrap_or(false));
        }
        _ => {}
    }
}
