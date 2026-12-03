//! Download types, serialized like src/shared/download.types.ts.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    FetchingInfo,
    Downloading,
    Converting,
    EmbeddingMetadata,
    Completed,
    Failed,
    Cancelled,
    Paused,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub uploader: Option<String>,
    pub status: DownloadStatus,
    /// 0–100
    pub progress: f64,
    /// e.g. "1.5MiB/s"
    pub speed: Option<String>,
    /// e.g. "00:32"
    pub eta: Option<String>,
    pub error: Option<String>,
    /// Set once completed
    pub song_id: Option<String>,
    pub playlist_id: Option<String>,
    pub is_playlist: bool,
    pub playlist_total: i64,
    pub playlist_done: i64,
    pub added_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_number: Option<i64>,
}

/// Payload of the `download:progress` event
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub download_id: String,
    pub status: DownloadStatus,
    pub progress: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub title: String,
    pub thumbnail: Option<String>,
    pub uploader: Option<String>,
    pub playlist_total: i64,
    pub playlist_done: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_number: Option<i64>,
}

impl From<&DownloadItem> for DownloadProgress {
    fn from(item: &DownloadItem) -> Self {
        DownloadProgress {
            download_id: item.id.clone(),
            status: item.status,
            progress: item.progress,
            speed: item.speed.clone(),
            eta: item.eta.clone(),
            title: item.title.clone(),
            thumbnail: item.thumbnail.clone(),
            uploader: item.uploader.clone(),
            playlist_total: item.playlist_total,
            playlist_done: item.playlist_done,
            track_number: item.track_number,
        }
    }
}

/// What yt-dlp's --dump-json prints (only the fields the app reads)
#[derive(Debug, Clone, Default, Deserialize)]
pub struct YtDlpMetadata {
    #[serde(default)]
    pub id: String,
    pub title: Option<String>,
    pub uploader: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track_number: Option<f64>,
    pub album_artist: Option<String>,
    pub release_year: Option<f64>,
    pub genre: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub webpage_url: Option<String>,
    pub url: Option<String>,
    pub playlist_title: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: Option<String>,
    /// Link to an existing playlist
    pub playlist_id: Option<String>,
}

/// One result of the Downloads search (SearchResult in src/shared/types.ts)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SearchResult {
    pub id: String,
    /// Link to download, as if it had been pasted
    pub url: String,
    pub title: String,
    /// Artist (YouTube Music) or channel (YouTube)
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Seconds
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
}
