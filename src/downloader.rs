use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Mp4,
    Mp3,
    M4a,
}

impl OutputFormat {
    pub const ALL: [OutputFormat; 3] = [OutputFormat::Mp4, OutputFormat::Mp3, OutputFormat::M4a];

    pub fn is_audio_only(self) -> bool {
        matches!(self, OutputFormat::Mp3 | OutputFormat::M4a)
    }
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::Mp4 => write!(f, "MP4 (動画)"),
            OutputFormat::Mp3 => write!(f, "MP3 (音声)"),
            OutputFormat::M4a => write!(f, "M4A (音声)"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoQuality {
    Best,
    P1080,
    P720,
    P480,
}

impl VideoQuality {
    pub const ALL: [VideoQuality; 4] = [
        VideoQuality::Best,
        VideoQuality::P1080,
        VideoQuality::P720,
        VideoQuality::P480,
    ];

    fn format_selector(self) -> &'static str {
        match self {
            VideoQuality::Best => "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b",
            VideoQuality::P1080 => {
                "bv*[height<=1080][ext=mp4]+ba[ext=m4a]/b[height<=1080][ext=mp4]/bv*[height<=1080]+ba/b[height<=1080]"
            }
            VideoQuality::P720 => {
                "bv*[height<=720][ext=mp4]+ba[ext=m4a]/b[height<=720][ext=mp4]/bv*[height<=720]+ba/b[height<=720]"
            }
            VideoQuality::P480 => {
                "bv*[height<=480][ext=mp4]+ba[ext=m4a]/b[height<=480][ext=mp4]/bv*[height<=480]+ba/b[height<=480]"
            }
        }
    }
}

impl std::fmt::Display for VideoQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VideoQuality::Best => write!(f, "最高画質"),
            VideoQuality::P1080 => write!(f, "1080p"),
            VideoQuality::P720 => write!(f, "720p"),
            VideoQuality::P480 => write!(f, "480p"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub url: String,
    pub output_dir: PathBuf,
    pub format: OutputFormat,
    pub quality: VideoQuality,
    pub allow_playlist: bool,
    pub ytdlp_path: PathBuf,
    pub ffmpeg_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum ProgressEvent {
    Progress {
        percent: f32,
        speed: String,
        eta: String,
    },
    Destination(String),
    Log(String),
    Finished(Result<(), String>),
}

pub fn build_ytdlp_args(req: &DownloadRequest) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--no-color".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "-P".to_string(),
        req.output_dir.to_string_lossy().to_string(),
        "-o".to_string(),
        "%(title)s [%(id)s].%(ext)s".to_string(),
    ];

    if let Some(ffmpeg_dir) = &req.ffmpeg_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(ffmpeg_dir.to_string_lossy().to_string());
    }

    if req.allow_playlist {
        args.push("--yes-playlist".to_string());
    } else {
        args.push("--no-playlist".to_string());
    }

    match req.format {
        OutputFormat::Mp4 => {
            args.push("-f".to_string());
            args.push(req.quality.format_selector().to_string());
            args.push("--merge-output-format".to_string());
            args.push("mp4".to_string());
        }
        OutputFormat::Mp3 => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("mp3".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
        OutputFormat::M4a => {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push("m4a".to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
        }
    }

    args.push(req.url.trim().to_string());
    args
}

pub fn parse_ytdlp_line(line: &str) -> Option<ProgressEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix("[download]") {
        let rest = rest.trim();

        if let Some(dest) = rest.strip_prefix("Destination:") {
            return Some(ProgressEvent::Destination(dest.trim().to_string()));
        }

        if let Some(pct_idx) = rest.find('%') {
            let pct_str = rest[..pct_idx].trim();
            if let Ok(percent) = pct_str.parse::<f32>() {
                let speed = extract_field(rest, "at ", " ETA").unwrap_or_default();
                let eta = extract_field_after(rest, "ETA ").unwrap_or_default();
                return Some(ProgressEvent::Progress {
                    percent: percent.clamp(0.0, 100.0),
                    speed,
                    eta,
                });
            }
        }
    }

    Some(ProgressEvent::Log(trimmed.to_string()))
}

fn extract_field(text: &str, start_marker: &str, end_marker: &str) -> Option<String> {
    let start = text.find(start_marker)? + start_marker.len();
    let slice = &text[start..];
    let end = slice.find(end_marker).unwrap_or(slice.len());
    let value = slice[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn extract_field_after(text: &str, start_marker: &str) -> Option<String> {
    let start = text.find(start_marker)? + start_marker.len();
    let value = text[start..].split_whitespace().next()?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub async fn run_download(
    req: DownloadRequest,
    mut on_event: impl FnMut(ProgressEvent) + Send,
) {
    let args = build_ytdlp_args(&req);

    let mut cmd = Command::new(&req.ytdlp_path);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            on_event(ProgressEvent::Finished(Err(format!(
                "yt-dlp の起動に失敗しました（インストール・PATHを確認してください）: {e}"
            ))));
            return;
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(128);

    if let Some(out) = stdout {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx_out.send(line).await.is_err() {
                    break;
                }
            }
        });
    }

    if let Some(err) = stderr {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx_err.send(line).await.is_err() {
                    break;
                }
            }
        });
    }

    drop(tx);

    let mut last_error_line = String::new();
    while let Some(line) = rx.recv().await {
        if line.contains("ERROR:") {
            last_error_line = line.trim().to_string();
        }
        if let Some(event) = parse_ytdlp_line(&line) {
            on_event(event);
        }
    }

    match child.wait().await {
        Ok(status) if status.success() => on_event(ProgressEvent::Finished(Ok(()))),
        Ok(status) => {
            let msg = if last_error_line.is_empty() {
                format!("yt-dlp がエラーで終了しました ({status})")
            } else {
                last_error_line
            };
            on_event(ProgressEvent::Finished(Err(msg)));
        }
        Err(e) => on_event(ProgressEvent::Finished(Err(format!(
            "プロセス待機中にエラーが発生しました: {e}"
        )))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_line() {
        let line = "[download]  42.3% of   15.20MiB at    3.45MiB/s ETA 00:02";
        match parse_ytdlp_line(line) {
            Some(ProgressEvent::Progress {
                percent,
                speed,
                eta,
            }) => {
                assert!((percent - 42.3).abs() < 0.01);
                assert_eq!(speed, "3.45MiB/s");
                assert_eq!(eta, "00:02");
            }
            other => panic!("expected Progress, got {other:?}"),
        }
    }

    #[test]
    fn parses_destination_line() {
        let line = "[download] Destination: C:\\Users\\test\\Downloads\\video.mp4";
        match parse_ytdlp_line(line) {
            Some(ProgressEvent::Destination(path)) => {
                assert!(path.ends_with("video.mp4"));
            }
            other => panic!("expected Destination, got {other:?}"),
        }
    }

    #[test]
    fn builds_mp3_args() {
        let req = DownloadRequest {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            output_dir: PathBuf::from("C:\\Downloads"),
            format: OutputFormat::Mp3,
            quality: VideoQuality::Best,
            allow_playlist: false,
            ytdlp_path: PathBuf::from("yt-dlp"),
            ffmpeg_dir: Some(PathBuf::from("C:\\Tools\\ffmpeg")),
        };
        let args = build_ytdlp_args(&req);
        assert!(args.contains(&"-x".to_string()));
        assert!(args.contains(&"mp3".to_string()));
        assert!(args.contains(&"--no-playlist".to_string()));
        assert!(args.contains(&"--ffmpeg-location".to_string()));
    }
}
