use futures_util::StreamExt;
use serde::Deserialize;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/elme613/yt-dl-iced/releases/latest";
const ASSET_NAME: &str = "yt-dl-iced.exe";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Progress { percent: f32, detail: String },
    Finished(Result<(), String>),
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

fn old_exe_path(exe: &std::path::Path) -> PathBuf {
    let mut name = exe.as_os_str().to_os_string();
    name.push(".old");
    PathBuf::from(name)
}

pub fn parse_version(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch_raw = parts.next().unwrap_or("0");
    let patch = patch_raw
        .split(['-', '+'])
        .next()
        .unwrap_or("0")
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

pub async fn check_for_update() -> Option<UpdateInfo> {
    let client = reqwest::Client::builder()
        .user_agent(format!("yt-dl-iced/{CURRENT_VERSION}"))
        .build()
        .ok()?;

    let resp = client.get(LATEST_RELEASE_API).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let release: GithubRelease = resp.json().await.ok()?;
    if !is_newer_version(CURRENT_VERSION, &release.tag_name) {
        return None;
    }

    let asset = release.assets.into_iter().find(|a| a.name == ASSET_NAME)?;
    Some(UpdateInfo {
        version: release.tag_name,
        download_url: asset.browser_download_url,
    })
}

pub async fn download_and_apply_update(
    info: UpdateInfo,
    mut on_event: impl FnMut(UpdateEvent) + Send,
) {
    let current_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            on_event(UpdateEvent::Finished(Err(format!(
                "実行ファイルのパス取得に失敗しました: {e}"
            ))));
            return;
        }
    };

    let client = match reqwest::Client::builder()
        .user_agent(format!("yt-dl-iced/{CURRENT_VERSION}"))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            on_event(UpdateEvent::Finished(Err(format!(
                "HTTPクライアントの初期化に失敗しました: {e}"
            ))));
            return;
        }
    };

    let response = match client.get(&info.download_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            on_event(UpdateEvent::Finished(Err(format!(
                "更新ファイルの取得に失敗しました ({})",
                r.status()
            ))));
            return;
        }
        Err(e) => {
            on_event(UpdateEvent::Finished(Err(format!(
                "接続エラー: {e}"
            ))));
            return;
        }
    };

    let total_bytes = response.content_length().unwrap_or(0);
    let mut temp_path = current_exe.as_os_str().to_os_string();
    temp_path.push(".new");
    let temp_exe = PathBuf::from(temp_path);

    let mut file = match tokio::fs::File::create(&temp_exe).await {
        Ok(f) => f,
        Err(e) => {
            on_event(UpdateEvent::Finished(Err(format!(
                "更新ファイルの作成に失敗しました: {e}"
            ))));
            return;
        }
    };

    let mut downloaded: u64 = 0;
    let mut last_percent: f32 = -1.0;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = match chunk {
            Ok(b) => b,
            Err(e) => {
                let _ = tokio::fs::remove_file(&temp_exe).await;
                on_event(UpdateEvent::Finished(Err(format!("受信エラー: {e}"))));
                return;
            }
        };

        if let Err(e) = file.write_all(&bytes).await {
            let _ = tokio::fs::remove_file(&temp_exe).await;
            on_event(UpdateEvent::Finished(Err(format!(
                "書き込みエラー: {e}"
            ))));
            return;
        }

        downloaded += bytes.len() as u64;
        if total_bytes > 0 {
            let percent = ((downloaded as f64 / total_bytes as f64) * 100.0) as f32;
            if percent - last_percent >= 1.0 || downloaded == total_bytes {
                last_percent = percent;
                on_event(UpdateEvent::Progress {
                    percent: percent.clamp(0.0, 100.0),
                    detail: format!(
                        "{:.1} / {:.1} MB",
                        downloaded as f64 / 1_048_576.0,
                        total_bytes as f64 / 1_048_576.0
                    ),
                });
            }
        }
    }

    if let Err(e) = file.flush().await {
        let _ = tokio::fs::remove_file(&temp_exe).await;
        on_event(UpdateEvent::Finished(Err(format!(
            "フラッシュエラー: {e}"
        ))));
        return;
    }
    drop(file);

    // Windows allows renaming a currently running executable.
    let old_exe = old_exe_path(&current_exe);
    if old_exe.exists() {
        let _ = tokio::fs::remove_file(&old_exe).await;
    }

    if let Err(e) = tokio::fs::rename(&current_exe, &old_exe).await {
        let _ = tokio::fs::remove_file(&temp_exe).await;
        on_event(UpdateEvent::Finished(Err(format!(
            "旧バージョンの退避に失敗しました: {e}"
        ))));
        return;
    }

    if let Err(e) = tokio::fs::rename(&temp_exe, &current_exe).await {
        let _ = tokio::fs::rename(&old_exe, &current_exe).await;
        on_event(UpdateEvent::Finished(Err(format!(
            "新バージョンの配置に失敗しました: {e}"
        ))));
        return;
    }

    match std::process::Command::new(&current_exe).spawn() {
        Ok(_) => {
            on_event(UpdateEvent::Finished(Ok(())));
            std::process::exit(0);
        }
        Err(e) => on_event(UpdateEvent::Finished(Err(format!(
            "再起動に失敗しました（手動で起動してください）: {e}"
        )))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("1.10.3"), Some((1, 10, 3)));
        assert_eq!(parse_version("v1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("invalid"), None);
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer_version("0.2.0", "v0.3.0"));
        assert!(is_newer_version("0.2.0", "v0.2.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
    }
}
