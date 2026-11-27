//! Port of DownloadManager.ts: a concurrent download queue that reports progress to
//! the renderer through events. Each download runs on its own thread.
//!
//! Every run of an item (first start, resume, retry) gets a run number. A thread only
//! touches its item while its run is still the current one, so a download that was
//! paused and quickly resumed can't be marked failed by the old, dying process.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager};

use super::types::{DownloadItem, DownloadProgress, DownloadStatus, YtDlpMetadata};
use super::url::is_playlist_url;
use super::ytdlp::{kill_tree, Progress, YtDlp};
use crate::db::songs::{self, NewSong};
use crate::db::{new_id, now_ms, playlists, settings, Db};
use crate::error::{Error, Result};
use crate::models::Song;
use crate::notify::Notifier;

use DownloadStatus::*;

#[derive(Default)]
struct State {
    queue: Vec<DownloadItem>,
    active: HashSet<String>,
    /// Running yt-dlp process per item, to kill on pause/cancel/quit
    procs: HashMap<String, u32>,
    /// Current run number per item
    runs: HashMap<String, u64>,
    next_run: u64,
    paused_all: bool,
    shutting_down: bool,
}

impl State {
    fn item(&mut self, id: &str) -> Option<&mut DownloadItem> {
        self.queue.iter_mut().find(|i| i.id == id)
    }

    fn begin_run(&mut self, id: &str) -> u64 {
        self.next_run += 1;
        self.runs.insert(id.into(), self.next_run);
        self.next_run
    }

    fn is_current(&self, id: &str, run: u64) -> bool {
        self.runs.get(id) == Some(&run)
    }
}

struct Inner {
    app: AppHandle,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct DownloadManager(Arc<Inner>);

impl DownloadManager {
    pub fn new(app: AppHandle) -> Self {
        DownloadManager(Arc::new(Inner { app, state: Mutex::new(State::default()) }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn settings(&self) -> Map<String, Value> {
        let db = self.0.app.state::<Db>();
        let conn = db.conn();
        settings::get_all_settings(&conn).unwrap_or_else(|_| settings::defaults())
    }

    fn emit<T: Serialize + Clone>(&self, st: &State, event: &str, payload: T) {
        if !st.shutting_down {
            let _ = self.0.app.emit(event, payload);
        }
    }

    fn emit_progress(&self, st: &State, item: &DownloadItem) {
        self.emit(st, "download:progress", DownloadProgress::from(item));
    }

    /// Emits the progress of the item with this id, if it exists
    fn emit_item(&self, st: &mut State, id: &str) {
        if let Some(item) = st.item(id).map(|i| DownloadProgress::from(&*i)) {
            self.emit(st, "download:progress", item);
        }
    }

    // ─── Queue ────────────────────────────────────────────────────────────────

    pub fn get_queue(&self) -> Vec<DownloadItem> {
        self.state().queue.clone()
    }

    pub fn clear_completed(&self) {
        self.state().queue.retain(|i| !matches!(i.status, Completed | Cancelled | Failed));
    }

    fn new_item(&self, url: &str, playlist_id: Option<String>, status: DownloadStatus) -> DownloadItem {
        DownloadItem {
            id: new_id(),
            url: url.into(),
            title: String::new(),
            thumbnail: None,
            uploader: None,
            status,
            progress: 0.0,
            speed: None,
            eta: None,
            error: None,
            song_id: None,
            playlist_id,
            is_playlist: false,
            playlist_total: 1,
            playlist_done: 0,
            added_at: now_ms(),
            track_number: None,
        }
    }

    /// Adds a link to the queue: one item for a video, or a placeholder that expands
    /// into one item per track for a playlist
    pub fn enqueue(&self, url: &str, playlist_id: Option<String>) -> Vec<String> {
        let mut st = self.state();
        if is_playlist_url(url) {
            let mut item = self.new_item(url, playlist_id.clone(), FetchingInfo);
            item.title = "Fetching playlist info…".into();
            item.is_playlist = true;
            item.playlist_total = 0;
            let id = item.id.clone();
            self.emit_progress(&st, &item);
            st.queue.push(item);
            let run = st.begin_run(&id);
            drop(st);

            let this = self.clone();
            let (master, url) = (id.clone(), url.to_string());
            std::thread::spawn(move || this.process_playlist(&master, &url, playlist_id, run));
            vec![id]
        } else {
            let status = if st.paused_all { Paused } else { Queued };
            let mut item = self.new_item(url, playlist_id, status);
            item.title = "Fetching info…".into();
            let id = item.id.clone();
            self.emit_progress(&st, &item);
            st.queue.push(item);
            drop(st);
            self.schedule_next();
            vec![id]
        }
    }

    fn process_playlist(&self, master: &str, url: &str, playlist_id: Option<String>, run: u64) {
        if let Err(e) = self.expand_playlist(master, url, playlist_id, run) {
            self.fail(master, run, &e.0);
        }
    }

    fn expand_playlist(
        &self,
        master: &str,
        url: &str,
        mut playlist_id: Option<String>,
        run: u64,
    ) -> Result<()> {
        let s = self.settings();
        let ytdlp = YtDlp::new(str_setting(&s, "ytdlpPath"), str_setting(&s, "ffmpegPath"));
        let entries = ytdlp.get_playlist_metadata(url, &|pid| self.register(master, run, pid))?;
        self.unregister(master, run);

        {
            let mut st = self.state();
            let cancelled = st.item(master).is_none_or(|m| m.status == Cancelled);
            if !st.is_current(master, run) || cancelled {
                return Ok(());
            }
            let m = st.item(master).unwrap();
            m.playlist_total = entries.len() as i64;
            m.title = format!("Playlist ({} tracks)", entries.len());
        }

        if playlist_id.is_none() {
            if let Some(first) = entries.first() {
                let title = [&first.playlist_title, &first.album]
                    .into_iter()
                    .flatten()
                    .find(|t| !t.is_empty())
                    .map_or("Nueva Playlist", String::as_str);
                let playlist = {
                    let db = self.0.app.state::<Db>();
                    let conn = db.conn();
                    playlists::create_playlist(&conn, title, None, first.thumbnail.as_deref(), None)?
                };
                playlist_id = Some(playlist.id.clone());
                self.emit(&self.state(), "library:playlist-added", playlist);
            }
        }

        let mut st = self.state();
        if !st.is_current(master, run) {
            return Ok(());
        }
        let status = if st.paused_all { Paused } else { Queued };
        for (i, entry) in entries.iter().enumerate() {
            let url = [&entry.webpage_url, &entry.url]
                .into_iter()
                .flatten()
                .find(|u| !u.is_empty())
                .cloned()
                .or_else(|| {
                    (!entry.id.is_empty())
                        .then(|| format!("https://www.youtube.com/watch?v={}", entry.id))
                })
                .unwrap_or_default();
            let mut item = self.new_item(&url, playlist_id.clone(), status);
            item.title = entry.title.clone().unwrap_or_default();
            item.thumbnail = entry.thumbnail.clone();
            item.uploader = entry.uploader.clone();
            item.track_number = Some(i as i64 + 1);
            st.queue.push(item);
        }

        // The placeholder reports completion, then leaves the queue
        if let Some(m) = st.item(master) {
            m.status = Completed;
            m.progress = 100.0;
        }
        self.emit_item(&mut st, master);
        st.queue.retain(|i| i.id != master);
        drop(st);
        self.schedule_next();
        Ok(())
    }

    /// Starts the next queued item if there is a free slot, then checks again shortly
    /// (staggered so a burst of tracks doesn't start all at once)
    fn schedule_next(&self) {
        let max = match self.settings().get("maxConcurrentDownloads").and_then(Value::as_i64) {
            Some(0) => 15,
            Some(n) => n.max(1) as usize,
            None => 2,
        };

        let mut st = self.state();
        if st.shutting_down || st.active.len() >= max {
            return;
        }
        let Some(id) = st.queue.iter().find(|i| i.status == Queued).map(|i| i.id.clone()) else {
            return;
        };
        let run = st.begin_run(&id);
        let has_url = st.item(&id).is_some_and(|i| !i.url.is_empty());
        if has_url {
            st.active.insert(id.clone());
            st.item(&id).unwrap().status = FetchingInfo;
            self.emit_item(&mut st, &id);
        }
        drop(st);

        if !has_url {
            self.fail(&id, run, "Invalid or missing URL for this track");
        } else {
            let this = self.clone();
            std::thread::spawn(move || this.run_download(&id, run));
        }
        let this = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            this.schedule_next();
        });
    }

    fn register(&self, id: &str, run: u64, pid: u32) {
        let mut st = self.state();
        let stopped = st.item(id).is_none_or(|i| matches!(i.status, Paused | Cancelled));
        if st.shutting_down || !st.is_current(id, run) || stopped {
            drop(st);
            kill_tree(pid); // paused/cancelled before the process even started
        } else {
            st.procs.insert(id.into(), pid);
        }
    }

    fn unregister(&self, id: &str, run: u64) {
        let mut st = self.state();
        if st.is_current(id, run) {
            st.procs.remove(id);
        }
    }

    fn temp_dir(download_path: &Path, id: &str) -> PathBuf {
        download_path.join(format!(".temp_{id}"))
    }

    fn run_download(&self, id: &str, run: u64) {
        let s = self.settings();
        let download_path = download_path(&s);
        let temp = Self::temp_dir(&download_path, id);

        if let Err(e) = self.download(id, run, &s, &download_path, &temp) {
            let mut st = self.state();
            let paused = st.item(id).is_some_and(|i| i.status == Paused);
            let current = st.is_current(id, run);
            drop(st);
            // Keep partial files of a paused download so yt-dlp can continue them
            if current && !paused {
                let _ = std::fs::remove_dir_all(&temp);
            }
            self.fail(id, run, &e.0);
        }
    }

    fn download(
        &self,
        id: &str,
        run: u64,
        s: &Map<String, Value>,
        download_path: &Path,
        temp: &Path,
    ) -> Result<()> {
        let (url, playlist_id, track_number) = {
            let mut st = self.state();
            let Some(item) = st.item(id) else { return Ok(()) };
            (item.url.clone(), item.playlist_id.clone(), item.track_number)
        };
        let ytdlp = YtDlp::new(str_setting(s, "ytdlpPath"), str_setting(s, "ffmpegPath"));

        let meta = ytdlp.get_metadata(&url, &|pid| self.register(id, run, pid))?;
        self.unregister(id, run);

        {
            let mut st = self.state();
            let current = st.is_current(id, run);
            let stopped = st.item(id).is_none_or(|i| matches!(i.status, Cancelled | Paused));
            if !current || stopped {
                if current {
                    st.active.remove(id);
                }
                return Ok(());
            }
            let item = st.item(id).unwrap();
            item.title = meta.title.clone().unwrap_or_default();
            item.thumbnail = meta.thumbnail.clone();
            item.uploader = meta.uploader.clone();
        }

        // Already in the library: just link it to the playlist
        let existing = {
            let db = self.0.app.state::<Db>();
            let conn = db.conn();
            let existing = songs::get_song_by_yt_id(&conn, &meta.id)?;
            if let (Some(song), Some(pid)) = (&existing, &playlist_id) {
                let _ = playlists::add_song_to_playlist(&conn, pid, &song.id);
            }
            existing
        };
        if let Some(song) = existing {
            self.complete(id, run, song, false);
            return Ok(());
        }

        self.set_status(id, run, Downloading);

        let format = str_setting(s, "audioFormat");
        ytdlp.download(
            &url,
            temp,
            format,
            str_setting(s, "audioQuality"),
            &|pid| self.register(id, run, pid),
            &mut |p| self.on_progress(id, run, p),
        )?;
        self.unregister(id, run);

        let output = std::fs::read_dir(temp)?
            .filter_map(|e| e.ok())
            .find(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path())
            .ok_or_else(|| Error::msg("Output file not found in temp directory after download"))?;

        self.set_status(id, run, EmbeddingMetadata);
        let song = self.save_to_library(&meta, &output, download_path, temp, format, track_number)?;

        if let Some(pid) = &playlist_id {
            let db = self.0.app.state::<Db>();
            let _ = playlists::add_song_to_playlist(&db.conn(), pid, &song.id);
        }
        self.complete(id, run, song, true);
        Ok(())
    }

    /// Moves the file to <download path>/<artist>/<album>/ and records the song
    fn save_to_library(
        &self,
        meta: &YtDlpMetadata,
        output: &Path,
        download_path: &Path,
        temp: &Path,
        format: &str,
        track_number: Option<i64>,
    ) -> Result<Song> {
        let size = std::fs::metadata(output)?.len() as i64;

        // Songs go under their main artist, so collaborations don't create extra artists
        let track_artist = meta
            .artist
            .clone()
            .or_else(|| meta.uploader.clone())
            .unwrap_or_else(|| "Unknown Artist".into());
        let artist = meta
            .album_artist
            .clone()
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| main_artist(&track_artist));
        let year = meta.release_year.map(|y| y as i64);

        let final_dir = download_path
            .join(sanitize_name(&artist))
            .join(sanitize_name(meta.album.as_deref().filter(|a| !a.is_empty()).unwrap_or("Unknown Album")));
        std::fs::create_dir_all(&final_dir)?;
        let final_path = final_dir.join(output.file_name().unwrap_or_default());
        if std::fs::rename(output, &final_path).is_err() {
            std::fs::copy(output, &final_path)?;
            std::fs::remove_file(output)?;
        }
        let _ = std::fs::remove_dir_all(temp);

        let db = self.0.app.state::<Db>();
        let conn = db.conn();
        let artist_id = if artist.is_empty() {
            None
        } else {
            Some(songs::upsert_artist(&conn, &artist, meta.thumbnail.as_deref())?)
        };
        let album_id = match (meta.album.as_deref().filter(|a| !a.is_empty()), &artist_id) {
            (Some(album), Some(artist_id)) => Some(songs::upsert_album(
                &conn,
                album,
                Some(artist_id),
                year,
                meta.thumbnail.as_deref(),
            )?),
            _ => None,
        };

        let inserted = songs::insert_song(
            &conn,
            &NewSong {
                yt_id: Some(meta.id.clone()),
                title: meta.title.clone().unwrap_or_default(),
                artist_id,
                album_id,
                duration: meta.duration.unwrap_or(0.0),
                file_path: final_path.to_string_lossy().into_owned(),
                thumbnail: meta.thumbnail.clone(),
                track_number: track_number.or(meta.track_number.map(|n| n as i64)),
                genre: meta.genre.clone(),
                year,
                bitrate: None,
                format: format.into(),
                file_size: Some(size),
            },
        )?;
        // Another download of the same video may have inserted it in the meantime
        match inserted {
            Some(song) => Ok(song),
            None => songs::get_song_by_yt_id(&conn, &meta.id)?
                .ok_or_else(|| Error::msg("Failed to save the song")),
        }
    }

    fn set_status(&self, id: &str, run: u64, status: DownloadStatus) {
        let mut st = self.state();
        if !st.is_current(id, run) {
            return;
        }
        if let Some(item) = st.item(id) {
            if matches!(item.status, Paused | Cancelled) {
                return;
            }
            item.status = status;
        }
        self.emit_item(&mut st, id);
    }

    fn on_progress(&self, id: &str, run: u64, p: Progress) {
        let mut st = self.state();
        if !st.is_current(id, run) {
            return;
        }
        let Some(item) = st.item(id) else { return };
        // A last line read after pause/cancel must not bring the item back
        if !matches!(item.status, Downloading | Converting) {
            return;
        }
        item.status = if p.percent >= 100.0 { Converting } else { Downloading };
        item.progress = p.percent;
        item.speed = Some(p.speed);
        item.eta = Some(p.eta);
        self.emit_item(&mut st, id);
    }

    /// `downloaded` is false when the song was already in the library (nothing to announce)
    fn complete(&self, id: &str, run: u64, song: Song, downloaded: bool) {
        let mut st = self.state();
        if !st.is_current(id, run) {
            return;
        }
        st.active.remove(id);
        st.procs.remove(id);
        let Some(item) = st.item(id).filter(|i| !matches!(i.status, Cancelled | Paused)) else {
            return;
        };
        item.status = Completed;
        item.progress = 100.0;
        item.song_id = Some(song.id.clone());
        item.speed = None;
        item.eta = None;
        self.emit_item(&mut st, id);
        self.emit(&st, "download:completed", json!({ "downloadId": id, "song": song }));
        let label = match &song.artist_name {
            Some(artist) => format!("{} — {artist}", song.title),
            None => song.title.clone(),
        };
        self.emit(&st, "library:song-added", song);
        drop(st);
        if downloaded {
            if let Some(notifier) = self.0.app.try_state::<Notifier>() {
                notifier.download_finished(&self.0.app, label);
            }
        }
        self.schedule_next();
    }

    fn fail(&self, id: &str, run: u64, error: &str) {
        let mut st = self.state();
        if !st.is_current(id, run) {
            return;
        }
        st.active.remove(id);
        st.procs.remove(id);
        let Some(item) = st.item(id).filter(|i| !matches!(i.status, Cancelled | Paused)) else {
            return;
        };
        item.status = Failed;
        item.error = Some(error.into());
        self.emit_item(&mut st, id);
        self.emit(&st, "download:failed", json!({ "downloadId": id, "error": error }));
        drop(st);
        self.schedule_next();
    }

    // ─── Controls ─────────────────────────────────────────────────────────────

    pub fn cancel(&self, id: &str) {
        let mut st = self.state();
        let pid = st.procs.remove(id);
        let was_paused = st.item(id).is_some_and(|i| i.status == Paused);
        if let Some(item) = st.item(id) {
            item.status = Cancelled;
        }
        self.emit_item(&mut st, id);
        st.active.remove(id);
        drop(st);

        if let Some(pid) = pid {
            kill_tree(pid);
        }
        // A paused download has no thread left to clean up its partial files
        if was_paused {
            let _ = std::fs::remove_dir_all(Self::temp_dir(&download_path(&self.settings()), id));
        }
        self.schedule_next();
    }

    pub fn pause(&self, id: &str) {
        let mut st = self.state();
        let Some(item) = st.item(id) else { return };
        if !matches!(item.status, Downloading | FetchingInfo | Queued) {
            return;
        }
        item.status = Paused;
        item.speed = None;
        item.eta = None;
        let pid = st.procs.remove(id);
        st.active.remove(id);
        self.emit_item(&mut st, id);
        drop(st);

        if let Some(pid) = pid {
            kill_tree(pid);
        }
        self.schedule_next();
    }

    pub fn resume(&self, id: &str) {
        let mut st = self.state();
        let Some(item) = st.item(id).filter(|i| i.status == Paused) else { return };
        item.status = Queued;
        self.emit_item(&mut st, id);
        drop(st);
        self.schedule_next();
    }

    pub fn pause_all(&self) {
        let ids: Vec<String> = {
            let mut st = self.state();
            st.paused_all = true;
            st.queue
                .iter()
                .filter(|i| matches!(i.status, Downloading | FetchingInfo | Queued))
                .map(|i| i.id.clone())
                .collect()
        };
        for id in ids {
            self.pause(&id);
        }
    }

    pub fn resume_all(&self) {
        {
            let mut st = self.state();
            st.paused_all = false;
            for item in st.queue.iter_mut().filter(|i| i.status == Paused) {
                item.status = Queued;
            }
        }
        self.schedule_next();
    }

    pub fn retry(&self, id: &str) {
        let mut st = self.state();
        let Some(item) = st.item(id) else { return };
        item.error = None;
        item.progress = 0.0;
        if item.is_playlist || is_playlist_url(&item.url) {
            item.status = FetchingInfo;
            let (url, playlist_id) = (item.url.clone(), item.playlist_id.clone());
            self.emit_item(&mut st, id);
            let run = st.begin_run(id);
            drop(st);
            let (this, id) = (self.clone(), id.to_string());
            std::thread::spawn(move || this.process_playlist(&id, &url, playlist_id, run));
            return;
        }
        item.status = Queued;
        self.emit_item(&mut st, id);
        drop(st);
        self.schedule_next();
    }

    /// Kills every running yt-dlp process and stops scheduling. Called when the app quits.
    /// The queue isn't kept between sessions, so unfinished downloads' partial files go too.
    pub fn shutdown(&self) {
        let (pids, ids): (Vec<u32>, Vec<String>) = {
            let mut st = self.state();
            st.shutting_down = true;
            let pids = st.procs.drain().map(|(_, pid)| pid).collect();
            (pids, st.queue.iter().map(|i| i.id.clone()).collect())
        };
        for pid in pids {
            kill_tree(pid);
        }
        let download_path = download_path(&self.settings());
        for id in ids {
            let _ = std::fs::remove_dir_all(Self::temp_dir(&download_path, &id));
        }
    }
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn str_setting<'a>(s: &'a Map<String, Value>, key: &str) -> &'a str {
    s.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn download_path(s: &Map<String, Value>) -> PathBuf {
    match str_setting(s, "downloadPath") {
        "" => {
            let profile = std::env::var("USERPROFILE").unwrap_or_default();
            Path::new(&profile).join("Downloads").join("Music")
        }
        path => PathBuf::from(path),
    }
}

/// "Daft Punk feat. Pharrell" → "Daft Punk"
fn main_artist(name: &str) -> String {
    static SEP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s+feat\.|\s+ft\.|\s+featuring\s+|,\s*|\s*&\s*|\s+x\s+|\s+with\s+").unwrap()
    });
    let main = SEP.split(name).next().unwrap_or("").trim();
    if main.is_empty() { name.to_string() } else { main.to_string() }
}

/// Folder-safe name: drops characters Windows forbids
fn sanitize_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c)).collect();
    let clean = clean.trim();
    if clean.is_empty() { "Unknown".into() } else { clean.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_artists() {
        assert_eq!(main_artist("Daft Punk feat. Pharrell Williams"), "Daft Punk");
        assert_eq!(main_artist("Daft Punk ft. Nile"), "Daft Punk");
        assert_eq!(main_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(main_artist("A, B"), "A");
        assert_eq!(main_artist("Calvin Harris x Dua Lipa"), "Calvin Harris");
        assert_eq!(main_artist("Muse"), "Muse");
        assert_eq!(main_artist("Xavier"), "Xavier", "x only splits as a word");
        assert_eq!(main_artist(", leading"), ", leading", "empty main falls back to the full name");
    }

    #[test]
    fn sanitized_names() {
        assert_eq!(sanitize_name("AC/DC"), "ACDC");
        assert_eq!(sanitize_name("What? <Live>: \"1999\""), "What Live 1999");
        assert_eq!(sanitize_name("  ?*  "), "Unknown");
    }

    #[test]
    fn download_path_falls_back() {
        let mut s = Map::new();
        s.insert("downloadPath".into(), json!("D:\\Music"));
        assert_eq!(download_path(&s), PathBuf::from("D:\\Music"));
        s.insert("downloadPath".into(), json!(""));
        assert!(download_path(&s).ends_with("Downloads\\Music"));
    }

    #[test]
    fn runs_and_items() {
        let mut st = State::default();
        let a = st.begin_run("x");
        let b = st.begin_run("x");
        assert!(!st.is_current("x", a), "a newer run replaces the old one");
        assert!(st.is_current("x", b));
        assert!(!st.is_current("y", b));
    }
}
