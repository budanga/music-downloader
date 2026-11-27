//! Downloads with yt-dlp: the queue, the yt-dlp wrapper and the Downloads search.

pub mod manager;
pub mod search;
pub mod types;
pub mod url;
pub mod ytdlp;

pub use manager::DownloadManager;
