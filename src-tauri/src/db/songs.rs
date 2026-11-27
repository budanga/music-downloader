//! Port of SongRepository.ts: songs, artists and albums.

use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use std::path::Path;

use super::{new_id, now_ms};
use crate::error::Result;
use crate::models::{Album, Artist, LibraryFilters, LibrarySort, Song, SongUpdates};

pub const SONG_SELECT: &str = "
  SELECT s.*,
         ar.name  AS artist_name,
         al.title AS album_title
  FROM songs s
  LEFT JOIN artists ar ON ar.id = s.artist_id
  LEFT JOIN albums  al ON al.id = s.album_id
";

/// Maps a row of `s.*` plus `artist_name` and `album_title`
pub fn row_to_song(r: &Row) -> rusqlite::Result<Song> {
    Ok(Song {
        id: r.get("id")?,
        yt_id: r.get("yt_id")?,
        title: r.get("title")?,
        artist_id: r.get("artist_id")?,
        artist_name: r.get("artist_name")?,
        album_id: r.get("album_id")?,
        album_title: r.get("album_title")?,
        duration: r.get::<_, Option<f64>>("duration")?.unwrap_or(0.0),
        file_path: r.get("file_path")?,
        thumbnail: r.get("thumbnail")?,
        track_number: r.get("track_number")?,
        genre: r.get("genre")?,
        year: r.get("year")?,
        bitrate: r.get("bitrate")?,
        format: r.get::<_, Option<String>>("format")?.unwrap_or_else(|| "mp3".into()),
        file_size: r.get("file_size")?,
        play_count: r.get::<_, Option<i64>>("play_count")?.unwrap_or(0),
        is_favorite: r.get::<_, Option<i64>>("is_favorite")? == Some(1),
        date_added: r.get("date_added")?,
        last_played: r.get("last_played")?,
    })
}

fn query_songs<P: rusqlite::Params>(conn: &Connection, sql: &str, params: P) -> Result<Vec<Song>> {
    let mut stmt = conn.prepare(sql)?;
    let songs = stmt.query_map(params, row_to_song)?.collect::<rusqlite::Result<_>>()?;
    Ok(songs)
}

// ─── Artists ──────────────────────────────────────────────────────────────────

#[allow(dead_code)] // used by the download manager (phase 4)
pub fn upsert_artist(conn: &Connection, name: &str, image: Option<&str>) -> Result<String> {
    let existing: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT id, image FROM artists WHERE name = ? COLLATE NOCASE",
            [name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    if let Some((id, current_image)) = existing {
        if let Some(image) = image.filter(|i| !i.is_empty()) {
            if current_image.as_deref().unwrap_or("").is_empty() {
                conn.execute("UPDATE artists SET image = ? WHERE id = ?", [image, &id])?;
            }
        }
        return Ok(id);
    }

    let id = new_id();
    conn.execute(
        "INSERT INTO artists (id, name, image) VALUES (?, ?, ?)",
        params![id, name, image],
    )?;
    Ok(id)
}

pub fn get_all_artists(conn: &Connection) -> Result<Vec<Artist>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.image, COUNT(s.id) as song_count
         FROM artists a
         LEFT JOIN songs s ON s.artist_id = a.id
         GROUP BY a.id
         ORDER BY a.name COLLATE NOCASE",
    )?;
    let artists = stmt
        .query_map([], |r| {
            Ok(Artist { id: r.get(0)?, name: r.get(1)?, image: r.get(2)?, song_count: r.get(3)? })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(artists)
}

pub fn delete_artist(conn: &Connection, id: &str) -> Result<()> {
    let filters = LibraryFilters { artist_id: Some(id.into()), ..Default::default() };
    for song in get_all_songs(conn, Some(&filters), None)? {
        delete_song(conn, &song.id)?;
    }
    conn.execute("DELETE FROM artists WHERE id = ?", [id])?;
    Ok(())
}

// ─── Albums ───────────────────────────────────────────────────────────────────

#[allow(dead_code)] // used by the download manager (phase 4)
pub fn upsert_album(
    conn: &Connection,
    title: &str,
    artist_id: Option<&str>,
    year: Option<i64>,
    thumbnail: Option<&str>,
) -> Result<String> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM albums WHERE title = ? COLLATE NOCASE AND (artist_id = ? OR (artist_id IS NULL AND ? IS NULL)) LIMIT 1",
            params![title, artist_id, artist_id],
            |r| r.get(0),
        )
        .optional()?;

    if let Some(id) = existing {
        if let Some(thumbnail) = thumbnail.filter(|t| !t.is_empty()) {
            conn.execute(
                "UPDATE albums SET thumbnail = ? WHERE id = ? AND thumbnail IS NULL",
                [thumbnail, &id],
            )?;
        }
        return Ok(id);
    }

    let id = new_id();
    conn.execute(
        "INSERT INTO albums (id, title, artist_id, year, thumbnail) VALUES (?, ?, ?, ?, ?)",
        params![id, title, artist_id, year, thumbnail],
    )?;
    Ok(id)
}

pub fn get_all_albums(conn: &Connection) -> Result<Vec<Album>> {
    let mut stmt = conn.prepare(
        "SELECT al.id, al.title, al.artist_id, ar.name as artist_name, al.year, al.thumbnail, COUNT(s.id) as song_count
         FROM albums al
         LEFT JOIN artists ar ON ar.id = al.artist_id
         LEFT JOIN songs s ON s.album_id = al.id
         GROUP BY al.id
         ORDER BY al.title COLLATE NOCASE",
    )?;
    let albums = stmt
        .query_map([], |r| {
            Ok(Album {
                id: r.get(0)?,
                title: r.get(1)?,
                artist_id: r.get(2)?,
                artist_name: r.get(3)?,
                year: r.get(4)?,
                thumbnail: r.get(5)?,
                song_count: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(albums)
}

pub fn delete_album(conn: &Connection, id: &str) -> Result<()> {
    let filters = LibraryFilters { album_id: Some(id.into()), ..Default::default() };
    for song in get_all_songs(conn, Some(&filters), None)? {
        delete_song(conn, &song.id)?;
    }
    conn.execute("DELETE FROM albums WHERE id = ?", [id])?;
    Ok(())
}

/// Removes albums and artists left without songs
pub fn cleanup_library(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM albums
         WHERE id NOT IN (SELECT DISTINCT album_id FROM songs WHERE album_id IS NOT NULL);

         DELETE FROM artists
         WHERE id NOT IN (SELECT DISTINCT artist_id FROM songs WHERE artist_id IS NOT NULL)
           AND id NOT IN (SELECT DISTINCT artist_id FROM albums WHERE artist_id IS NOT NULL);",
    )?;
    Ok(())
}

// ─── Songs ────────────────────────────────────────────────────────────────────

/// A song about to be added (insertSong's argument)
#[allow(dead_code)] // used by the download manager (phase 4)
pub struct NewSong {
    pub yt_id: Option<String>,
    pub title: String,
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    pub duration: f64,
    pub file_path: String,
    pub thumbnail: Option<String>,
    pub track_number: Option<i64>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub bitrate: Option<f64>,
    pub format: String,
    pub file_size: Option<i64>,
}

/// Inserts the song (ignored when its yt_id already exists) and returns the stored row
#[allow(dead_code)] // used by the download manager (phase 4)
pub fn insert_song(conn: &Connection, data: &NewSong) -> Result<Option<Song>> {
    let id = new_id();
    conn.execute(
        "INSERT OR IGNORE INTO songs
         (id, yt_id, title, artist_id, album_id, duration, file_path, thumbnail,
          track_number, genre, year, bitrate, format, file_size, play_count, is_favorite, date_added)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, 0, ?)",
        params![
            id,
            data.yt_id,
            data.title,
            data.artist_id,
            data.album_id,
            data.duration,
            data.file_path,
            data.thumbnail,
            data.track_number,
            data.genre,
            data.year,
            data.bitrate,
            data.format,
            data.file_size,
            now_ms()
        ],
    )?;
    get_song_by_id(conn, &id)
}

pub fn get_song_by_id(conn: &Connection, id: &str) -> Result<Option<Song>> {
    Ok(query_songs(conn, &format!("{SONG_SELECT} WHERE s.id = ?"), [id])?.into_iter().next())
}

#[allow(dead_code)] // used by the download manager (phase 4)
pub fn get_song_by_yt_id(conn: &Connection, yt_id: &str) -> Result<Option<Song>> {
    Ok(query_songs(conn, &format!("{SONG_SELECT} WHERE s.yt_id = ?"), [yt_id])?.into_iter().next())
}

pub fn update_song(conn: &Connection, id: &str, updates: &SongUpdates) -> Result<()> {
    let mut fields: Vec<&str> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    use rusqlite::types::Value as V;
    let text = |v: &Option<String>| v.clone().map(V::Text).unwrap_or(V::Null);
    let int = |v: &Option<i64>| v.map(V::Integer).unwrap_or(V::Null);

    if let Some(v) = &updates.title {
        fields.push("title = ?");
        values.push(text(v));
    }
    if let Some(v) = &updates.genre {
        fields.push("genre = ?");
        values.push(text(v));
    }
    if let Some(v) = &updates.year {
        fields.push("year = ?");
        values.push(int(v));
    }
    if let Some(v) = &updates.track_number {
        fields.push("track_number = ?");
        values.push(int(v));
    }
    if let Some(v) = &updates.thumbnail {
        fields.push("thumbnail = ?");
        values.push(text(v));
    }
    if let Some(v) = &updates.is_favorite {
        fields.push("is_favorite = ?");
        values.push(V::Integer(if v.unwrap_or(false) { 1 } else { 0 }));
    }

    if fields.is_empty() {
        return Ok(());
    }
    values.push(V::Text(id.into()));
    conn.execute(
        &format!("UPDATE songs SET {} WHERE id = ?", fields.join(", ")),
        params_from_iter(values),
    )?;
    Ok(())
}

pub fn set_favorite(conn: &Connection, id: &str, favorite: bool) -> Result<()> {
    conn.execute("UPDATE songs SET is_favorite = ? WHERE id = ?", params![favorite as i64, id])?;
    Ok(())
}

/// Deletes the song row, the album and artist it leaves empty, and the
/// album/artist folders it leaves empty on disk. The audio file itself is the caller's.
pub fn delete_song(conn: &Connection, id: &str) -> Result<()> {
    let Some(song) = get_song_by_id(conn, id)? else {
        return Ok(());
    };

    conn.execute("DELETE FROM songs WHERE id = ?", [id])?;

    let count = |sql: &str, key: &str| -> Result<i64> {
        Ok(conn.query_row(sql, [key], |r| r.get(0))?)
    };
    if let Some(album_id) = &song.album_id {
        if count("SELECT COUNT(*) FROM songs WHERE album_id = ?", album_id)? == 0 {
            conn.execute("DELETE FROM albums WHERE id = ?", [album_id])?;
        }
    }
    if let Some(artist_id) = &song.artist_id {
        if count("SELECT COUNT(*) FROM songs WHERE artist_id = ?", artist_id)? == 0 {
            conn.execute("DELETE FROM artists WHERE id = ?", [artist_id])?;
        }
    }

    if !song.file_path.is_empty() {
        remove_empty_folders(Path::new(&song.file_path));
    }
    Ok(())
}

/// Removes the file's album folder if empty, then its artist folder if also empty
fn remove_empty_folders(file_path: &Path) {
    let is_empty = |dir: &Path| {
        std::fs::read_dir(dir).map(|mut entries| entries.next().is_none()).unwrap_or(false)
    };
    let Some(album_dir) = file_path.parent() else { return };
    if is_empty(album_dir) && std::fs::remove_dir(album_dir).is_ok() {
        if let Some(artist_dir) = album_dir.parent() {
            if is_empty(artist_dir) {
                let _ = std::fs::remove_dir(artist_dir);
            }
        }
    }
}

pub fn increment_play_count(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "UPDATE songs SET play_count = play_count + 1, last_played = ? WHERE id = ?",
        params![now_ms(), id],
    )?;
    Ok(())
}

pub fn get_all_songs(
    conn: &Connection,
    filters: Option<&LibraryFilters>,
    sort: Option<&LibrarySort>,
) -> Result<Vec<Song>> {
    let mut clauses: Vec<&str> = Vec::new();
    let mut params: Vec<&str> = Vec::new();

    if let Some(f) = filters {
        if let Some(v) = f.artist_id.as_deref().filter(|v| !v.is_empty()) {
            clauses.push("s.artist_id = ?");
            params.push(v);
        }
        if let Some(v) = f.album_id.as_deref().filter(|v| !v.is_empty()) {
            clauses.push("s.album_id = ?");
            params.push(v);
        }
        if let Some(v) = f.genre.as_deref().filter(|v| !v.is_empty()) {
            clauses.push("s.genre = ? COLLATE NOCASE");
            params.push(v);
        }
        if f.is_favorite == Some(true) {
            clauses.push("s.is_favorite = 1");
        }
    }

    let where_clause =
        if clauses.is_empty() { String::new() } else { format!("WHERE {}", clauses.join(" AND ")) };

    let sort_field = match sort.and_then(|s| s.field.as_deref()).unwrap_or("dateAdded") {
        "title" => "s.title COLLATE NOCASE",
        "artist" => "ar.name COLLATE NOCASE",
        "album" => "al.title COLLATE NOCASE",
        "duration" => "s.duration",
        "playCount" => "s.play_count",
        "year" => "s.year",
        _ => "s.date_added",
    };
    let sort_order = if sort.and_then(|s| s.order.as_deref()) == Some("asc") { "ASC" } else { "DESC" };

    query_songs(
        conn,
        &format!("{SONG_SELECT} {where_clause} ORDER BY {sort_field} {sort_order}"),
        params_from_iter(params),
    )
}

pub fn get_recently_played(conn: &Connection, limit: Option<i64>) -> Result<Vec<Song>> {
    query_songs(
        conn,
        &format!("{SONG_SELECT} WHERE s.last_played IS NOT NULL ORDER BY s.last_played DESC LIMIT ?"),
        [limit.unwrap_or(20)],
    )
}

pub fn get_most_played(conn: &Connection, limit: Option<i64>) -> Result<Vec<Song>> {
    query_songs(
        conn,
        &format!("{SONG_SELECT} WHERE s.play_count > 0 ORDER BY s.play_count DESC LIMIT ?"),
        [limit.unwrap_or(20)],
    )
}

/// Title, artist, album or genre containing the query (max 300). The Electron build
/// tried an FTS5 table first, but it always failed and fell back to this same query.
pub fn search_songs(conn: &Connection, query: &str) -> Result<Vec<Song>> {
    let clean: String = query.trim().chars().filter(|c| *c != '"').collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let like = format!("%{clean}%");
    query_songs(
        conn,
        &format!(
            "{SONG_SELECT}
             WHERE s.title LIKE ? OR ar.name LIKE ? OR al.title LIKE ? OR s.genre LIKE ?
             LIMIT 300"
        ),
        [&like, &like, &like, &like],
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::db::Db;

    pub fn sample(conn: &Connection, title: &str, artist: &str, album: &str) -> Song {
        let artist_id = upsert_artist(conn, artist, None).unwrap();
        let album_id = upsert_album(conn, album, Some(&artist_id), Some(2020), None).unwrap();
        insert_song(
            conn,
            &NewSong {
                yt_id: Some(format!("yt-{title}")),
                title: title.into(),
                artist_id: Some(artist_id),
                album_id: Some(album_id),
                duration: 200.0,
                file_path: format!("Z:\\nonexistent\\{artist}\\{album}\\{title}.mp3"),
                thumbnail: None,
                track_number: Some(1),
                genre: Some("Rock".into()),
                year: Some(2020),
                bitrate: None,
                format: "mp3".into(),
                file_size: Some(1000),
            },
        )
        .unwrap()
        .unwrap()
    }

    #[test]
    fn insert_and_read_back() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let song = sample(&conn, "One", "Metallica", "Justice");
        assert_eq!(song.artist_name.as_deref(), Some("Metallica"));
        assert_eq!(song.album_title.as_deref(), Some("Justice"));
        assert_eq!(song.play_count, 0);
        assert!(!song.is_favorite);
        assert_eq!(get_song_by_yt_id(&conn, "yt-One").unwrap().unwrap().id, song.id);
    }

    #[test]
    fn duplicate_yt_id_is_ignored() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        sample(&conn, "One", "Metallica", "Justice");
        let artist_id = upsert_artist(&conn, "metallica", None).unwrap();
        let again = insert_song(
            &conn,
            &NewSong {
                yt_id: Some("yt-One".into()),
                title: "Dup".into(),
                artist_id: Some(artist_id),
                album_id: None,
                duration: 1.0,
                file_path: "x".into(),
                thumbnail: None,
                track_number: None,
                genre: None,
                year: None,
                bitrate: None,
                format: "mp3".into(),
                file_size: None,
            },
        )
        .unwrap();
        assert!(again.is_none());
        assert_eq!(get_all_artists(&conn).unwrap().len(), 1, "artist matched case-insensitively");
    }

    #[test]
    fn filters_and_sorting() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let b = sample(&conn, "Bravo", "Artist B", "Album B");
        let a = sample(&conn, "alpha", "Artist A", "Album A");
        set_favorite(&conn, &a.id, true).unwrap();

        let by_title = get_all_songs(
            &conn,
            None,
            Some(&LibrarySort { field: Some("title".into()), order: Some("asc".into()) }),
        )
        .unwrap();
        assert_eq!(by_title.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["alpha", "Bravo"]);

        let favs = get_all_songs(
            &conn,
            Some(&LibraryFilters { is_favorite: Some(true), ..Default::default() }),
            None,
        )
        .unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, a.id);

        let of_b = get_all_songs(
            &conn,
            Some(&LibraryFilters { artist_id: b.artist_id.clone(), ..Default::default() }),
            None,
        )
        .unwrap();
        assert_eq!(of_b.len(), 1);
        assert_eq!(of_b[0].id, b.id);
    }

    #[test]
    fn update_only_given_fields() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let s = sample(&conn, "One", "Metallica", "Justice");
        let updates: SongUpdates =
            serde_json::from_value(serde_json::json!({ "title": "Uno", "genre": null })).unwrap();
        update_song(&conn, &s.id, &updates).unwrap();
        let s2 = get_song_by_id(&conn, &s.id).unwrap().unwrap();
        assert_eq!(s2.title, "Uno");
        assert_eq!(s2.genre, None, "explicit null clears");
        assert_eq!(s2.year, Some(2020), "missing field untouched");
    }

    #[test]
    fn delete_song_removes_orphans() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let one = sample(&conn, "One", "Metallica", "Justice");
        let two = sample(&conn, "Two", "Metallica", "Justice");
        delete_song(&conn, &one.id).unwrap();
        assert_eq!(get_all_albums(&conn).unwrap().len(), 1, "album still has a song");
        delete_song(&conn, &two.id).unwrap();
        assert!(get_all_albums(&conn).unwrap().is_empty());
        assert!(get_all_artists(&conn).unwrap().is_empty());
    }

    #[test]
    fn delete_artist_and_album_take_their_songs() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let a = sample(&conn, "One", "Metallica", "Justice");
        sample(&conn, "Other", "Slayer", "Reign");
        delete_artist(&conn, a.artist_id.as_deref().unwrap()).unwrap();
        let left = get_all_songs(&conn, None, None).unwrap();
        assert_eq!(left.len(), 1);
        delete_album(&conn, left[0].album_id.as_deref().unwrap()).unwrap();
        assert!(get_all_songs(&conn, None, None).unwrap().is_empty());
    }

    #[test]
    fn play_counts() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let a = sample(&conn, "One", "Metallica", "Justice");
        sample(&conn, "Two", "Metallica", "Justice");
        increment_play_count(&conn, &a.id).unwrap();
        increment_play_count(&conn, &a.id).unwrap();
        let most = get_most_played(&conn, None).unwrap();
        assert_eq!(most.len(), 1);
        assert_eq!(most[0].play_count, 2);
        assert_eq!(get_recently_played(&conn, Some(5)).unwrap()[0].id, a.id);
    }

    #[test]
    fn search_matches_title_artist_album_genre() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        sample(&conn, "Enter Sandman", "Metallica", "Black");
        sample(&conn, "Raining Blood", "Slayer", "Reign");
        assert_eq!(search_songs(&conn, "sand").unwrap().len(), 1);
        assert_eq!(search_songs(&conn, "slay").unwrap().len(), 1);
        assert_eq!(search_songs(&conn, "rock").unwrap().len(), 2);
        assert_eq!(search_songs(&conn, " \"\" ").unwrap().len(), 0);
    }

    #[test]
    fn cleanup_removes_empty_albums_and_artists() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let artist = upsert_artist(&conn, "Nobody", None).unwrap();
        upsert_album(&conn, "Empty", Some(&artist), None, None).unwrap();
        sample(&conn, "One", "Metallica", "Justice");
        cleanup_library(&conn).unwrap();
        assert_eq!(get_all_albums(&conn).unwrap().len(), 1);
        assert_eq!(get_all_artists(&conn).unwrap().len(), 1);
    }
}
