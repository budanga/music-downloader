//! Port of YtDlpWrapper.ts: runs the yt-dlp executable.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;

use super::types::YtDlpMetadata;
use crate::error::{Error, Result};

const NOT_FOUND: &str = "yt-dlp not found. Please install it or set the correct path in Settings.";

/// A command that never opens a console window (the app has no console of its own)
pub fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Kills a process together with its children. The standalone yt-dlp.exe is a launcher
/// that runs the real downloader (and ffmpeg) as children; killing only the launcher
/// would leave the download running.
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let result = command("taskkill").args(["/pid", &pid.to_string(), "/T", "/F"]).status();
    #[cfg(not(windows))]
    let result = command("kill").args(["-9", &pid.to_string()]).status();
    if let Err(e) = result {
        eprintln!("Failed to kill process {pid}: {e}");
    }
}

/// Download progress parsed from one yt-dlp output line
#[derive(Debug, PartialEq)]
pub struct Progress {
    pub percent: f64,
    pub speed: String,
    pub eta: String,
}

/// `[download]  42.3% of 3.21MiB at 1.50MiB/s ETA 00:02`
pub fn parse_progress(line: &str) -> Option<Progress> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[download\]\s+([\d.]+)%.*?at\s+([\d.]+\s*\w+/s).*?ETA\s+([\d:]+)").unwrap()
    });
    if line.contains("has already been downloaded") {
        return Some(Progress { percent: 100.0, speed: "0 KiB/s".into(), eta: "0:00".into() });
    }
    let caps = RE.captures(line)?;
    Some(Progress {
        percent: caps[1].parse().ok()?,
        speed: caps[2].to_string(),
        eta: caps[3].to_string(),
    })
}

pub struct YtDlp {
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
}

impl YtDlp {
    pub fn new(ytdlp_path: &str, ffmpeg_path: &str) -> Self {
        YtDlp { ytdlp_path: ytdlp_path.into(), ffmpeg_path: ffmpeg_path.into() }
    }

    fn spawn(&self, args: &[&str], stderr: Stdio) -> Result<Child> {
        command(&self.ytdlp_path)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| Error::msg(format!("Failed to start yt-dlp: {e}")))
    }

    /// Runs yt-dlp to completion and returns its stdout. `on_spawn` receives the pid
    /// so the caller can kill it (pause/cancel).
    fn run_json(&self, args: &[&str], on_spawn: &dyn Fn(u32)) -> Result<String> {
        let child = self.spawn(args, Stdio::null())?;
        on_spawn(child.id());
        let output = child.wait_with_output()?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if !output.status.success() && stdout.trim().is_empty() {
            return Err(Error::msg(format!(
                "yt-dlp exited with code {}",
                output.status.code().map_or("null".into(), |c| c.to_string())
            )));
        }
        Ok(stdout)
    }

    /// Metadata of a single video, without downloading it
    pub fn get_metadata(&self, url: &str, on_spawn: &dyn Fn(u32)) -> Result<YtDlpMetadata> {
        let out = self.run_json(
            &[
                "--dump-json", "--no-playlist", "--no-warnings", "--quiet", "--retries", "5",
                "--fragment-retries", "5", url,
            ],
            on_spawn,
        )?;
        let first = out.lines().find(|l| !l.trim().is_empty()).ok_or_else(|| {
            Error::msg("Failed to parse yt-dlp metadata: Error: No output from yt-dlp")
        })?;
        serde_json::from_str(first)
            .map_err(|e| Error::msg(format!("Failed to parse yt-dlp metadata: {e}")))
    }

    /// One entry per track of a playlist (flat: titles and ids, no per-video lookups)
    pub fn get_playlist_metadata(
        &self,
        url: &str,
        on_spawn: &dyn Fn(u32),
    ) -> Result<Vec<YtDlpMetadata>> {
        let out = self.run_json(
            &[
                "--dump-json", "--yes-playlist", "--no-warnings", "--quiet", "--flat-playlist",
                "--retries", "5", "--fragment-retries", "5", url,
            ],
            on_spawn,
        )?;
        out.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                serde_json::from_str(l)
                    .map_err(|e| Error::msg(format!("Failed to parse playlist metadata: {e}")))
            })
            .collect()
    }

    /// Downloads one track's audio into `output_dir`, calling `on_progress` as it goes.
    /// Blocks until yt-dlp exits; `on_spawn` receives the pid so it can be killed.
    pub fn download(
        &self,
        url: &str,
        output_dir: &Path,
        format: &str,
        quality: &str,
        on_spawn: &dyn Fn(u32),
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<()> {
        std::fs::create_dir_all(output_dir)?;
        let template = output_dir.join("%(artist)s - %(title)s [%(id)s].%(ext)s");
        let template = template.to_string_lossy();
        let audio_quality = if quality == "best" { "0".to_string() } else { quality.replace('k', "") };

        let mut child = self.spawn(
            &[
                "--no-playlist",
                "--extract-audio",
                "--audio-format",
                format,
                "--audio-quality",
                &audio_quality,
                "--embed-thumbnail",
                "--embed-metadata",
                "--add-metadata",
                "--parse-metadata",
                "description:(?P<meta_comment>)",
                "--ffmpeg-location",
                &self.ffmpeg_path,
                "--output",
                &template,
                "--newline",
                "--progress",
                "--no-warnings",
                "--retries",
                "5",
                "--fragment-retries",
                "5",
                url,
            ],
            Stdio::piped(),
        )?;
        on_spawn(child.id());

        // Drain stderr so yt-dlp never blocks on a full pipe
        if let Some(mut stderr) = child.stderr.take() {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = stderr.read_to_end(&mut buf);
                if !buf.is_empty() {
                    eprintln!("[yt-dlp stderr] {}", String::from_utf8_lossy(&buf));
                }
            });
        }

        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).split(b'\n').map_while(|l| l.ok()) {
                if let Some(p) = parse_progress(&String::from_utf8_lossy(&line)) {
                    on_progress(p);
                }
            }
        }

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::msg(match status.code() {
                Some(code) => format!("yt-dlp exited with code {code}"),
                None => "Aborted".to_string(),
            }))
        }
    }

    /// yt-dlp's version string
    pub fn check_availability(&self) -> Result<String> {
        let output = command(&self.ytdlp_path)
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .map_err(|_| Error::msg(NOT_FOUND))?;
        if !output.status.success() {
            return Err(Error::msg(NOT_FOUND));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Runs `yt-dlp -U`
    pub fn self_update(&self) -> Result<String> {
        let output = command(&self.ytdlp_path)
            .arg("-U")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Error::msg(e.to_string()))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if output.status.success() {
            Ok(text.trim().to_string())
        } else {
            Err(Error::msg(format!("yt-dlp update failed: {text}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines() {
        assert_eq!(
            parse_progress("[download]  42.3% of    3.21MiB at    1.50MiB/s ETA 00:02"),
            Some(Progress { percent: 42.3, speed: "1.50MiB/s".into(), eta: "00:02".into() })
        );
        assert_eq!(
            parse_progress("[download] 100.0% of 3.21MiB at 812.00KiB/s ETA 00:00"),
            Some(Progress { percent: 100.0, speed: "812.00KiB/s".into(), eta: "00:00".into() })
        );
        assert_eq!(
            parse_progress("[download] C:\\a\\x.mp3 has already been downloaded").map(|p| p.percent),
            Some(100.0)
        );
        assert_eq!(parse_progress("[download] Destination: x.webm"), None);
        assert_eq!(parse_progress("[ExtractAudio] Destination: x.mp3"), None);
    }

    #[test]
    fn metadata_parses_partial_json() {
        let m: YtDlpMetadata = serde_json::from_str(
            r#"{"id":"abc","title":"T","uploader":"U","duration":213.0,"release_year":2001,"extra":[1]}"#,
        )
        .unwrap();
        assert_eq!(m.id, "abc");
        assert_eq!(m.duration, Some(213.0));
        assert_eq!(m.release_year, Some(2001.0));
        assert_eq!(m.artist, None);
    }

    #[test]
    fn missing_executable_reports_not_found() {
        let y = YtDlp::new("definitely-not-a-real-yt-dlp.exe", "ffmpeg");
        assert_eq!(y.check_availability().unwrap_err().0, NOT_FOUND);
    }
}
