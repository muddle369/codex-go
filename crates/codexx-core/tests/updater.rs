use codexx_core::update::{
    Release, UpdateDownloadProgress, cached_update_installer, download_asset_to,
    download_update_with_progress, is_newer_version, parse_version_tag,
    release_from_github_payload, release_from_latest_json_payload, safe_asset_name,
    select_update_asset, update_download_directory, validate_downloaded_installer,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn macos_installer_name() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "CodexGO-test-macos-arm64.dmg"
    } else {
        "CodexGO-test-macos-x64.dmg"
    }
}

#[test]
fn parse_version_tag_accepts_prefix_and_suffix() {
    assert_eq!(parse_version_tag("v1.2.3").unwrap(), vec![1, 2, 3]);
    assert_eq!(parse_version_tag("1.2.3").unwrap(), vec![1, 2, 3]);
    assert_eq!(parse_version_tag("v1.2.3-beta.1").unwrap(), vec![1, 2, 3]);
}

#[test]
fn version_comparison_uses_numeric_segments() {
    assert!(is_newer_version("v1.0.10", "1.0.4").unwrap());
    assert!(!is_newer_version("v1.0.4", "1.0.4").unwrap());
    assert!(!is_newer_version("v1.0.3", "1.0.4").unwrap());
}

#[test]
fn github_payload_selects_platform_installer() {
    let release = release_from_github_payload(&json!({
        "tag_name": "v1.0.9",
        "html_url": "https://github.com/muddle369/codex-go/releases/tag/v1.0.9",
        "body": "fixes",
        "assets": [
            {"name": "source.zip", "browser_download_url": "https://example.test/source.zip"},
            {"name": "codexx-manager.exe", "browser_download_url": "https://example.test/manager.exe"},
            {"name": "CodexGO-1.0.9-windows-x64-setup.exe", "browser_download_url": "https://example.test/setup.exe"},
            {"name": macos_installer_name(), "browser_download_url": "https://example.test/app.dmg"}
        ]
    }))
    .unwrap();

    assert_eq!(release.version, "v1.0.9");
    if cfg!(windows) {
        assert_eq!(
            release.asset_name.as_deref(),
            Some("CodexGO-1.0.9-windows-x64-setup.exe")
        );
    } else if cfg!(target_os = "macos") {
        assert_eq!(release.asset_name.as_deref(), Some(macos_installer_name()));
    } else {
        assert_eq!(release.asset_name.as_deref(), None);
    }
}

#[test]
fn latest_json_payload_selects_platform_installer_without_github_api_shape() {
    let release = release_from_latest_json_payload(&json!({
        "version": "v1.1.6",
        "url": "https://github.com/muddle369/codex-go/releases/tag/v1.1.6",
        "body": "静态更新描述",
        "assets": [
            {"name": "source.zip", "url": "https://example.test/source.zip"},
            {"name": "CodexGO-1.1.6-windows-x64-setup.exe", "url": "https://example.test/setup.exe"},
            {"name": macos_installer_name(), "url": "https://example.test/app.dmg"}
        ]
    }))
    .unwrap();

    assert_eq!(release.version, "v1.1.6");
    assert_eq!(release.body, "静态更新描述");
    if cfg!(windows) {
        assert_eq!(
            release.asset_name.as_deref(),
            Some("CodexGO-1.1.6-windows-x64-setup.exe")
        );
    } else if cfg!(target_os = "macos") {
        assert_eq!(release.asset_name.as_deref(), Some(macos_installer_name()));
    } else {
        assert_eq!(release.asset_name.as_deref(), None);
    }
}

#[test]
fn asset_selection_prefers_current_platform_artifacts() {
    let assets = vec![
        (
            "CodexGO.zip".to_string(),
            "https://example.test/source.zip".to_string(),
        ),
        (
            "codexx-manager.exe".to_string(),
            "https://example.test/manager.exe".to_string(),
        ),
        (
            "CodexGO-1.0.9-windows-x64-setup.exe".to_string(),
            "https://example.test/setup.exe".to_string(),
        ),
        (
            macos_installer_name().to_string(),
            "https://example.test/app.dmg".to_string(),
        ),
    ];

    if cfg!(windows) {
        let selected = select_update_asset(&assets).unwrap();
        assert_eq!(selected.name, "CodexGO-1.0.9-windows-x64-setup.exe");
    } else if cfg!(target_os = "macos") {
        let selected = select_update_asset(&assets).unwrap();
        assert_eq!(selected.name, macos_installer_name());
    } else {
        assert!(select_update_asset(&assets).is_none());
    }
}

#[test]
fn asset_selection_prefers_native_macos_architecture_when_wrong_arch_is_first() {
    let native_arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => panic!("unexpected macOS architecture in test: {other}"),
    };
    let other_arch = if native_arch == "x64" { "arm64" } else { "x64" };
    let assets = vec![
        (
            format!("CodexGO-1.0.9-macos-{other_arch}.dmg"),
            "https://example.test/wrong-arch.dmg".to_string(),
        ),
        (
            format!("CodexGO-1.0.9-macos-{native_arch}.dmg"),
            "https://example.test/native-arch.dmg".to_string(),
        ),
    ];

    if cfg!(target_os = "macos") {
        assert!(select_update_asset(&assets[..1]).is_none());
        let selected = select_update_asset(&assets).unwrap();
        assert!(
            selected.name.contains(&format!("-macos-{native_arch}.")),
            "macOS updater must select the native architecture DMG"
        );
    } else {
        assert!(select_update_asset(&assets).is_none());
    }
}

#[test]
fn safe_asset_name_rejects_path_traversal() {
    assert_eq!(safe_asset_name("pkg.zip").unwrap(), "pkg.zip");
    assert!(safe_asset_name("../pkg.zip").is_err());
    assert!(safe_asset_name("").is_err());
}

#[test]
fn download_asset_to_writes_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let release = Release {
        version: "v1.0.9".to_string(),
        url: "https://example.test".to_string(),
        body: "fixes".to_string(),
        asset_name: Some("pkg.zip".to_string()),
        asset_url: Some("https://example.test/pkg.zip".to_string()),
    };

    let path = download_asset_to(&release, b"abcdef", dir.path()).unwrap();

    assert_eq!(path, dir.path().join("pkg.zip"));
    assert_eq!(std::fs::read(path).unwrap(), b"abcdef");
}

#[tokio::test]
async fn download_progress_reports_written_bytes_with_or_without_total_size() {
    for (header, body, expected_total) in [
        ("Content-Length: 6", "abcdef", Some(6)),
        (
            "Transfer-Encoding: chunked",
            "3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n",
            None,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let release = serve_update_response(header, body).await;
        let mut progress = Vec::new();
        let result =
            download_update_with_progress(&release, dir.path(), |item| progress.push(item))
                .await
                .unwrap();

        assert_eq!(std::fs::read(result.installer_path).unwrap(), b"abcdef");
        assert_eq!(
            progress.first(),
            Some(&UpdateDownloadProgress {
                downloaded_bytes: 0,
                total_bytes: expected_total
            })
        );
        assert_eq!(
            progress.last(),
            Some(&UpdateDownloadProgress {
                downloaded_bytes: 6,
                total_bytes: expected_total
            })
        );
    }
}

#[tokio::test]
async fn interrupted_download_never_replaces_the_previous_installer() {
    let dir = tempfile::tempdir().unwrap();
    let release = serve_update_response("Content-Length: 6", "abc").await;
    let installer = download_asset_to(&release, b"previous", dir.path()).unwrap();

    assert!(
        download_update_with_progress(&release, dir.path(), |_| {})
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(installer).unwrap(), b"previous");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

async fn serve_update_response(header: &str, body: &str) -> Release {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let response = format!("HTTP/1.1 200 OK\r\n{header}\r\nConnection: close\r\n\r\n{body}");
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await.unwrap());
        }
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    Release {
        version: "v1.0.9".to_string(),
        url: String::new(),
        body: String::new(),
        asset_name: Some(platform_installer_name().to_string()),
        asset_url: Some(format!("http://{address}/installer")),
    }
}

#[test]
fn downloaded_installer_must_be_inside_update_directory() {
    let update_dir = tempfile::tempdir().unwrap();
    let outside_dir = tempfile::tempdir().unwrap();
    let installer = outside_dir.path().join(platform_installer_name());
    std::fs::write(&installer, b"installer").unwrap();

    assert!(validate_downloaded_installer(&installer, update_dir.path()).is_err());
}

#[test]
fn downloaded_installer_accepts_current_platform_package() {
    let update_dir = tempfile::tempdir().unwrap();
    let installer = update_dir.path().join(platform_installer_name());
    std::fs::write(&installer, b"installer").unwrap();

    assert_eq!(
        validate_downloaded_installer(&installer, update_dir.path()).unwrap(),
        installer.canonicalize().unwrap()
    );
}

#[test]
fn update_cache_reuses_only_a_completed_package_for_that_version() {
    let root = tempfile::tempdir().unwrap();
    let name = platform_installer_name();
    let directory = update_download_directory(root.path(), "v1.2.3").unwrap();
    std::fs::create_dir(&directory).unwrap();
    std::fs::write(directory.join(".codexgo-update-test.part"), b"partial").unwrap();
    assert!(cached_update_installer(root.path(), "v1.2.3", name).is_none());
    let installer = directory.join(name);
    std::fs::write(&installer, b"complete").unwrap();
    assert_eq!(
        cached_update_installer(root.path(), "1.2.3", name),
        Some(installer.canonicalize().unwrap())
    );
    assert!(cached_update_installer(root.path(), "1.2.4", name).is_none());
}

fn platform_installer_name() -> &'static str {
    if cfg!(windows) {
        "CodexGO-test-windows-x64-setup.exe"
    } else if cfg!(target_os = "macos") {
        macos_installer_name()
    } else {
        "CodexGO-test-installer.bin"
    }
}
