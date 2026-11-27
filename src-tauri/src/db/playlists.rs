//! Port of PlaylistRepository.ts.

use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};

use super::songs::row_to_song;
use super::{new_id, now_ms};
use crate::error::Result;
use crate::models::{Playlist, PlaylistSong, PlaylistUpdates};

/// The built-in "Liked Songs" playlist, kept in sync with favorites
pub const LIKED_SONGS: &str = "liked-songs";

fn row_to_playlist(r: &Row) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: r.get("id")?,
        name: r.get("name")?,
        description: r.get("description")?,
        thumbnail: r.get("thumbnail")?,
        yt_id: r.get("yt_id")?,
        song_count: r.get("song_count")?,
        date_created: r.get("date_created")?,
        date_modified: r.get("date_modified")?,
    })
}

pub fn create_playlist(
    conn: &Connection,
    name: &str,
    description: Option<&str>,
    thumbnail: Option<&str>,
    yt_id: Option<&str>,
) -> Result<Playlist> {
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO playlists (id, name, description, thumbnail, yt_id, date_created, date_modified)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        params![id, name, description, thumbnail, yt_id, now, now],
    )?;
    get_playlist_by_id(conn, &id)?.ok_or_else(|| crate::error::Error::msg("Playlist not found"))
}

pub fn get_all_playlists(conn: &Connection) -> Result<Vec<Playlist>> {
    let mut stmt = conn.prepare(
        "SELECT p.*, COUNT(ps.song_id) as song_count
         FROM playlists p
         LEFT JOIN playlist_songs ps ON ps.playlist_id = p.id
         GROUP BY p.id
         ORDER BY p.date_modified DESC",
    )?;
    let playlists = stmt.query_map([], row_to_playlist)?.collect::<rusqlite::Result<_>>()?;
    Ok(playlists)
}

pub fn get_playlist_by_id(conn: &Connection, id: &str) -> Result<Option<Playlist>> {
    Ok(conn
        .query_row(
            "SELECT p.*, COUNT(ps.song_id) as song_count
             FROM playlists p
             LEFT JOIN playlist_songs ps ON ps.playlist_id = p.id
             WHERE p.id = ?
             GROUP BY p.id",
            [id],
            row_to_playlist,
        )
        .optional()?)
}

pub fn update_playlist(conn: &Connection, id: &str, updates: &PlaylistUpdates) -> Result<()> {
    use rusqlite::types::Value as V;
    let text = |v: &Option<String>| v.clone().map(V::Text).unwrap_or(V::Null);
    let mut fields = vec!["date_modified = ?"];
    let mut values = vec![V::Integer(now_ms())];

    if let Some(v) = &updates.name {
        fields.push("name = ?");
        values.push(text(v));
    }
    if let Some(v) = &updates.description {
        fields.push("description = ?");
        values.push(text(v));
    }
    if let Some(v) = &updates.thumbnail {
        fields.push("thumbnail = ?");
        values.push(text(v));
    }

    values.push(V::Text(id.into()));
    conn.execute(
        &format!("UPDATE playlists SET {} WHERE id = ?", fields.join(", ")),
        params_from_iter(values),
    )?;
    Ok(())
}

/// Deletes the playlist; its playlist_songs rows go with it (ON DELETE CASCADE)
pub fn delete_playlist(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM playlists WHERE id = ?", [id])?;
    Ok(())
}

pub fn get_playlist_songs(conn: &Connection, playlist_id: &str) -> Result<Vec<PlaylistSong>> {
    let mut stmt = conn.prepare(
        "SELECT s.*,
                ar.name AS artist_name,
                al.title AS album_title,
                ps.position,
                ps.date_added AS playlist_date_added
         FROM playlist_songs ps
         JOIN songs s ON s.id = ps.song_id
         LEFT JOIN artists ar ON ar.id = s.artist_id
         LEFT JOIN albums  al ON al.id = s.album_id
         WHERE ps.playlist_id = ?
         ORDER BY ps.position ASC",
    )?;
    let songs = stmt
        .query_map([playlist_id], |r| {
            Ok(PlaylistSong {
                song: row_to_song(r)?,
                position: r.get("position")?,
                playlist_date_added: r.get("playlist_date_added")?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(songs)
}

/// Appends the song at the end (no-op if it is already there)
pub fn add_song_to_playlist(conn: &Connection, playlist_id: &str, song_id: &str) -> Result<()> {
    let max_pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) FROM playlist_songs WHERE playlist_id = ?",
        [playlist_id],
        |r| r.get(0),
    )?;
    let now = now_ms();
    conn.execute(
        "INSERT OR IGNORE INTO playlist_songs (playlist_id, song_id, position, date_added)
         VALUES (?, ?, ?, ?)",
        params![playlist_id, song_id, max_pos + 1, now],
    )?;
    conn.execute("UPDATE playlists SET date_modified = ? WHERE id = ?", params![now, playlist_id])?;
    Ok(())
}

pub fn remove_song_from_playlist(conn: &Connection, playlist_id: &str, song_id: &str) -> Result<()> {
    let removed: Option<i64> = conn
        .query_row(
            "SELECT position FROM playlist_songs WHERE playlist_id = ? AND song_id = ?",
            [playlist_id, song_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(position) = removed else {
        return Ok(());
    };

    conn.execute(
        "DELETE FROM playlist_songs WHERE playlist_id = ? AND song_id = ?",
        [playlist_id, song_id],
    )?;
    // Close the gap left by the removed song
    conn.execute(
        "UPDATE playlist_songs SET position = position - 1 WHERE playlist_id = ? AND position > ?",
        params![playlist_id, position],
    )?;
    conn.execute(
        "UPDATE playlists SET date_modified = ? WHERE id = ?",
        params![now_ms(), playlist_id],
    )?;
    Ok(())
}

/// Moves a song to `new_index` (0-based place in the current order) and renumbers
/// every position 0..n-1, which also repairs gaps left by older data.
pub fn reorder_playlist_song(
    conn: &mut Connection,
    playlist_id: &str,
    song_id: &str,
    new_index: f64,
) -> Result<()> {
    let mut ids: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT song_id FROM playlist_songs WHERE playlist_id = ? ORDER BY position ASC",
        )?;
        let ids = stmt.query_map([playlist_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        ids
    };

    let Some(from) = ids.iter().position(|id| id == song_id) else {
        return Ok(());
    };
    let to = (new_index.floor().max(0.0) as usize).min(ids.len() - 1);
    if from == to {
        return Ok(());
    }
    let moved = ids.remove(from);
    ids.insert(to, moved);

    let tx = conn.transaction()?;
    {
        let mut set_pos = tx.prepare(
            "UPDATE playlist_songs SET position = ? WHERE playlist_id = ? AND song_id = ?",
        )?;
        for (i, id) in ids.iter().enumerate() {
            set_pos.execute(params![i as i64, playlist_id, id])?;
        }
    }
    tx.execute("UPDATE playlists SET date_modified = ? WHERE id = ?", params![now_ms(), playlist_id])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::songs::tests::sample;
    use crate::db::Db;

    fn order(conn: &Connection, playlist_id: &str) -> Vec<(String, i64)> {
        get_playlist_songs(conn, playlist_id)
            .unwrap()
            .into_iter()
            .map(|s| (s.song.title, s.position))
            .collect()
    }

    #[test]
    fn create_list_and_count() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let p = create_playlist(&conn, "Road trip", None, None, None).unwrap();
        assert_eq!(p.song_count, 0);
        let s = sample(&conn, "One", "Metallica", "Justice");
        add_song_to_playlist(&conn, &p.id, &s.id).unwrap();
        add_song_to_playlist(&conn, &p.id, &s.id).unwrap();
        assert_eq!(get_playlist_by_id(&conn, &p.id).unwrap().unwrap().song_count, 1, "no duplicates");
        let all = get_all_playlists(&conn).unwrap();
        assert_eq!(all.len(), 2, "Road trip plus Liked Songs");
        assert_eq!(all[0].id, p.id, "most recently modified first");
    }

    #[test]
    fn remove_closes_gaps_and_reorder_moves() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let p = create_playlist(&conn, "Mix", None, None, None).unwrap();
        for t in ["A", "B", "C", "D"] {
            let s = sample(&conn, t, "X", "Y");
            add_song_to_playlist(&conn, &p.id, &s.id).unwrap();
        }
        let b = get_playlist_songs(&conn, &p.id).unwrap()[1].song.id.clone();
        remove_song_from_playlist(&conn, &p.id, &b).unwrap();
        assert_eq!(order(&conn, &p.id), [("A".into(), 0), ("C".into(), 1), ("D".into(), 2)]);

        let d = get_playlist_songs(&conn, &p.id).unwrap()[2].song.id.clone();
        reorder_playlist_song(&mut conn, &p.id, &d, 0.0).unwrap();
        assert_eq!(order(&conn, &p.id), [("D".into(), 0), ("A".into(), 1), ("C".into(), 2)]);

        // Out-of-range index clamps to the end
        reorder_playlist_song(&mut conn, &p.id, &d, 99.0).unwrap();
        assert_eq!(order(&conn, &p.id), [("A".into(), 0), ("C".into(), 1), ("D".into(), 2)]);
    }

    #[test]
    fn update_and_delete() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let p = create_playlist(&conn, "Old", Some("desc"), None, None).unwrap();
        let s = sample(&conn, "One", "Metallica", "Justice");
        add_song_to_playlist(&conn, &p.id, &s.id).unwrap();
        let updates: PlaylistUpdates =
            serde_json::from_value(serde_json::json!({ "name": "New" })).unwrap();
        update_playlist(&conn, &p.id, &updates).unwrap();
        let p2 = get_playlist_by_id(&conn, &p.id).unwrap().unwrap();
        assert_eq!(p2.name, "New");
        assert_eq!(p2.description.as_deref(), Some("desc"));
        delete_playlist(&conn, &p.id).unwrap();
        assert!(get_playlist_by_id(&conn, &p.id).unwrap().is_none());
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_songs WHERE playlist_id = ?", [&p.id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0, "cascade removed the playlist's songs");
    }
}
