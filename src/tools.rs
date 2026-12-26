use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_ZIP_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

#[derive(Debug, Clone)]
pub struct ResolvedTools {
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

impl ResolvedTools {
    pub fn is_complete(&self) -> bool {
        self.ytdlp.is_some() && self.ffmpeg.is_some()
    }

    pub fn ffmpeg_dir(&self) -> Option<PathBuf> {
        self.ffmpeg
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.to_path_buf())
    }
}

#[derive(Debug, Clone)]
pub enum SetupEvent {
    Progress {
        tool: &'static str,
        percent: f32,
        detail: String,
    },
    Log(String),
    Finished(Result<ResolvedTools, String>),
}

pub fn app_bin_dir() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("yt-dl-iced")
        .join("bin")
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

fn tool_filename(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

pub fn check_executable(path_or_name: &Path, version_arg: &str) -> bool {
    let mut cmd = std::process::Command::new(path_or_name);
    cmd.arg(version_arg)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn find_tool(name: &str, version_arg: &str) -> Option<PathBuf> {
    let file = tool_filename(name);

    // 1. Next to current executable
    if let Some(dir) = exe_dir() {
        let candidate = dir.join(&file);
        if candidate.is_file() && check_executable(&candidate, version_arg) {
            return Some(candidate);
        }
    }

    // 2. App-local bin directory (%LOCALAPPDATA%\yt-dl-iced\bin)
    let local_candidate = app_bin_dir().join(&file);
    if local_candidate.is_file() && check_executable(&local_candidate, version_arg) {
        return Some(local_candidate);
    }

    // 3. System PATH
    let path_name = PathBuf::from(name);
    if check_executable(&path_name, version_arg) {
        return Some(path_name);
    }

    None
}

pub fn detect_tools() -> ResolvedTools {
    ResolvedTools {
        ytdlp: find_tool("yt-dlp", "--version"),
        ffmpeg: find_tool("ffmpeg", "-version"),
    }
}

pub async fn ensure_tools(
    mut current: ResolvedTools,
    mut on_event: impl FnMut(SetupEvent) + Send,
) {
    let bin_dir = app_bin_dir();
    if let Err(e) = tokio::fs::create_dir_all(&bin_dir).await {
        on_event(SetupEvent::Finished(Err(format!(
            "ツール保存先フォルダの作成に失敗しました ({}): {e}",
            bin_dir.display()
        ))));
        return;
    }

    let client = match reqwest::Client::builder()
        .user_agent("yt-dl-iced/0.2.0")
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            on_event(SetupEvent::Finished(Err(format!(
                "HTTPクライアントの初期化に失敗しました: {e}"
            ))));
            return;
        }
    };

    if current.ytdlp.is_none() {
        let dest = bin_dir.join(tool_filename("yt-dlp"));
        on_event(SetupEvent::Log(
            "yt-dlp が見つからないため、自動でダウンロードします...".to_string(),
        ));
        match download_file(&client, YTDLP_URL, &dest, "yt-dlp", &mut on_event).await {
            Ok(()) => {
                on_event(SetupEvent::Log(format!(
                    "yt-dlp を導入しました: {}",
                    dest.display()
                )));
                current.ytdlp = Some(dest);
            }
            Err(e) => {
                on_event(SetupEvent::Finished(Err(format!(
                    "yt-dlp の自動ダウンロードに失敗しました: {e}"
                ))));
                return;
            }
        }
    }

    if current.ffmpeg.is_none() {
        let temp_zip = bin_dir.join("ffmpeg-download.zip");
        let ffmpeg_dest = bin_dir.join(tool_filename("ffmpeg"));
        on_event(SetupEvent::Log(
            "FFmpeg が見つからないため、自動でダウンロードします...".to_string(),
        ));

        if let Err(e) = download_file(
            &client,
            FFMPEG_ZIP_URL,
            &temp_zip,
            "FFmpeg",
            &mut on_event,
        )
        .await
        {
            let _ = tokio::fs::remove_file(&temp_zip).await;
            on_event(SetupEvent::Finished(Err(format!(
                "FFmpeg の自動ダウンロードに失敗しました: {e}"
            ))));
            return;
        }

        on_event(SetupEvent::Progress {
            tool: "FFmpeg",
            percent: 100.0,
            detail: "展開中...".to_string(),
        });
        on_event(SetupEvent::Log("FFmpeg を展開しています...".to_string()));

        let zip_path = temp_zip.clone();
        let target_dir = bin_dir.clone();
        let extract_result =
            tokio::task::spawn_blocking(move || extract_ffmpeg_binaries(&zip_path, &target_dir))
                .await;

        let _ = tokio::fs::remove_file(&temp_zip).await;

        match extract_result {
            Ok(Ok(())) if ffmpeg_dest.is_file() => {
                on_event(SetupEvent::Log(format!(
                    "FFmpeg を導入しました: {}",
                    ffmpeg_dest.display()
                )));
                current.ffmpeg = Some(ffmpeg_dest);
            }
            Ok(Ok(())) => {
                on_event(SetupEvent::Finished(Err(
                    "FFmpeg の展開後に実行ファイルが見つかりませんでした".to_string(),
                )));
                return;
            }
            Ok(Err(e)) => {
                on_event(SetupEvent::Finished(Err(format!(
                    "FFmpeg の展開に失敗しました: {e}"
                ))));
                return;
            }
            Err(e) => {
                on_event(SetupEvent::Finished(Err(format!(
                    "FFmpeg 展開タスクが中断されました: {e}"
                ))));
                return;
            }
        }
    }

    on_event(SetupEvent::Finished(Ok(current)));
}

async fn download_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    tool: &'static str,
    on_event: &mut impl FnMut(SetupEvent),
) -> Result<(), String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("接続エラー: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("HTTPエラー ({})", response.status()));
    }

    let total_bytes = response.content_length().unwrap_or(0);
    let temp_dest = dest.with_extension("part");
    let mut file = tokio::fs::File::create(&temp_dest)
        .await
        .map_err(|e| format!("ファイル作成エラー: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut last_percent: f32 = -1.0;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("受信エラー: {e}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|e| format!("書き込みエラー: {e}"))?;

        downloaded += bytes.len() as u64;
        if total_bytes > 0 {
            let percent = ((downloaded as f64 / total_bytes as f64) * 100.0) as f32;
            if percent - last_percent >= 0.5 || downloaded == total_bytes {
                last_percent = percent;
                on_event(SetupEvent::Progress {
                    tool,
                    percent: percent.clamp(0.0, 100.0),
                    detail: format!(
                        "{:.1} / {:.1} MB",
                        downloaded as f64 / 1_048_576.0,
                        total_bytes as f64 / 1_048_576.0
                    ),
                });
            }
        } else {
            on_event(SetupEvent::Progress {
                tool,
                percent: 0.0,
                detail: format!("{:.1} MB", downloaded as f64 / 1_048_576.0),
            });
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("フラッシュエラー: {e}"))?;
    drop(file);

    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&temp_dest, dest)
        .await
        .map_err(|e| format!("ファイル配置エラー: {e}"))?;

    Ok(())
}

fn extract_ffmpeg_binaries(zip_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    let wanted = ["ffmpeg.exe", "ffprobe.exe"];
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        if let Some(base) = wanted.iter().find(|&&w| name.ends_with(&format!("/bin/{w}"))) {
            let out_path = target_dir.join(base);
            let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}
