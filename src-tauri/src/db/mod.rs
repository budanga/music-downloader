//! SQLite layer: the connection, its pragmas and the schema migrations.
//! The schema and the six migrations are those of the earlier Electron versions, so
//! existing libraries open as they are.

pub mod playlists;
pub mod settings;
pub mod songs;

use rusqlite::Connection;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::Result;

/// Shared connection, kept in Tauri state
pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA cache_size = -32000;",
        )?;
        run_migrations(&conn)?;
        Ok(Db(Mutex::new(conn)))
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection usable: recover it
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Current time as a unix timestamp in ms, like Date.now()
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ─── Migrations ────────────────────────────────────────────────────────────────

type Migration = fn(&Connection) -> Result<()>;

const MIGRATIONS: [Migration; 6] = [
    migration001_schema,
    migration002_indexes,
    migration003_playlist_ytid,
    migration004_downloads_persistence,
    migration005_fts,
    migration006_liked_songs,
];

fn run_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)")?;
    let current: usize = conn
        .query_row("SELECT version FROM schema_version LIMIT 1", [], |r| r.get::<_, i64>(0))
        .map(|v| v.max(0) as usize)
        .unwrap_or(0);

    for v in current..MIGRATIONS.len() {
        MIGRATIONS[v](conn)?;
        if v == 0 {
            conn.execute(
                "INSERT INTO schema_version (version) VALUES (?)",
                [MIGRATIONS.len() as i64],
            )?;
        } else {
            conn.execute("UPDATE schema_version SET version = ?", [(v + 1) as i64])?;
        }
    }
    Ok(())
}

/// Runs a statement whose failure is expected (e.g. adding a column that already exists)
fn exec_ignoring_error(conn: &Connection, sql: &str) {
    let _ = conn.execute_batch(sql);
}

fn migration001_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
    CREATE TABLE IF NOT EXISTS artists (
      id    TEXT PRIMARY KEY,
      name  TEXT UNIQUE NOT NULL,
      image TEXT
    );

    CREATE TABLE IF NOT EXISTS albums (
      id        TEXT PRIMARY KEY,
      title     TEXT NOT NULL,
      artist_id TEXT REFERENCES artists(id),
      year      INTEGER,
      thumbnail TEXT,
      UNIQUE(title, artist_id)
    );

    CREATE TABLE IF NOT EXISTS songs (
      id           TEXT PRIMARY KEY,
      yt_id        TEXT UNIQUE,
      title        TEXT NOT NULL,
      artist_id    TEXT REFERENCES artists(id),
      album_id     TEXT REFERENCES albums(id),
      duration     INTEGER DEFAULT 0,
      file_path    TEXT NOT NULL,
      thumbnail    TEXT,
      track_number INTEGER,
      genre        TEXT,
      year         INTEGER,
      bitrate      INTEGER,
      format       TEXT DEFAULT 'mp3',
      file_size    INTEGER,
      play_count   INTEGER DEFAULT 0,
      is_favorite  INTEGER DEFAULT 0,
      date_added   INTEGER NOT NULL,
      last_played  INTEGER
    );

    CREATE TABLE IF NOT EXISTS playlists (
      id            TEXT PRIMARY KEY,
      name          TEXT NOT NULL,
      description   TEXT,
      thumbnail     TEXT,
      yt_id         TEXT,
      date_created  INTEGER NOT NULL,
      date_modified INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS playlist_songs (
      playlist_id TEXT REFERENCES playlists(id) ON DELETE CASCADE,
      song_id     TEXT REFERENCES songs(id) ON DELETE CASCADE,
      position    INTEGER NOT NULL,
      date_added  INTEGER NOT NULL,
      PRIMARY KEY (playlist_id, song_id)
    );

    CREATE TABLE IF NOT EXISTS download_history (
      id        TEXT PRIMARY KEY,
      yt_id     TEXT,
      url       TEXT NOT NULL,
      title     TEXT,
      status    TEXT NOT NULL,
      error     TEXT,
      song_id   TEXT REFERENCES songs(id),
      timestamp INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS settings (
      key   TEXT PRIMARY KEY,
      value TEXT
    );
  ",
    )?;
    Ok(())
}

fn migration002_indexes(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
    CREATE INDEX IF NOT EXISTS idx_songs_artist   ON songs(artist_id);
    CREATE INDEX IF NOT EXISTS idx_songs_album    ON songs(album_id);
    CREATE INDEX IF NOT EXISTS idx_songs_title    ON songs(title);
    CREATE INDEX IF NOT EXISTS idx_songs_date     ON songs(date_added DESC);
    CREATE INDEX IF NOT EXISTS idx_songs_fav      ON songs(is_favorite);
    CREATE INDEX IF NOT EXISTS idx_playlist_order ON playlist_songs(playlist_id, position);
    CREATE INDEX IF NOT EXISTS idx_albums_artist  ON albums(artist_id);
    CREATE INDEX IF NOT EXISTS idx_history_time   ON download_history(timestamp DESC);
    CREATE INDEX IF NOT EXISTS idx_playlists_ytid ON playlists(yt_id);
  ",
    )?;
    Ok(())
}

fn migration003_playlist_ytid(conn: &Connection) -> Result<()> {
    exec_ignoring_error(conn, "ALTER TABLE playlists ADD COLUMN yt_id TEXT;");
    Ok(())
}

fn migration004_downloads_persistence(conn: &Connection) -> Result<()> {
    for column in [
        "thumbnail TEXT",
        "uploader TEXT",
        "playlist_id TEXT",
        "is_playlist INTEGER DEFAULT 0",
        "playlist_total INTEGER DEFAULT 0",
        "playlist_done INTEGER DEFAULT 0",
        "track_number INTEGER",
    ] {
        exec_ignoring_error(conn, &format!("ALTER TABLE download_history ADD COLUMN {column};"));
    }
    Ok(())
}

/// Kept so the schema matches databases created by earlier versions. The table
/// is unused: it never worked (it indexes columns `songs` does not have), and
/// search uses LIKE instead (see songs::search_songs).
fn migration005_fts(conn: &Connection) -> Result<()> {
    exec_ignoring_error(
        conn,
        "CREATE VIRTUAL TABLE IF NOT EXISTS songs_fts USING fts5(
            title, artist_name, album_title, genre, content='songs'
         );",
    );
    Ok(())
}

fn migration006_liked_songs(conn: &Connection) -> Result<()> {
    let now = now_ms();
    conn.execute(
        "INSERT OR IGNORE INTO playlists (id, name, description, thumbnail, yt_id, date_created, date_modified)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        rusqlite::params![
            crate::db::playlists::LIKED_SONGS,
            "Liked Songs",
            "Your favorite songs",
            None::<String>,
            None::<String>,
            now,
            now
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_create_schema_and_liked_songs() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let version: i64 =
            conn.query_row("SELECT version FROM schema_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, 6);
        let liked: String = conn
            .query_row("SELECT name FROM playlists WHERE id = 'liked-songs'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(liked, "Liked Songs");
    }

    #[test]
    fn migrations_are_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        run_migrations(&conn).unwrap();
        let rows: i64 =
            conn.query_row("SELECT COUNT(*) FROM schema_version", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1);
    }
}
