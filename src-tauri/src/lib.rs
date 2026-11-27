mod commands;
mod db;
mod downloader;
mod error;
mod models;
mod notify;
mod protocol;
mod shell;

use std::path::PathBuf;
use tauri::Manager;

use commands::{downloads, library, playlists, settings, system};

/// The Electron build's database (%APPDATA%\music-downloader), shared so no data moves.
/// MUSIC_DOWNLOADER_DB points the app at another file, e.g. a copy for testing.
fn database_path(app: &tauri::App) -> tauri::Result<PathBuf> {
    if let Some(path) = std::env::var_os("MUSIC_DOWNLOADER_DB") {
        return Ok(PathBuf::from(path));
    }
    Ok(app.path().config_dir()?.join("music-downloader").join("music-library.db"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must come first: a second launch just brings this window back
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| shell::show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(shell::on_window_event)
        // Local audio for the player; file reads happen off the main thread
        .register_asynchronous_uri_scheme_protocol("music", |_ctx, request, responder| {
            std::thread::spawn(move || responder.respond(protocol::handle(&request)));
        })
        .setup(|app| {
            let db = db::Db::open(&database_path(app)?)?;
            {
                let conn = db.conn();
                // Remove artists/albums left with no songs, as the Electron build does on start
                if let Err(e) = db::songs::cleanup_library(&conn) {
                    eprintln!("Failed to cleanup library: {e}");
                }
                let theme = db::settings::get_setting(&conn, "theme")?;
                settings::apply_theme(app.handle(), theme.as_str().unwrap_or("system"));
            }
            if let Some(window) = app.get_webview_window("main") {
                shell::set_background(&window);
            }
            app.manage(db);
            app.manage(notify::Notifier::default());
            app.manage(downloader::DownloadManager::new(app.handle().clone()));
            shell::create_tray(app.handle())?;
            Ok(())
        })
        // Show the window once the page has loaded, like Electron's ready-to-show
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                if let Some(window) = webview.app_handle().get_webview_window("main") {
                    let _ = window.show();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            library::library_get_songs,
            library::library_get_artists,
            library::library_get_albums,
            library::library_search,
            library::library_get_song,
            library::library_update_song,
            library::library_delete_song,
            library::library_delete_artist,
            library::library_delete_album,
            library::library_cleanup,
            library::library_toggle_favorite,
            library::library_increment_play_count,
            library::library_get_recently_played,
            library::library_get_most_played,
            playlists::playlist_list,
            playlists::playlist_get,
            playlists::playlist_create,
            playlists::playlist_update,
            playlists::playlist_delete,
            playlists::playlist_get_songs,
            playlists::playlist_add_song,
            playlists::playlist_remove_song,
            playlists::playlist_reorder,
            downloads::download_start,
            downloads::download_pause,
            downloads::download_resume,
            downloads::download_cancel,
            downloads::download_retry,
            downloads::download_get_queue,
            downloads::download_clear_completed,
            downloads::download_search,
            settings::settings_get_all,
            settings::settings_get,
            settings::settings_set,
            system::system_open_file,
            system::system_show_in_folder,
            system::system_choose_directory,
            system::system_check_ytdlp,
            system::system_update_ytdlp,
            system::system_get_default_download_path,
            system::system_minimize_window,
            system::system_maximize_window,
            system::system_close_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Kill every running yt-dlp process when the app quits
            if let tauri::RunEvent::Exit = event {
                if let Some(manager) = app.try_state::<downloader::DownloadManager>() {
                    manager.shutdown();
                }
            }
        });
}
