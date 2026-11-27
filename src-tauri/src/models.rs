//! Data shapes sent to the renderer. They serialize to the same JSON as the
//! TypeScript types in src/shared/types.ts.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: String,
    pub yt_id: Option<String>,
    pub title: String,
    pub artist_id: Option<String>,
    pub artist_name: Option<String>,
    pub album_id: Option<String>,
    pub album_title: Option<String>,
    /// Seconds
    pub duration: f64,
    pub file_path: String,
    pub thumbnail: Option<String>,
    pub track_number: Option<i64>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub bitrate: Option<f64>,
    pub format: String,
    pub file_size: Option<i64>,
    pub play_count: i64,
    pub is_favorite: bool,
    /// Unix timestamp, ms
    pub date_added: i64,
    pub last_played: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSong {
    #[serde(flatten)]
    pub song: Song,
    pub position: i64,
    pub playlist_date_added: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub image: Option<String>,
    pub song_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist_id: Option<String>,
    pub artist_name: Option<String>,
    pub year: Option<i64>,
    pub thumbnail: Option<String>,
    pub song_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub thumbnail: Option<String>,
    pub yt_id: Option<String>,
    pub song_count: i64,
    pub date_created: i64,
    pub date_modified: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilters {
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    pub genre: Option<String>,
    pub is_favorite: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct LibrarySort {
    pub field: Option<String>,
    pub order: Option<String>,
}

/// Editable song fields (LIBRARY_UPDATE_SONG). A field left out is not touched;
/// an explicit null clears it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SongUpdates {
    #[serde(default, deserialize_with = "present")]
    pub title: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub genre: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub year: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    pub track_number: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    pub thumbnail: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub is_favorite: Option<Option<bool>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistUpdates {
    #[serde(default, deserialize_with = "present")]
    pub name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub thumbnail: Option<Option<String>>,
}

/// Distinguishes a missing field (None) from an explicit null (Some(None)),
/// like `updates.x !== undefined` in the TypeScript repositories.
fn present<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::songs::tests::sample;
    use crate::db::{playlists, songs, Db};
    use serde_json::Value;

    fn keys(v: &impl Serialize) -> Vec<String> {
        let Value::Object(map) = serde_json::to_value(v).unwrap() else { panic!("not an object") };
        let mut keys: Vec<String> = map.keys().cloned().collect();
        keys.sort();
        keys
    }

    fn sorted(list: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        v.sort();
        v
    }

    const SONG_KEYS: [&str; 20] = [
        "id", "ytId", "title", "artistId", "artistName", "albumId", "albumTitle", "duration",
        "filePath", "thumbnail", "trackNumber", "genre", "year", "bitrate", "format", "fileSize",
        "playCount", "isFavorite", "dateAdded", "lastPlayed",
    ];

    /// The JSON keys match the TypeScript interfaces in src/shared/types.ts
    #[test]
    fn json_matches_shared_types() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let song = sample(&conn, "One", "Metallica", "Justice");
        assert_eq!(keys(&song), sorted(&SONG_KEYS));

        let artist = &songs::get_all_artists(&conn).unwrap()[0];
        assert_eq!(keys(artist), sorted(&["id", "name", "image", "songCount"]));

        let album = &songs::get_all_albums(&conn).unwrap()[0];
        assert_eq!(
            keys(album),
            sorted(&["id", "title", "artistId", "artistName", "year", "thumbnail", "songCount"])
        );

        let playlist = playlists::create_playlist(&conn, "P", None, None, None).unwrap();
        assert_eq!(
            keys(&playlist),
            sorted(&[
                "id", "name", "description", "thumbnail", "ytId", "songCount", "dateCreated",
                "dateModified"
            ])
        );

        playlists::add_song_to_playlist(&conn, &playlist.id, &song.id).unwrap();
        let ps = &playlists::get_playlist_songs(&conn, &playlist.id).unwrap()[0];
        let mut expected = SONG_KEYS.to_vec();
        expected.extend(["position", "playlistDateAdded"]);
        assert_eq!(keys(ps), sorted(&expected));
    }
}
