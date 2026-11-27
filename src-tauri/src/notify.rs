//! Quiet "download finished" notifications (the "Avisos al terminar una descarga" setting).
//!
//! To stay out of the way they are silent, grouped (a burst of downloads, like a playlist,
//! gives one notification), and skipped while the app is in front: the Downloads page
//! already shows it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::db::{settings, Db};

/// Notify once no download has finished for this long...
const QUIET: Duration = Duration::from_secs(4);
/// ...or after this long, if downloads keep finishing
const MAX_WAIT: Duration = Duration::from_secs(30);

struct Batch {
    songs: Vec<String>,
    started: Instant,
    last: Instant,
}

impl Batch {
    /// Downloads stopped finishing for a while, or the batch has waited long enough
    fn ready(&self, now: Instant) -> bool {
        now.duration_since(self.last) >= QUIET || now.duration_since(self.started) >= MAX_WAIT
    }
}

#[derive(Default)]
pub struct Notifier(Mutex<Option<Batch>>);

impl Notifier {
    /// Records a finished download; the first one of a batch starts the wait
    pub fn download_finished(&self, app: &AppHandle, song: String) {
        let now = Instant::now();
        let mut batch = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match batch.as_mut() {
            Some(b) => {
                b.songs.push(song);
                b.last = now;
            }
            None => {
                *batch = Some(Batch { songs: vec![song], started: now, last: now });
                let app = app.clone();
                std::thread::spawn(move || flush_when_quiet(&app));
            }
        }
    }
}

fn flush_when_quiet(app: &AppHandle) {
    let songs = loop {
        std::thread::sleep(Duration::from_millis(500));
        let notifier = app.state::<Notifier>();
        let mut batch = notifier.0.lock().unwrap_or_else(|e| e.into_inner());
        if batch.as_ref().is_none_or(|b| b.ready(Instant::now())) {
            break batch.take().map(|b| b.songs).unwrap_or_default();
        }
    };
    if songs.is_empty() || !enabled(app) || app_in_front(app) {
        return;
    }
    let (title, body) = summary(&songs);
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        eprintln!("Failed to show notification: {e}");
    }
}

fn enabled(app: &AppHandle) -> bool {
    app.try_state::<Db>()
        .and_then(|db| settings::get_setting(&db.conn(), "showNotifications").ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

fn app_in_front(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| {
        w.is_visible().unwrap_or(false)
            && !w.is_minimized().unwrap_or(false)
            && w.is_focused().unwrap_or(false)
    })
}

/// Title and body for a batch of finished songs ("Title — Artist")
fn summary(songs: &[String]) -> (String, String) {
    match songs {
        [one] => ("Descarga terminada".into(), one.clone()),
        [a, b] => ("2 canciones descargadas".into(), format!("{a} y {b}")),
        [a, b, rest @ ..] => (
            format!("{} canciones descargadas", songs.len()),
            format!("{a}, {b} y {} más", rest.len()),
        ),
        [] => (String::new(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batching() {
        let t0 = Instant::now();
        let batch = |started: u64, last: u64| Batch {
            songs: vec![],
            started: t0 + Duration::from_secs(started),
            last: t0 + Duration::from_secs(last),
        };
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert!(!batch(0, 0).ready(at(3)), "waits for a quiet moment");
        assert!(batch(0, 0).ready(at(4)), "4 s without another download");
        assert!(!batch(0, 10).ready(at(12)), "another download pushed it back");
        assert!(batch(0, 28).ready(at(30)), "never waits more than 30 s");
    }

    #[test]
    fn summaries() {
        let s = |v: &[&str]| summary(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(
            s(&["Robot Rock — Daft Punk"]),
            ("Descarga terminada".into(), "Robot Rock — Daft Punk".into())
        );
        assert_eq!(s(&["A", "B"]), ("2 canciones descargadas".into(), "A y B".into()));
        assert_eq!(s(&["A", "B", "C", "D"]), ("4 canciones descargadas".into(), "A, B y 2 más".into()));
    }
}
