//! `music://` protocol serving local audio files to the player (Electron's
//! registerFileProtocol in src/main/index.ts). On Windows the webview reaches it as
//! `http://music.localhost/<percent-encoded absolute path>` (convertFileSrc).
//!
//! Supports Range requests so seeking works, and answers with
//! Access-Control-Allow-Origin so the spectrum analyser can read the samples.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use tauri::http::{header, Method, Request, Response, StatusCode};

/// Largest slice served per request: the player asks for the next one as it goes,
/// so a long file is never held in memory whole
const MAX_CHUNK: u64 = 2 * 1024 * 1024;

/// Audio types the player can open; anything else is refused
fn content_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "ogg" | "opus" => "audio/ogg",
        "webm" => "audio/webm",
        _ => return None,
    })
}

/// Absolute file path from the request URI path ("/C%3A%5CMusic%5Csong.mp3")
fn file_path(uri_path: &str) -> PathBuf {
    let decoded = percent_encoding::percent_decode_str(uri_path).decode_utf8_lossy();
    let trimmed = decoded.strip_prefix('/').unwrap_or(&decoded);
    // Electron-style URLs carried a "library/" host segment; accept it too
    PathBuf::from(trimmed.strip_prefix("library/").unwrap_or(trimmed))
}

/// Inclusive byte range requested by a `Range: bytes=...` header for a file of `len`
/// bytes, capped at MAX_CHUNK. `None` means the range can't be satisfied.
fn parse_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    // Only the first range of a multi-range request is served
    let spec = spec.split(',').next()?.trim();
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", "") => return None,
        // Suffix: the last N bytes
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            if n == 0 {
                return None;
            }
            (len.saturating_sub(n), len.checked_sub(1)?)
        }
        (start, "") => (start.parse().ok()?, len.checked_sub(1)?),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(len.checked_sub(1)?)),
    };
    if start > end || start >= len {
        return None;
    }
    Some((start, end.min(start + MAX_CHUNK - 1)))
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Vec::new())
        .unwrap()
}

pub fn handle(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if request.method() == Method::OPTIONS {
        return Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .body(Vec::new())
            .unwrap();
    }

    let path = file_path(request.uri().path());
    let Some(mime) = content_type(&path) else {
        return status(StatusCode::FORBIDDEN);
    };
    match serve(request, &path, mime) {
        Ok(response) => response,
        Err(_) => status(StatusCode::NOT_FOUND),
    }
}

fn serve(request: &Request<Vec<u8>>, path: &Path, mime: &str) -> std::io::Result<Response<Vec<u8>>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();

    let builder = Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "Content-Range, Content-Length, Accept-Ranges");

    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
    let (builder, start, end) = match range {
        Some(range) => {
            let Some((start, end)) = parse_range(range, len) else {
                return Ok(Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(Vec::new())
                    .unwrap());
            };
            let builder = builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
            (builder, start, end)
        }
        None if len == 0 => (builder.status(StatusCode::OK), 0, 0),
        None => (builder.status(StatusCode::OK), 0, len - 1),
    };

    let size = if len == 0 { 0 } else { end - start + 1 };
    let builder = builder.header(header::CONTENT_LENGTH, size);
    if request.method() == Method::HEAD || size == 0 {
        return Ok(builder.body(Vec::new()).unwrap());
    }

    let mut body = vec![0; size as usize];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut body)?;
    Ok(builder.body(body).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=900-5000", 1000), Some((900, 999)), "end clamps to the file");
        assert_eq!(parse_range("bytes=0-1, 5-6", 1000), Some((0, 1)), "first of several");
        assert_eq!(parse_range("bytes=1000-", 1000), None, "starts past the end");
        assert_eq!(parse_range("bytes=5-1", 1000), None);
        assert_eq!(parse_range("bytes=-0", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
        assert_eq!(parse_range("bytes=0-", 0), None, "empty file");
    }

    #[test]
    fn open_ranges_are_chunked() {
        let len = 10 * MAX_CHUNK;
        assert_eq!(parse_range("bytes=0-", len), Some((0, MAX_CHUNK - 1)));
        assert_eq!(parse_range("bytes=100-", len), Some((100, 100 + MAX_CHUNK - 1)));
    }

    #[test]
    fn paths_from_urls() {
        // What convertFileSrc produces for C:\Music\Daft Punk\One More Time.mp3
        assert_eq!(
            file_path("/C%3A%5CMusic%5CDaft%20Punk%5COne%20More%20Time.mp3"),
            PathBuf::from("C:\\Music\\Daft Punk\\One More Time.mp3")
        );
        assert_eq!(file_path("/library/C%3A%2Fa.mp3"), PathBuf::from("C:/a.mp3"));
        assert_eq!(file_path("/%C3%A9t%C3%A9.flac"), PathBuf::from("été.flac"));
    }

    #[test]
    fn only_audio_files() {
        assert_eq!(content_type(Path::new("a.MP3")), Some("audio/mpeg"));
        assert_eq!(content_type(Path::new("a.flac")), Some("audio/flac"));
        assert_eq!(content_type(Path::new("C:\\Windows\\win.ini")), None);
        assert_eq!(content_type(Path::new("noext")), None);
    }

    fn request(path: &str, range: Option<&str>) -> Request<Vec<u8>> {
        let mut b = Request::builder().uri(format!("http://music.localhost{path}"));
        if let Some(r) = range {
            b = b.header(header::RANGE, r);
        }
        b.body(Vec::new()).unwrap()
    }

    #[test]
    fn serves_partial_content() {
        let dir = std::env::temp_dir().join(format!("music-proto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.mp3");
        std::fs::write(&file, (0u8..=255).collect::<Vec<_>>()).unwrap();
        let encoded =
            percent_encoding::utf8_percent_encode(file.to_str().unwrap(), percent_encoding::NON_ALPHANUMERIC)
                .to_string();

        let full = handle(&request(&format!("/{encoded}"), None));
        assert_eq!(full.status(), StatusCode::OK);
        assert_eq!(full.body().len(), 256);
        assert_eq!(full.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");

        let part = handle(&request(&format!("/{encoded}"), Some("bytes=10-19")));
        assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(part.headers()[header::CONTENT_RANGE], "bytes 10-19/256");
        assert_eq!(part.body(), &(10u8..20).collect::<Vec<_>>());

        let bad = handle(&request(&format!("/{encoded}"), Some("bytes=300-")));
        assert_eq!(bad.status(), StatusCode::RANGE_NOT_SATISFIABLE);

        assert_eq!(handle(&request("/C%3A%5Cnope.mp3", None)).status(), StatusCode::NOT_FOUND);
        assert_eq!(handle(&request("/C%3A%5Ca.txt", None)).status(), StatusCode::FORBIDDEN);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
