//! Port of search.ts: finds something to download.
//! - YouTube: `yt-dlp ytsearch` (flat, nothing is downloaded).
//! - YouTube Music: the site's own search endpoint, filtered to songs. yt-dlp's YouTube Music
//!   search only returns titles (no artist or duration), so it's used only as a fallback.

use std::process::Stdio;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde_json::{json, Value};

use super::types::SearchResult;
use super::ytdlp::{command, kill_tree};
use crate::error::{Error, Result};

const LIMIT: usize = 12;

pub fn search(query: &str, source: &str, ytdlp_path: &str) -> Result<Vec<SearchResult>> {
    if source == "ytmusic" {
        match search_yt_music(query) {
            Ok(results) if !results.is_empty() => return Ok(results),
            Ok(_) => {}
            Err(e) => eprintln!("YouTube Music search failed, using yt-dlp: {e}"),
        }
    }
    search_yt_dlp(query, ytdlp_path)
}

fn search_yt_dlp(query: &str, ytdlp_path: &str) -> Result<Vec<SearchResult>> {
    let child = command(ytdlp_path)
        .args([
            &format!("ytsearch{LIMIT}:{query}"),
            "--flat-playlist",
            "--dump-single-json",
            "--no-warnings",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Error::msg("yt-dlp not found"))?;

    // Give up after 30 s, like the Electron build
    let pid = child.id();
    let (done, finished) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        if let Err(RecvTimeoutError::Timeout) = finished.recv_timeout(Duration::from_secs(30)) {
            kill_tree(pid);
        }
    });
    let output = child.wait_with_output();
    let _ = done.send(());
    let output = output?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(Error::msg(if err.is_empty() {
            format!(
                "yt-dlp exited with {}",
                output.status.code().map_or("null".into(), |c| c.to_string())
            )
        } else {
            err
        }));
    }
    let data: Value = serde_json::from_slice(&output.stdout).map_err(|e| Error::msg(e.to_string()))?;
    Ok(parse_yt_dlp_results(&data))
}

fn parse_yt_dlp_results(data: &Value) -> Vec<SearchResult> {
    let Some(entries) = data["entries"].as_array() else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| {
            let id = e["id"].as_str().filter(|s| !s.is_empty())?;
            let title = e["title"].as_str().filter(|s| !s.is_empty())?;
            Some(SearchResult {
                id: id.into(),
                url: format!("https://www.youtube.com/watch?v={id}"),
                title: title.into(),
                artist: e["channel"].as_str().or(e["uploader"].as_str()).map(Into::into),
                album: None,
                duration: e["duration"].as_f64(),
                thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
            })
        })
        .collect()
}

fn search_yt_music(query: &str) -> Result<Vec<SearchResult>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let body = json!({
        "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20241106.01.00", "hl": "es" } },
        "query": query,
        "params": "EgWKAQIIAWoKEAoQCRADEAQQBRAV" // "Songs" filter
    });
    let data: Value = agent
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("origin", "https://music.youtube.com")
        .send_json(&body)
        .map_err(|e| Error::msg(e.to_string()))?
        .body_mut()
        .read_json()
        .map_err(|e| Error::msg(e.to_string()))?;
    Ok(parse_yt_music_results(&data))
}

/// "4:51" or "1:02:03" → seconds
fn to_seconds(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.split(':').collect();
    let valid = parts.len() >= 2
        && !parts[0].is_empty()
        && parts[0].chars().all(|c| c.is_ascii_digit())
        && parts[1..]
            .iter()
            .all(|p| (1..=2).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()));
    if !valid {
        return None;
    }
    Some(parts.iter().fold(0.0, |t, p| t * 60.0 + p.parse::<f64>().unwrap_or(0.0)))
}

/// Collects every musicResponsiveListItemRenderer, wherever it sits in the response
fn collect_items<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                out.push(item);
            } else {
                map.values().for_each(|child| collect_items(child, out));
            }
        }
        Value::Array(list) => list.iter().for_each(|child| collect_items(child, out)),
        _ => {}
    }
}

fn parse_yt_music_results(data: &Value) -> Vec<SearchResult> {
    let mut items = Vec::new();
    collect_items(data, &mut items);

    let column_text = |col: &Value| -> String {
        col["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"]
            .as_array()
            .map(|runs| runs.iter().filter_map(|r| r["text"].as_str()).collect())
            .unwrap_or_default()
    };

    let mut results = Vec::new();
    for it in items {
        let title_col = &it["flexColumns"][0];
        let id = it["playlistItemData"]["videoId"].as_str().or_else(|| {
            title_col["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]
                ["navigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        });
        let title = column_text(title_col);
        let Some(id) = id.filter(|id| !id.is_empty()) else { continue };
        if title.is_empty() {
            continue;
        }
        // Second column: "Artist • Album • 4:51"
        let second = column_text(&it["flexColumns"][1]);
        let parts: Vec<&str> = second.split(" • ").map(str::trim).collect();
        let duration = parts.last().and_then(|p| to_seconds(p));
        let meta = if duration.is_some() { &parts[..parts.len() - 1] } else { &parts[..] };
        let non_empty = |s: Option<&&str>| s.filter(|s| !s.is_empty()).map(|s| s.to_string());

        results.push(SearchResult {
            id: id.into(),
            url: format!("https://www.youtube.com/watch?v={id}"),
            title,
            artist: non_empty(meta.first()),
            album: non_empty(meta.get(1)),
            duration,
            thumbnail: it["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
                .as_array()
                .and_then(|t| t.last())
                .and_then(|t| t["url"].as_str())
                .map(Into::into),
        });
        if results.len() >= LIMIT {
            break;
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(to_seconds("4:51"), Some(291.0));
        assert_eq!(to_seconds("1:02:03"), Some(3723.0));
        assert_eq!(to_seconds("Discovery"), None);
        assert_eq!(to_seconds("4"), None);
        assert_eq!(to_seconds("4:511"), None);
    }

    #[test]
    fn yt_dlp_results() {
        let data = json!({ "entries": [
            { "id": "a1", "title": "One More Time", "channel": "Daft Punk", "duration": 320.0 },
            { "id": "a2", "title": "No channel", "uploader": "Up" },
            { "id": "", "title": "skipped" },
            { "id": "a3" }
        ]});
        let r = parse_yt_dlp_results(&data);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].artist.as_deref(), Some("Daft Punk"));
        assert_eq!(r[0].duration, Some(320.0));
        assert_eq!(r[0].thumbnail.as_deref(), Some("https://i.ytimg.com/vi/a1/mqdefault.jpg"));
        assert_eq!(r[1].artist.as_deref(), Some("Up"));
        assert_eq!(r[1].duration, None);
    }

    #[test]
    fn yt_music_results() {
        let row = |id: &str, title: &str, second: &str| {
            json!({ "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": id },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": title }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": second }] } } }
                ],
                "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                    { "url": "small" }, { "url": "big" }
                ] } } }
            }})
        };
        let data = json!({ "contents": { "deep": [
            row("v1", "Digital Love", "Daft Punk • Discovery • 4:58"),
            { "nested": row("v2", "Untitled", "Someone") },
            row("", "No id", "x")
        ]}});
        let r = parse_yt_music_results(&data);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].artist.as_deref(), Some("Daft Punk"));
        assert_eq!(r[0].album.as_deref(), Some("Discovery"));
        assert_eq!(r[0].duration, Some(298.0));
        assert_eq!(r[0].thumbnail.as_deref(), Some("big"));
        assert_eq!(r[1].artist.as_deref(), Some("Someone"));
        assert_eq!(r[1].album, None);
        assert_eq!(r[1].duration, None);
    }
}
