mod commands;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Show the window once the page has loaded, like Electron's ready-to-show
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                if let Some(window) = webview.app_handle().get_webview_window("main") {
                    let _ = window.show();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            // Library
            commands::library_get_songs,
            commands::library_get_artists,
            commands::library_get_albums,
            commands::library_search,
            commands::library_get_song,
            commands::library_update_song,
            commands::library_delete_song,
            commands::library_delete_artist,
            commands::library_delete_album,
            commands::library_cleanup,
            commands::library_toggle_favorite,
            commands::library_increment_play_count,
            commands::library_get_recently_played,
            commands::library_get_most_played,
            // Playlists
            commands::playlist_list,
            commands::playlist_get,
            commands::playlist_create,
            commands::playlist_update,
            commands::playlist_delete,
            commands::playlist_get_songs,
            commands::playlist_add_song,
            commands::playlist_remove_song,
            commands::playlist_reorder,
            // Downloads
            commands::download_start,
            commands::download_pause,
            commands::download_resume,
            commands::download_cancel,
            commands::download_retry,
            commands::download_get_queue,
            commands::download_clear_completed,
            commands::download_search,
            // Settings
            commands::settings_get_all,
            commands::settings_get,
            commands::settings_set,
            // System
            commands::system_open_file,
            commands::system_show_in_folder,
            commands::system_choose_directory,
            commands::system_choose_file,
            commands::system_check_ytdlp,
            commands::system_update_ytdlp,
            commands::system_get_default_download_path,
            commands::system_minimize_window,
            commands::system_maximize_window,
            commands::system_close_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
