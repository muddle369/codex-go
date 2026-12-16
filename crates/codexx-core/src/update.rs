use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

pub const DEFAULT_REPOSITORY: &str = "muddle369/codex-go";
pub const DEFAULT_LATEST_JSON_URL: &str =
    "https://github.com/muddle369/codex-go/releases/latest/download/latest.json";
const UPDATE_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const UPDATE_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub body: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_summary: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub update_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInstall {
    pub release: Release,
    pub installer_path: PathBuf,
    pub launched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateDownload {
    pub release: Release,
    pub installer_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

pub fn update_download_directory(root: &Path, version: &str) -> anyhow::Result<PathBuf> {
    let segments = parse_version_tag(version)?;
    Ok(root.join(
        segments
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join("."),
    ))
}

pub fn cached_update_installer(root: &Path, version: &str, name: &str) -> Option<PathBuf> {
    let path = update_download_directory(root, version)
        .ok()?
        .join(safe_asset_name(name).ok()?);
    let path = validate_downloaded_installer(&path, root).ok()?;
    let metadata = path.metadata().ok()?;
    (metadata.is_file() && metadata.len() > 0).then_some(path)
}

pub fn parse_version_tag(value: &str) -> anyhow::Result<Vec<u64>> {
    let normalized = value.trim().trim_start_matches(['v', 'V']);
    let mut digits = String::new();
    for ch in normalized.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            digits.push(ch);
        } else {
            break;
        }
    }
    if digits.is_empty() {
        anyhow::bail!("Invalid version tag: {value}");
    }
    digits
        .split('.')
        .map(|part| part.parse::<u64>().map_err(Into::into))
        .collect()
}

pub fn is_newer_version(candidate: &str, current: &str) -> anyhow::Result<bool> {
    let mut left = parse_version_tag(candidate)?;
    let mut right = parse_version_tag(current)?;
    let len = left.len().max(right.len());
    left.resize(len, 0);
    right.resize(len, 0);
    Ok(left > right)
}

pub fn release_from_github_payload(payload: &Value) -> anyhow::Result<Release> {
    let version = payload
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("release payload missing tag_name"))?
        .to_string();
    let assets = payload
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|asset| {
            Some((
                asset.get("name")?.as_str()?.to_string(),
                asset.get("browser_download_url")?.as_str()?.to_string(),
            ))
        })
        .collect::<Vec<_>>();
    let selected = select_update_asset(&assets);
    Ok(Release {
        version,
        url: payload
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        body: payload
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        asset_name: selected.as_ref().map(|asset| asset.name.clone()),
        asset_url: selected.map(|asset| asset.browser_download_url),
    })
}

pub fn release_from_latest_json_payload(payload: &Value) -> anyhow::Result<Release> {
    let version = payload
        .get("version")
        .or_else(|| payload.get("tag_name"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("latest.json missing version"))?
        .to_string();
    let assets = payload
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|asset| {
            let name = asset.get("name")?.as_str()?.to_string();
            let url = asset
                .get("url")
                .or_else(|| asset.get("browser_download_url"))?
                .as_str()?
                .to_string();
            Some((name, url))
        })
        .collect::<Vec<_>>();
    let selected = select_update_asset(&assets);
    Ok(Release {
        version,
        url: payload
            .get("url")
            .or_else(|| payload.get("html_url"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        body: payload
            .get("body")
            .or_else(|| payload.get("release_summary"))
            .or_else(|| payload.get("notes"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        asset_name: selected.as_ref().map(|asset| asset.name.clone()),
        asset_url: selected.map(|asset| asset.browser_download_url),
    })
}

pub fn select_update_asset(assets: &[(String, String)]) -> Option<ReleaseAsset> {
    assets
        .iter()
        .find(|(name, url)| !url.trim().is_empty() && is_platform_asset(&name.to_ascii_lowercase()))
        .map(|(name, url)| ReleaseAsset {
            name: name.clone(),
            browser_download_url: url.clone(),
        })
}

pub async fn fetch_latest_release(latest_json_url: &str) -> anyhow::Result<Release> {
    let client = update_http_client()?;
    let payload = client
        .get(latest_json_url)
        .timeout(UPDATE_CHECK_TIMEOUT)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    release_from_latest_json_payload(&payload)
}

pub async fn check_for_update(current_version: &str) -> anyhow::Result<UpdateCheck> {
    let release = fetch_latest_release(DEFAULT_LATEST_JSON_URL).await?;
    let update_available = is_newer_version(&release.version, current_version)?;
    Ok(UpdateCheck {
        current_version: current_version.to_string(),
        latest_version: Some(release.version),
        release_summary: release.body,
        asset_name: release.asset_name,
        asset_url: release.asset_url,
        update_available,
    })
}

pub async fn perform_update(
    release: &Release,
    download_dir: &Path,
) -> anyhow::Result<UpdateInstall> {
    let downloaded = download_update(release, download_dir).await?;
    launch_installer(&downloaded.installer_path)?;
    let _ = crate::diagnostic_log::append_diagnostic_log(
        "update.launch.completed",
        json!({
            "version": downloaded.release.version,
            "assetName": downloaded.release.asset_name,
            "installerPath": downloaded.installer_path.to_string_lossy(),
        }),
    );
    Ok(UpdateInstall {
        release: downloaded.release,
        installer_path: downloaded.installer_path,
        launched: true,
    })
}

pub async fn download_update(
    release: &Release,
    download_dir: &Path,
) -> anyhow::Result<UpdateDownload> {
    download_update_with_progress(release, download_dir, |_| {}).await
}

pub async fn download_update_with_progress(
    release: &Release,
    download_dir: &Path,
    mut on_progress: impl FnMut(UpdateDownloadProgress),
) -> anyhow::Result<UpdateDownload> {
    let url = release
        .asset_url
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("没有可下载的 Release asset"))?;
    let name = release
        .asset_name
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("没有可下载的 Release asset"))?;
    let installer_path = download_dir.join(safe_asset_name(name)?);
    let _ = crate::diagnostic_log::append_diagnostic_log(
        "update.download.start",
        json!({
            "version": release.version,
            "assetName": release.asset_name,
            "assetUrl": url,
            "downloadTimeoutSeconds": UPDATE_DOWNLOAD_TIMEOUT.as_secs(),
        }),
    );
    let response = match update_http_client()?.get(url).send().await {
        Ok(response) => response,
        Err(error) => {
            let _ = crate::diagnostic_log::append_diagnostic_log(
                "update.download.failed",
                json!({ "version": release.version, "assetName": release.asset_name, "error": error.to_string() }),
            );
            return Err(anyhow::anyhow!("下载安装包失败：{error}"));
        }
    };
    let mut response = match response.error_for_status() {
        Ok(response) => response,
        Err(error) => {
            let _ = crate::diagnostic_log::append_diagnostic_log(
                "update.download.bad_status",
                json!({ "version": release.version, "assetName": release.asset_name, "error": error.to_string() }),
            );
            return Err(anyhow::anyhow!("下载安装包失败：{error}"));
        }
    };
    let total_bytes = response.content_length();
    let mut downloaded_bytes = 0;
    let result: anyhow::Result<()> = async {
        tokio::fs::create_dir_all(download_dir).await?;
        let (file, temporary_path) = tempfile::Builder::new()
            .prefix(".codexgo-update-")
            .suffix(".part")
            .tempfile_in(download_dir)?
            .into_parts();
        let mut file = tokio::fs::File::from_std(file);
        on_progress(UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes,
        });
        let mut last_progress = Instant::now();
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk).await?;
            downloaded_bytes += chunk.len() as u64;
            if last_progress.elapsed() >= Duration::from_millis(150) {
                on_progress(UpdateDownloadProgress {
                    downloaded_bytes,
                    total_bytes,
                });
                last_progress = Instant::now();
            }
        }
        anyhow::ensure!(downloaded_bytes > 0, "安装包为空");
        anyhow::ensure!(
            total_bytes.is_none_or(|total| total == downloaded_bytes),
            "安装包下载不完整"
        );
        file.flush().await?;
        drop(file);
        temporary_path.persist(&installer_path)?;
        Ok(())
    }
    .await;
    if let Err(error) = result {
        let _ = crate::diagnostic_log::append_diagnostic_log(
            "update.download.failed",
            json!({ "version": release.version, "assetName": release.asset_name, "bytes": downloaded_bytes, "error": format!("{error:#}") }),
        );
        return Err(error.context("下载或保存安装包失败"));
    }
    on_progress(UpdateDownloadProgress {
        downloaded_bytes,
        total_bytes,
    });
    let _ = crate::diagnostic_log::append_diagnostic_log(
        "update.download.completed",
        json!({
            "version": release.version,
            "assetName": release.asset_name,
            "bytes": downloaded_bytes,
            "installerPath": installer_path.to_string_lossy(),
        }),
    );
    Ok(UpdateDownload {
        release: release.clone(),
        installer_path,
    })
}

fn update_http_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(format!("CodexGO/{}", crate::version::VERSION))
        .connect_timeout(UPDATE_CONNECT_TIMEOUT)
        .timeout(UPDATE_DOWNLOAD_TIMEOUT)
        .build()?)
}

pub fn download_asset_to(
    release: &Release,
    bytes: &[u8],
    download_dir: &Path,
) -> anyhow::Result<PathBuf> {
    let name = release
        .asset_name
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("没有可下载的 Release asset"))?;
    let safe = safe_asset_name(name)?;
    std::fs::create_dir_all(download_dir)?;
    let path = download_dir.join(safe);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

pub fn safe_asset_name(name: &str) -> anyhow::Result<String> {
    if name.trim().is_empty() {
        anyhow::bail!("非法 Release asset 文件名: {name}");
    }
    let path = Path::new(name);
    if path.components().count() != 1 {
        anyhow::bail!("非法 Release asset 文件名: {name}");
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("非法 Release asset 文件名: {name}"))?;
    if file_name == "." || file_name == ".." {
        anyhow::bail!("非法 Release asset 文件名: {name}");
    }
    Ok(file_name.to_string())
}

fn is_platform_asset(name: &str) -> bool {
    if cfg!(target_os = "macos") {
        return is_macos_installer_asset(name) && is_native_arch_asset(name);
    }
    cfg!(windows) && is_windows_installer_asset(name) && is_native_arch_asset(name)
}

fn is_native_arch_asset(name: &str) -> bool {
    let native_arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => return false,
    };
    name.split(['-', '_', '.'])
        .find(|part| matches!(*part, "arm64" | "x64" | "x86"))
        .is_none_or(|arch| arch == native_arch)
}

fn is_windows_installer_asset(name: &str) -> bool {
    (name.contains("codexgo") || name.contains("codex-go"))
        && (name.ends_with(".msi")
            || name.ends_with("-setup.exe")
            || name.ends_with("_setup.exe")
            || name.ends_with("setup.exe")
            || name.ends_with("installer.exe"))
}

fn is_macos_installer_asset(name: &str) -> bool {
    (name.contains("codexgo") || name.contains("codex-go")) && name.ends_with(".dmg")
}

pub fn launch_installer(path: &Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        crate::windows_integration::open_path(path)
            .map_err(|error| anyhow::anyhow!("启动安装包失败：{error}"))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("打开 DMG 失败：{error}"))
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = path;
        anyhow::bail!("当前平台不支持启动安装包")
    }
}

pub fn validate_downloaded_installer(path: &Path, download_dir: &Path) -> anyhow::Result<PathBuf> {
    let download_dir = download_dir
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("更新目录不可用：{error}"))?;
    let path = path
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("安装包不存在或不可访问：{error}"))?;
    if !path.starts_with(&download_dir) {
        anyhow::bail!("安装包不在受信任的更新目录中");
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if cfg!(windows) && !is_windows_installer_asset(&name) {
        anyhow::bail!("当前文件不是受支持的 Windows 安装包");
    }
    if cfg!(target_os = "macos") && !is_macos_installer_asset(&name) {
        anyhow::bail!("当前文件不是受支持的 macOS DMG");
    }
    if cfg!(any(windows, target_os = "macos")) && !is_native_arch_asset(&name) {
        anyhow::bail!("安装包与当前架构不匹配");
    }
    Ok(path)
}

#[cfg(target_os = "macos")]
pub fn request_macos_codex_quit(debug_port: u16) -> anyhow::Result<()> {
    for process_id in crate::watcher::find_macos_codex_processes_for_debug_port(debug_port) {
        let _ = Command::new("kill")
            .args(["-TERM", &process_id.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    wait_for_macos_codex_exit(debug_port, std::time::Duration::from_secs(5));
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn force_quit_macos_codex(debug_port: u16) -> anyhow::Result<()> {
    for process_id in crate::watcher::find_macos_codex_processes_for_debug_port(debug_port) {
        let _ = Command::new("kill")
            .args(["-9", &process_id.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    wait_for_macos_codex_exit(debug_port, std::time::Duration::from_secs(3));
    if crate::watcher::find_macos_codex_processes_for_debug_port(debug_port).is_empty() {
        Ok(())
    } else {
        anyhow::bail!("强制关闭 Codex 失败，请手动退出后重试")
    }
}

#[cfg(target_os = "macos")]
fn wait_for_macos_codex_exit(debug_port: u16, timeout: std::time::Duration) {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if crate::watcher::find_macos_codex_processes_for_debug_port(debug_port).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
