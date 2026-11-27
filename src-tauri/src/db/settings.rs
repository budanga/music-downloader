//! Port of SettingsRepository.ts. Values are stored JSON-encoded, one row per key.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::error::Result;

fn default_music_path() -> String {
    let profile = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| "C:\\Users\\User".into());
    std::path::Path::new(&profile)
        .join("Music")
        .join("MusicDownloader")
        .to_string_lossy()
        .into_owned()
}

pub fn defaults() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "downloadPath": default_music_path(),
        "audioFormat": "mp3",
        "audioQuality": "best",
        "embedThumbnail": true,
        "embedMetadata": true,
        "maxConcurrentDownloads": 2,
        "ytdlpPath": "yt-dlp",
        "ffmpegPath": "ffmpeg",
        "theme": "system",
        "searchSource": "youtube",
        "autoUpdateYtdlp": false,
        "showNotifications": true,
        "minimizeToTray": false
    }) else {
        unreachable!()
    };
    map
}

/// Stored text back to a value: JSON when it parses, the raw string otherwise
fn decode(raw: String) -> Value {
    serde_json::from_str(&raw).unwrap_or(Value::String(raw))
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Value> {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0))
        .optional()?;
    Ok(match raw {
        Some(raw) => decode(raw),
        None => defaults().remove(key).unwrap_or(Value::Null),
    })
}

pub fn set_setting(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)",
        [key, &value.to_string()],
    )?;
    Ok(())
}

/// Defaults overlaid with every stored setting the app knows about
pub fn get_all_settings(conn: &Connection) -> Result<Map<String, Value>> {
    let mut settings = defaults();
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, raw) = row?;
        if settings.contains_key(&key) {
            settings.insert(key, decode(raw));
        }
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn defaults_when_empty() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let all = get_all_settings(&conn).unwrap();
        assert_eq!(all["theme"], "system");
        assert_eq!(all["maxConcurrentDownloads"], 2);
        assert_eq!(get_setting(&conn, "audioFormat").unwrap(), "mp3");
        assert_eq!(get_setting(&conn, "unknown").unwrap(), Value::Null);
    }

    #[test]
    fn set_round_trips_as_json() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        set_setting(&conn, "maxConcurrentDownloads", &json!(10)).unwrap();
        set_setting(&conn, "ytdlpPath", &json!("C:\\tools\\yt-dlp.exe")).unwrap();
        let stored: String = conn
            .query_row("SELECT value FROM settings WHERE key = 'ytdlpPath'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored, "\"C:\\\\tools\\\\yt-dlp.exe\"", "same encoding as JSON.stringify");
        let all = get_all_settings(&conn).unwrap();
        assert_eq!(all["maxConcurrentDownloads"], 10);
        assert_eq!(all["ytdlpPath"], "C:\\tools\\yt-dlp.exe");
    }

    #[test]
    fn unknown_keys_and_raw_values() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        conn.execute("INSERT INTO settings VALUES ('legacy', '1'), ('theme', 'dark')", []).unwrap();
        let all = get_all_settings(&conn).unwrap();
        assert!(!all.contains_key("legacy"), "keys the app doesn't know are left out");
        assert_eq!(all["theme"], "dark", "non-JSON text falls back to the raw string");
    }
}
