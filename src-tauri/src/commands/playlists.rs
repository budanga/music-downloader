use serde_json::Value;
use tauri::State;

use super::ok;
use crate::db::{playlists, Db};
use crate::error::{Error, Result};
use crate::models::{Playlist, PlaylistSong, PlaylistUpdates};

/// Largest accepted thumbnail data URL (~10 MB image once base64-encoded)
const MAX_THUMBNAIL_LEN: usize = 15 * 1024 * 1024;

#[tauri::command(async)]
pub fn playlist_list(db: State<'_, Db>) -> Result<Vec<Playlist>> {
    playlists::get_all_playlists(&db.conn())
}

#[tauri::command(async)]
pub fn playlist_get(db: State<'_, Db>, id: String) -> Result<Option<Playlist>> {
    playlists::get_playlist_by_id(&db.conn(), &id)
}

#[tauri::command(async)]
pub fn playlist_create(
    db: State<'_, Db>,
    name: Option<String>,
    description: Option<String>,
    thumbnail: Option<String>,
) -> Result<Playlist> {
    let name = name.as_deref().map(str::trim).unwrap_or("");
    if name.is_empty() {
        return Err(Error::msg("Playlist name is required"));
    }
    // An empty string counts as "no thumbnail", like the falsy check in the Electron handler
    let thumbnail = thumbnail.filter(|t| !t.is_empty());
    if let Some(t) = &thumbnail {
        if !t.starts_with("data:image/") || t.len() > MAX_THUMBNAIL_LEN {
            return Err(Error::msg("Invalid playlist thumbnail"));
        }
    }
    playlists::create_playlist(&db.conn(), name, description.as_deref(), thumbnail.as_deref(), None)
}

#[tauri::command(async)]
pub fn playlist_update(
    db: State<'_, Db>,
    id: String,
    updates: PlaylistUpdates,
) -> Result<Option<Playlist>> {
    let conn = db.conn();
    playlists::update_playlist(&conn, &id, &updates)?;
    playlists::get_playlist_by_id(&conn, &id)
}

#[tauri::command(async)]
pub fn playlist_delete(db: State<'_, Db>, id: String) -> Result<Value> {
    playlists::delete_playlist(&db.conn(), &id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn playlist_get_songs(db: State<'_, Db>, playlist_id: String) -> Result<Vec<PlaylistSong>> {
    playlists::get_playlist_songs(&db.conn(), &playlist_id)
}

#[tauri::command(async)]
pub fn playlist_add_song(db: State<'_, Db>, playlist_id: String, song_id: String) -> Result<Value> {
    playlists::add_song_to_playlist(&db.conn(), &playlist_id, &song_id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn playlist_remove_song(
    db: State<'_, Db>,
    playlist_id: String,
    song_id: String,
) -> Result<Value> {
    playlists::remove_song_from_playlist(&db.conn(), &playlist_id, &song_id)?;
    Ok(ok())
}

#[tauri::command(async)]
pub fn playlist_reorder(
    db: State<'_, Db>,
    playlist_id: String,
    song_id: String,
    new_index: f64,
) -> Result<Value> {
    playlists::reorder_playlist_song(&mut db.conn(), &playlist_id, &song_id, new_index)?;
    Ok(ok())
}
