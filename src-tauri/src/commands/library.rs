use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use super::ok;
use crate::db::{playlists, songs, Db};
use crate::error::Result;
use crate::models::{Album, Artist, LibraryFilters, LibrarySort, Song, SongUpdates};

#[tauri::command(async)]
pub fn library_get_songs(
    db: State<'_, Db>,
    filters: Option<LibraryFilters>,
    sort: Option<LibrarySort>,
) -> Result<Vec<Song>> {
    songs::get_all_songs(&db.conn(), filters.as_ref(), sort.as_ref())
}

#[tauri::command(async)]
pub fn library_get_artists(db: State<'_, Db>) -> Result<Vec<Artist>> {
    songs::get_all_artists(&db.conn())
}

#[tauri::command(async)]
pub fn library_get_albums(db: State<'_, Db>) -> Result<Vec<Album>> {
    songs::get_all_albums(&db.conn())
}

#[tauri::command(async)]
pub fn library_search(db: State<'_, Db>, query: String) -> Result<Vec<Song>> {
    songs::search_songs(&db.conn(), &query)
}

#[tauri::command(async)]
pub fn library_get_song(db: State<'_, Db>, id: String) -> Result<Option<Song>> {
    songs::get_song_by_id(&db.conn(), &id)
}

#[tauri::command(async)]
pub fn library_update_song(
    db: State<'_, Db>,
    id: String,
    updates: SongUpdates,
) -> Result<Option<Song>> {
    let conn = db.conn();
    songs::update_song(&conn, &id, &updates)?;
    songs::get_song_by_id(&conn, &id)
}

#[tauri::command(async)]
pub fn library_delete_song(
    db: State<'_, Db>,
    id: String,
    delete_file: Option<bool>,
) -> Result<Value> {
    let conn = db.conn();
    if delete_file.unwrap_or(false) {
        if let Some(song) = songs::get_song_by_id(&conn, &id)? {
            let path = std::path::Path::new(&song.file_path);
            if !song.file_path.is_empty() && path.exists() {
                std::fs::remove_file(path)?;
            }
        }
    }
    songs::delete_song(&conn, &id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn library_delete_artist(db: State<'_, Db>, id: String) -> Result<Value> {
    songs::delete_artist(&db.conn(), &id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn library_delete_album(db: State<'_, Db>, id: String) -> Result<Value> {
    songs::delete_album(&db.conn(), &id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn library_cleanup(db: State<'_, Db>) -> Result<Value> {
    songs::cleanup_library(&db.conn())?;
    Ok(ok())
}

/// Flips the favorite flag, keeps "Liked Songs" in sync and broadcasts the change
#[tauri::command(async)]
pub fn library_toggle_favorite(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
) -> Result<Option<Song>> {
    let conn = db.conn();
    let Some(song) = songs::get_song_by_id(&conn, &id)? else {
        return Ok(None);
    };

    let favorite = !song.is_favorite;
    songs::set_favorite(&conn, &id, favorite)?;
    if favorite {
        playlists::add_song_to_playlist(&conn, playlists::LIKED_SONGS, &id)?;
    } else {
        playlists::remove_song_from_playlist(&conn, playlists::LIKED_SONGS, &id)?;
    }

    let updated = songs::get_song_by_id(&conn, &id)?;
    if let Some(updated) = &updated {
        let _ = app.emit("library:song-updated", updated);
    }
    Ok(updated)
}

#[tauri::command(async)]
pub fn library_increment_play_count(db: State<'_, Db>, id: String) -> Result<()> {
    songs::increment_play_count(&db.conn(), &id)
}

#[tauri::command(async)]
pub fn library_get_recently_played(db: State<'_, Db>, limit: Option<i64>) -> Result<Vec<Song>> {
    songs::get_recently_played(&db.conn(), limit)
}

#[tauri::command(async)]
pub fn library_get_most_played(db: State<'_, Db>, limit: Option<i64>) -> Result<Vec<Song>> {
    songs::get_most_played(&db.conn(), limit)
}
