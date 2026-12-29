use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use codexx_core::install::SILENT_BINARY;
use codexx_core::models::{DeleteResult, SessionRef};
use codexx_core::script_market::{self, MarketScript, ScriptMarketManifest};
use codexx_core::settings::{
    BackendSettings, RelayMode, RelayProfile, RelayProtocol, SettingsStore,
};
use codexx_core::status::{LaunchStatus, StatusStore};
use codexx_core::user_scripts::UserScriptManager;
use codexx_core::zed_remote::{ZedOpenStrategy, ZedRemoteProject};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use tauri::Manager;

use crate::install::{self, InstallActionResult, InstallOptions};

#[derive(Debug, Clone, Serialize)]
pub struct CommandResult<T>
where
    T: Serialize,
{
    pub status: String,
    pub message: String,
    #[serde(flatten)]
    pub payload: T,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionPayload {
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PathState {
    pub status: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewPayload {
    pub codex_app: PathState,
    pub codex_version: Option<String>,
    pub silent_shortcut: PathState,
    pub management_shortcut: PathState,
    pub latest_launch: Option<LaunchStatus>,
    pub current_version: String,
    pub update_status: String,
    pub settings_path: String,
    pub logs_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsPayload {
    pub settings: BackendSettings,
    pub settings_path: String,
    pub user_scripts: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeMarketPayload {
    pub index_url: String,
    pub themes: Value,
}

const THEME_MARKET_INDEX_URL: &str =
    "https://raw.githubusercontent.com/muddle369/codex-go-themes/main/index.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSessionsPayload {
    pub db_path: String,
    pub db_paths: Vec<String>,
    pub sessions: Vec<codexx_data::LocalSession>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZedRemoteProjectsPayload {
    pub projects: Vec<ZedRemoteProject>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZedRemoteOpenPayload {
    pub url: String,
    pub strategy: ZedOpenStrategy,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLocalSessionRequest {
    pub session_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub db_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayPayload {
    pub authenticated: bool,
    pub auth_source: String,
    pub account_label: Option<String>,
    pub config_path: String,
    pub configured: bool,
    pub requires_openai_auth: bool,
    pub has_bearer_token: bool,
    pub backup_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayFilesPayload {
    pub config_path: String,
    pub auth_path: String,
    pub config_contents: String,
    pub auth_contents: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelaySwitchPayload {
    pub settings: BackendSettings,
    pub relay: RelayPayload,
    pub settings_path: String,
    pub user_scripts: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBackfillPayload {
    pub settings: BackendSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEntriesPayload {
    pub settings: BackendSettings,
    pub entries: codexx_core::relay_config::CodexContextEntries,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveContextEntriesPayload {
    pub entries: codexx_core::relay_config::CodexContextEntries,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginMaintenancePayload {
    pub report: codexx_core::plugin_maintenance::PluginMaintenanceReport,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpFormPayload {
    pub form: codexx_core::mcp_config::McpServerForm,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTomlPayload {
    pub toml_body: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpImportRequest {
    pub settings: BackendSettings,
    pub json: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpImportPreviewPayload {
    pub entries: Vec<codexx_core::mcp_config::McpJsonEntry>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractRelayCommonConfigPayload {
    pub common_config_contents: String,
    pub profile_config_contents: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayProfileTestPayload {
    pub http_status: u16,
    pub endpoint: String,
    pub response_preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayProfileModelsPayload {
    pub models: Vec<String>,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvConflictsPayload {
    pub conflicts: Vec<codexx_core::env_conflicts::EnvConflict>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveEnvConflictsRequest {
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveEnvConflictsPayload {
    pub removed: Vec<codexx_core::env_conflicts::EnvConflictRemoval>,
    pub backup_path: Option<String>,
    pub remaining: Vec<codexx_core::env_conflicts::EnvConflict>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRelayFileRequest {
    pub kind: String,
    pub contents: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackfillRelayProfileRequest {
    pub settings: BackendSettings,
    pub profile_id: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSettingsRequest {
    pub settings: BackendSettings,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEntryRequest {
    pub settings: BackendSettings,
    pub kind: String,
    pub id: String,
    pub toml_body: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextDeleteRequest {
    pub settings: BackendSettings,
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractRelayCommonConfigRequest {
    pub config_contents: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    #[serde(default)]
    pub app_path: String,
    #[serde(default = "default_debug_port")]
    pub debug_port: u16,
    #[serde(default = "default_helper_port")]
    pub helper_port: u16,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRequest {
    #[serde(default = "default_log_lines")]
    pub lines: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogsPayload {
    pub path: String,
    pub text: String,
    pub lines: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsPayload {
    pub report: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WatcherPayload {
    pub enabled: bool,
    pub disabled_flag: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptMarketPayload {
    pub market: Value,
    pub user_scripts: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsPayload {
    pub skills: Vec<codexx_core::skills::SkillEntry>,
    pub repos: Vec<codexx_core::skills::SkillRepo>,
    pub backups: Vec<codexx_core::skills::SkillBackup>,
    pub repo_errors: Vec<String>,
    pub skills_dir: String,
    pub codex_skills_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupPayload {
    pub show_update: bool,
    pub first_run: bool,
    pub launch_panel: bool,
    pub setup_completed: bool,
}

#[tauri::command]
pub fn load_grok_config() -> CommandResult<codexx_core::grok_config::GrokConfigPayload> {
    match codexx_core::grok_config::load_grok_config() {
        Ok(payload) => ok("Grok 配置已加载。", payload),
        Err(error) => failed(
            &format!("读取 Grok 配置失败：{error}"),
            empty_grok_config_payload(),
        ),
    }
}

#[tauri::command]
pub fn save_grok_config(
    request: codexx_core::grok_config::SaveGrokConfigRequest,
) -> CommandResult<codexx_core::grok_config::SaveGrokConfigResult> {
    let backup_root = codexx_core::paths::default_app_state_dir().join("backups");
    match codexx_core::grok_config::save_grok_config(&request, &backup_root) {
        Ok(payload) => ok("Grok 配置已保存。", payload),
        Err(error) => failed(
            &format!("保存 Grok 配置失败：{error}"),
            codexx_core::grok_config::SaveGrokConfigResult {
                config: empty_grok_config_payload(),
                backup_path: None,
            },
        ),
    }
}

fn empty_grok_config_payload() -> codexx_core::grok_config::GrokConfigPayload {
    let home = codexx_core::grok_config::default_grok_home_dir();
    codexx_core::grok_config::GrokConfigPayload {
        grok_home: home.to_string_lossy().to_string(),
        config_path: home.join("config.toml").to_string_lossy().to_string(),
        config_exists: false,
        cli_path: None,
        cli_installed: false,
        revision: String::new(),
        default_model: String::new(),
        models_base_url: String::new(),
        models: Vec::new(),
    }
}

#[tauri::command]
pub fn backend_version() -> CommandResult<VersionPayload> {
    ok(
        "后端版本已读取。",
        VersionPayload {
            version: codexx_core::version::VERSION.to_string(),
        },
    )
}

#[tauri::command]
pub fn startup_options() -> CommandResult<StartupPayload> {
    ok(
        "启动参数已读取。",
        StartupPayload {
            show_update: startup_should_show_update(),
            first_run: startup_is_first_run(),
            launch_panel: startup_is_launch_panel(),
            setup_completed: SettingsStore::default().setup_completed(),
        },
    )
}

pub fn startup_is_first_run() -> bool {
    !SettingsStore::default().setup_completed() || std::env::args().any(|arg| arg == "--first-run")
}

pub fn startup_is_launch_panel() -> bool {
    std::env::args().any(|arg| arg == "--launch-panel")
}

pub fn startup_should_show_update() -> bool {
    should_show_update(
        std::env::args(),
        std::env::var("CODEXX_SHOW_UPDATE").ok().as_deref(),
    )
}

#[tauri::command]
pub fn show_main_window(app: tauri::AppHandle) -> CommandResult<Value> {
    match set_main_window_visible(&app, true) {
        Ok(()) => ok("主窗口已显示。", json!({})),
        Err(error) => failed(&format!("显示主窗口失败：{error}"), json!({})),
    }
}

#[tauri::command]
pub fn hide_main_window(app: tauri::AppHandle) -> CommandResult<Value> {
    match set_main_window_visible(&app, false) {
        Ok(()) => ok("主窗口已隐藏。", json!({})),
        Err(error) => failed(&format!("隐藏主窗口失败：{error}"), json!({})),
    }
}

fn should_show_update<I, S>(args: I, env_value: Option<&str>) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--show-update") || env_value == Some("1")
}

fn set_main_window_visible<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    visible: bool,
) -> anyhow::Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| anyhow::anyhow!("找不到主窗口"))?;
    if visible {
        let _ = window.unminimize();
        window.show()?;
        window.set_focus()?;
    } else {
        window.hide()?;
    }
    Ok(())
}

#[tauri::command]
pub async fn load_overview() -> CommandResult<OverviewPayload> {
    let payload = tauri::async_runtime::spawn_blocking(load_overview_payload).await;
    let Ok((codex_app_path, entrypoints, latest_launch)) = payload else {
        return failed(
            "概览后台任务失败。",
            OverviewPayload {
                codex_app: path_state(None),
                codex_version: None,
                silent_shortcut: path_state(None),
                management_shortcut: path_state(None),
                latest_launch: None,
                current_version: codexx_core::version::VERSION.to_string(),
                update_status: "not_checked".to_string(),
                settings_path: codexx_core::paths::default_settings_path()
                    .to_string_lossy()
                    .to_string(),
                logs_path: codexx_core::paths::default_diagnostic_log_path()
                    .to_string_lossy()
                    .to_string(),
            },
        );
    };
    ok(
        "概览已加载。",
        OverviewPayload {
            codex_version: codex_app_path
                .as_deref()
                .and_then(codexx_core::app_paths::codex_app_version),
            codex_app: path_state(codex_app_path),
            silent_shortcut: shortcut_state(entrypoints.silent_shortcut),
            management_shortcut: shortcut_state(entrypoints.management_shortcut),
            latest_launch,
            current_version: codexx_core::version::VERSION.to_string(),
            update_status: "not_checked".to_string(),
            settings_path: codexx_core::paths::default_settings_path()
                .to_string_lossy()
                .to_string(),
            logs_path: codexx_core::paths::default_diagnostic_log_path()
                .to_string_lossy()
                .to_string(),
        },
    )
}

#[tauri::command]
pub fn launch_codex_plus(request: LaunchRequest) -> CommandResult<Value> {
    spawn_codex_plus_launch(request, "启动任务已在后台开始，可稍后查看概览状态。")
}

#[tauri::command]
pub fn restart_codex_plus(request: LaunchRequest) -> CommandResult<Value> {
    codexx_core::watcher::stop_launcher_processes_and_wait();
    codexx_core::watcher::stop_codex_processes_for_debug_port_and_wait(request.debug_port);
    spawn_codex_plus_launch(request, "Codex 已请求重启，启动任务正在后台运行。")
}

fn spawn_codex_plus_launch(request: LaunchRequest, accepted_message: &str) -> CommandResult<Value> {
    let debug_port = request.debug_port;
    let helper_port = request.helper_port;
    let _ = codexx_core::diagnostic_log::append_diagnostic_log(
        "manager.launch_requested",
        json!({
            "debug_port": debug_port,
            "helper_port": helper_port,
            "app_path": request.app_path.trim()
        }),
    );
    match spawn_silent_launcher(&request) {
        Ok(()) => CommandResult {
            status: "accepted".to_string(),
            message: accepted_message.to_string(),
            payload: json!({
                "debugPort": debug_port,
                "helperPort": helper_port
            }),
        },
        Err(error) => failed(
            &format!("启动静默入口失败：{error}"),
            json!({
                "debugPort": debug_port,
                "helperPort": helper_port
            }),
        ),
    }
}

fn spawn_silent_launcher(request: &LaunchRequest) -> anyhow::Result<()> {
    let launcher = codexx_core::install::companion_binary_path(SILENT_BINARY);
    let mut command = std::process::Command::new(&launcher);
    command.arg("--launch-now");
    if !request.app_path.trim().is_empty() {
        command.arg("--app-path").arg(request.app_path.trim());
    }
    command
        .arg("--debug-port")
        .arg(request.debug_port.to_string())
        .arg("--helper-port")
        .arg(request.helper_port.to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("无法启动 {}：{error}", launcher.to_string_lossy()))
}

#[tauri::command]
pub fn load_settings() -> CommandResult<SettingsPayload> {
    settings_payload("设置已加载。", "设置读取失败")
}

#[tauri::command]
pub fn save_settings(settings: BackendSettings) -> CommandResult<SettingsPayload> {
    let settings = normalize_settings_before_save(settings);
    match SettingsStore::default().save(&settings) {
        Ok(()) => {
            let wrapper_message = refresh_cli_wrapper_after_settings_save(&settings);
            settings_payload(
                &format!("设置已保存。{wrapper_message}"),
                "设置保存后重新读取失败",
            )
        }
        Err(error) => failed(
            &format!("保存设置失败：{error}"),
            SettingsPayload {
                settings,
                settings_path: codexx_core::paths::default_settings_path()
                    .to_string_lossy()
                    .to_string(),
                user_scripts: user_script_inventory(),
            },
        ),
    }
}

#[tauri::command]
pub fn list_local_sessions() -> CommandResult<LocalSessionsPayload> {
    let home = codexx_core::codex_sqlite::default_codex_home_dir();
    let db_paths = codexx_core::codex_sqlite::codex_session_db_paths_from_home(&home);
    let mut sessions = Vec::new();
    let mut errors = Vec::new();
    for db_path in &db_paths {
        let adapter = local_session_adapter(db_path);
        match adapter.list_local_sessions() {
            Ok(mut items) => sessions.append(&mut items),
            Err(error) if db_path.exists() => {
                errors.push(format!("{}: {error}", db_path.to_string_lossy()));
            }
            Err(_) => {}
        }
    }
    sessions.sort_by(|left, right| {
        right
            .updated_at_ms
            .cmp(&left.updated_at_ms)
            .then_with(|| right.id.cmp(&left.id))
    });
    let mut seen_session_ids = std::collections::HashSet::new();
    sessions.retain(|session| seen_session_ids.insert(session.id.clone()));
    let payload = LocalSessionsPayload {
        db_path: db_paths
            .first()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default(),
        db_paths: db_paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        sessions,
    };
    if errors.is_empty() {
        ok(
            &format!("已读取 {} 个本地会话。", payload.sessions.len()),
            payload,
        )
    } else {
        failed(
            &format!("读取部分本地会话失败：{}", errors.join("; ")),
            payload,
        )
    }
}

#[tauri::command]
pub fn list_zed_remote_projects() -> CommandResult<ZedRemoteProjectsPayload> {
    let result = codexx_core::zed_remote::list_zed_remote_projects_response(&json!({}));
    if result.get("status").and_then(Value::as_str) == Some("ok") {
        let projects = serde_json::from_value::<Vec<ZedRemoteProject>>(
            result
                .get("projects")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new())),
        )
        .unwrap_or_default();
        return ok(
            &format!("已读取 {} 个 Zed 远程项目。", projects.len()),
            ZedRemoteProjectsPayload { projects },
        );
    }
    failed(
        result
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("读取 Zed 远程项目失败。"),
        ZedRemoteProjectsPayload {
            projects: Vec::new(),
        },
    )
}

#[tauri::command]
pub fn open_zed_remote(payload: Value) -> CommandResult<ZedRemoteOpenPayload> {
    let result = codexx_core::zed_remote::open_zed_remote(&payload);
    let strategy = result
        .get("strategy")
        .cloned()
        .and_then(|value| serde_json::from_value::<ZedOpenStrategy>(value).ok())
        .unwrap_or_default();
    let url = result
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if result.get("status").and_then(Value::as_str) == Some("ok") {
        return ok(
            "已在 Zed Remote 打开项目。",
            ZedRemoteOpenPayload { url, strategy },
        );
    }
    failed(
        result
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("无法在 Zed Remote 打开项目。"),
        ZedRemoteOpenPayload { url, strategy },
    )
}

#[tauri::command]
pub fn forget_zed_remote_project(id: String) -> CommandResult<ZedRemoteProjectsPayload> {
    let result = codexx_core::zed_remote::forget_zed_remote_project_response(&json!({ "id": id }));
    if result.get("status").and_then(Value::as_str) != Some("ok") {
        return failed(
            result
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("移除 Zed 远程项目失败。"),
            ZedRemoteProjectsPayload {
                projects: Vec::new(),
            },
        );
    }
    list_zed_remote_projects()
}

#[tauri::command]
pub fn delete_local_session(request: DeleteLocalSessionRequest) -> CommandResult<DeleteResult> {
    let session_id = request.session_id.trim();
    if session_id.is_empty() {
        return failed(
            "会话 ID 不能为空。",
            DeleteResult {
                status: codexx_core::models::DeleteStatus::Failed,
                session_id: String::new(),
                message: "会话 ID 不能为空。".to_string(),
                undo_token: None,
                backup_path: None,
            },
        );
    }
    let session = SessionRef {
        session_id: session_id.to_string(),
        title: request.title,
    };
    let mut candidate_paths = Vec::new();
    if let Some(path) = request.db_path.as_deref() {
        let path = PathBuf::from(path);
        if !candidate_paths.iter().any(|candidate| candidate == &path) {
            candidate_paths.push(path);
        }
    }
    for path in codexx_core::codex_sqlite::codex_session_db_paths_from_home(
        &codexx_core::codex_sqlite::default_codex_home_dir(),
    ) {
        if !candidate_paths.iter().any(|candidate| candidate == &path) {
            candidate_paths.push(path);
        }
    }
    log_manager_event(
        "manager.delete_local_session.start",
        json!({
            "session_id": session_id,
            "title": session.title,
            "requested_db_path": request.db_path,
            "candidate_paths": candidate_paths
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
        }),
    );
    let result = codexx_data::delete_local_from_paths(
        candidate_paths.clone(),
        codexx_data::BackupStore::new(codexx_core::paths::default_app_state_dir().join("backups")),
        &session,
    );
    log_manager_event(
        "manager.delete_local_session.finish",
        json!({
            "session_id": session_id,
            "final_status": format!("{:?}", result.status),
            "final_message": result.message,
            "candidate_paths": candidate_paths
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
        }),
    );
    let status = if matches!(
        result.status,
        codexx_core::models::DeleteStatus::LocalDeleted
    ) {
        "ok"
    } else {
        "failed"
    };
    CommandResult {
        status: status.to_string(),
        message: result.message.clone(),
        payload: result,
    }
}

fn local_session_adapter(db_path: &Path) -> codexx_data::SQLiteStorageAdapter {
    codexx_data::SQLiteStorageAdapter::new(
        db_path,
        codexx_data::BackupStore::new(codexx_core::paths::default_app_state_dir().join("backups")),
    )
}

fn normalize_settings_before_save(mut settings: BackendSettings) -> BackendSettings {
    settings.setup_completed = true;
    if let Some(path) =
        codexx_core::app_paths::normalize_codex_app_path(Path::new(&settings.codex_app_path))
    {
        settings.codex_app_path = path.to_string_lossy().to_string();
    }
    settings.relay_common_config_contents =
        codexx_core::relay_config::sanitize_common_config_contents(
            &settings.relay_common_config_contents,
        );
    let (common_without_context, extracted_context) =
        split_relay_context_config_sections(&settings.relay_common_config_contents);
    settings.relay_common_config_contents = common_without_context;
    settings.relay_context_config_contents =
        relay_join_config_sections(&[&settings.relay_context_config_contents, &extracted_context]);
    settings.relay_context_config_contents =
        codexx_core::relay_config::sanitize_common_config_contents(
            &settings.relay_context_config_contents,
        );
    for profile in &mut settings.relay_profiles {
        if let Err(error) = codexx_core::relay_config::normalize_relay_profile_for_storage(profile)
        {
            log_manager_event(
                "manager.normalize_relay_profile_for_storage.failed",
                json!({
                    "profileId": profile.id,
                    "profileName": profile.name,
                    "error": error.to_string()
                }),
            );
        }
    }
    let common_config = relay_combined_common_config(&settings);
    if !common_config.trim().is_empty() {
        for profile in &mut settings.relay_profiles {
            if !profile.use_common_config || profile.config_contents.trim().is_empty() {
                continue;
            }
            match codexx_core::relay_config::strip_common_config_from_config(
                &profile.config_contents,
                &common_config,
            ) {
                Ok(stripped) => {
                    profile.config_contents =
                        strip_common_config_text_fallback(&stripped, &common_config);
                }
                Err(_) => {
                    profile.config_contents =
                        strip_common_config_text_fallback(&profile.config_contents, &common_config);
                }
            }
        }
    }
    settings.provider_sync_saved_providers =
        normalize_provider_sync_provider_list(settings.provider_sync_saved_providers);
    settings.provider_sync_manual_providers =
        normalize_provider_sync_provider_list(settings.provider_sync_manual_providers);
    settings.provider_sync_last_selected_provider = settings
        .provider_sync_last_selected_provider
        .trim()
        .to_string();
    settings
}

fn normalize_provider_sync_provider_list(values: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            result.push(trimmed.to_string());
        }
    }
    result.sort();
    result
}

fn relay_combined_common_config(settings: &BackendSettings) -> String {
    relay_join_config_sections(&[
        &settings.relay_common_config_contents,
        &settings.relay_context_config_contents,
    ])
}

fn relay_join_config_sections(sections: &[&str]) -> String {
    let sections = sections
        .iter()
        .map(|section| section.trim())
        .filter(|section| !section.is_empty())
        .collect::<Vec<_>>();
    if sections.is_empty() {
        String::new()
    } else {
        codexx_core::relay_config::normalize_config_text(&format!("{}\n", sections.join("\n\n")))
    }
}

fn split_relay_context_config_sections(config: &str) -> (String, String) {
    let mut common = Vec::new();
    let mut context = Vec::new();
    let mut in_context_table = false;

    for line in config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_context_table = trimmed.starts_with("[mcp_servers.")
                || trimmed.starts_with("[skills.")
                || trimmed.starts_with("[plugins.");
        }
        if in_context_table {
            context.push(line);
        } else {
            common.push(line);
        }
    }

    (
        relay_join_config_sections(&[&common.join("\n")]),
        relay_join_config_sections(&[&context.join("\n")]),
    )
}

fn strip_common_config_text_fallback(config_contents: &str, common_config: &str) -> String {
    let common = common_config_anchors(common_config);
    if common.root_keys.is_empty() && common.table_headers.is_empty() {
        return ensure_text_newline(config_contents.trim_end());
    }

    let mut kept = Vec::new();
    let mut skipping_table = false;
    let mut in_root_section = true;
    let mut removed_root_keys = std::collections::HashSet::new();
    let source_root_keys = toml_root_keys_before_first_table(config_contents);

    for line in config_contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_root_section = false;
            let header = trimmed.to_string();
            skipping_table = common.table_headers.contains(&header);
            if skipping_table {
                continue;
            }
        }

        if skipping_table {
            continue;
        }

        if in_root_section && let Some(key) = toml_key_from_line(trimmed) {
            if common.root_keys.contains(key) {
                let is_duplicate_common_key = removed_root_keys.contains(key)
                    || source_root_keys.contains(key)
                    || common.table_headers.contains("[features]")
                    || common
                        .table_headers
                        .contains("[marketplaces.openai-bundled]")
                    || common
                        .table_headers
                        .contains("[plugins.\"superpowers@openai-curated\"]");
                if is_duplicate_common_key {
                    removed_root_keys.insert(key.to_string());
                    continue;
                }
            }
        }

        kept.push(line);
    }

    ensure_text_newline(kept.join("\n").trim_end())
}

fn toml_root_keys_before_first_table(config_contents: &str) -> std::collections::HashSet<String> {
    let mut keys = std::collections::HashSet::new();
    for line in config_contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            break;
        }
        if let Some(key) = toml_key_from_line(trimmed) {
            keys.insert(key.to_string());
        }
    }
    keys
}

struct CommonConfigAnchors {
    root_keys: std::collections::HashSet<String>,
    table_headers: std::collections::HashSet<String>,
}

fn common_config_anchors(common_config: &str) -> CommonConfigAnchors {
    let mut root_keys = std::collections::HashSet::new();
    let mut table_headers = std::collections::HashSet::new();
    let mut in_table = false;

    for line in common_config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_table = true;
            table_headers.insert(trimmed.to_string());
            continue;
        }
        if !in_table {
            if let Some(key) = toml_key_from_line(trimmed) {
                root_keys.insert(key.to_string());
            }
        }
    }

    CommonConfigAnchors {
        root_keys,
        table_headers,
    }
}

fn toml_key_from_line(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, _) = trimmed.split_once('=')?;
    let key = key.trim();
    if key.is_empty() { None } else { Some(key) }
}

fn ensure_text_newline(value: &str) -> String {
    if value.trim().is_empty() {
        String::new()
    } else {
        format!("{}\n", value.trim_end())
    }
}

#[tauri::command]
pub async fn load_provider_sync_targets() -> CommandResult<Value> {
    let settings = SettingsStore::default().load().unwrap_or_default();
    let result =
        tauri::async_runtime::spawn_blocking(|| codexx_data::load_provider_sync_targets(None))
            .await
            .map_err(|error| anyhow::anyhow!("provider target discovery task failed: {error}"));
    match result {
        Ok(mut targets) => {
            let manual = settings
                .provider_sync_manual_providers
                .iter()
                .chain(settings.provider_sync_saved_providers.iter())
                .filter_map(|value| {
                    let trimmed = value.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                })
                .collect::<Vec<_>>();
            merge_manual_provider_sync_targets(&mut targets, &manual, &settings);
            ok(
                "Provider 同步目标已加载。",
                serde_json::to_value(targets).unwrap_or_else(|_| json!({})),
            )
        }
        Err(error) => failed(&format!("Provider 同步目标加载失败：{error}"), json!({})),
    }
}

fn merge_manual_provider_sync_targets(
    targets: &mut codexx_data::ProviderSyncTargetList,
    manual: &[String],
    settings: &BackendSettings,
) {
    for id in manual {
        if let Some(existing) = targets.targets.iter_mut().find(|target| target.id == *id) {
            if !existing
                .sources
                .contains(&codexx_data::ProviderSyncTargetSource::Manual)
            {
                existing
                    .sources
                    .push(codexx_data::ProviderSyncTargetSource::Manual);
                existing.sources.sort();
            }
            existing.is_manual = settings.provider_sync_manual_providers.contains(id);
            existing.is_saved = settings.provider_sync_saved_providers.contains(id);
        } else {
            targets.targets.push(codexx_data::ProviderSyncTargetOption {
                id: id.clone(),
                sources: vec![codexx_data::ProviderSyncTargetSource::Manual],
                is_current_provider: *id == targets.current_provider,
                is_manual: settings.provider_sync_manual_providers.contains(id),
                is_saved: settings.provider_sync_saved_providers.contains(id),
            });
        }
    }
    targets.targets.sort_by(|left, right| {
        right
            .is_current_provider
            .cmp(&left.is_current_provider)
            .then_with(|| left.id.cmp(&right.id))
    });
}

#[tauri::command]
pub async fn sync_providers_now(target_provider: Option<String>) -> CommandResult<Value> {
    let target_provider = target_provider
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let target_for_settings = target_provider.clone();
    let home = codexx_core::relay_config::default_codex_home_dir();
    codexx_core::codex_app_state::capture_app_state_snapshot_nonfatal(
        &home,
        "manager.sync_providers_now.before",
    );
    let result = tauri::async_runtime::spawn_blocking(move || {
        codexx_data::provider_sync::run_provider_sync_within_channel(None, target_provider.as_deref())
    })
    .await
    .map_err(|error| anyhow::anyhow!("provider sync task failed: {error}"));
    match result {
        Ok(sync) => {
            codexx_core::codex_app_state::sync_app_state_after_provider_switch_nonfatal(
                &home,
                "manager.sync_providers_now.after",
            );
            if is_success_sync_status(&sync.status) {
                persist_provider_sync_selection(
                    target_for_settings
                        .as_deref()
                        .unwrap_or(&sync.target_provider),
                );
            }
            ok(
                &format!(
                    "供应商已同步一次：{} 个会话文件，{} 行索引，跳过 {} 个占用文件。",
                    sync.changed_session_files,
                    sync.sqlite_rows_updated,
                    sync.skipped_locked_rollout_files.len()
                ),
                json!({
                    "syncStatus": sync.status,
                    "targetProvider": sync.target_provider,
                    "changedSessionFiles": sync.changed_session_files,
                    "skippedLockedRolloutFiles": sync.skipped_locked_rollout_files,
                    "sqliteRowsUpdated": sync.sqlite_rows_updated,
                    "sqliteProviderRowsUpdated": sync.sqlite_provider_rows_updated,
                    "sqliteUserEventRowsUpdated": sync.sqlite_user_event_rows_updated,
                    "sqliteCwdRowsUpdated": sync.sqlite_cwd_rows_updated,
                    "updatedWorkspaceRoots": sync.updated_workspace_roots,
                    "encryptedContentWarning": sync.encrypted_content_warning,
                    "backupDir": sync.backup_dir,
                    "syncMessage": sync.message,
                }),
            )
        }
        Err(error) => failed(&format!("供应商同步失败：{error}"), json!({})),
    }
}

fn is_success_sync_status(status: &codexx_data::ProviderSyncStatus) -> bool {
    matches!(status, codexx_data::ProviderSyncStatus::Synced)
}

fn persist_provider_sync_selection(provider: &str) {
    let trimmed = provider.trim();
    if trimmed.is_empty() {
        return;
    }
    let store = SettingsStore::default();
    let mut settings = store.load().unwrap_or_default();
    settings.provider_sync_last_selected_provider = trimmed.to_string();
    if !settings
        .provider_sync_saved_providers
        .iter()
        .any(|item| item == trimmed)
    {
        settings
            .provider_sync_saved_providers
            .push(trimmed.to_string());
    }
    settings.provider_sync_saved_providers =
        normalize_provider_sync_provider_list(settings.provider_sync_saved_providers);
    let _ = store.save(&settings);
}

#[tauri::command]
pub async fn refresh_script_market() -> CommandResult<ScriptMarketPayload> {
    match script_market::fetch_market_manifest(script_market::DEFAULT_MARKET_INDEX_URL).await {
        Ok(manifest) => ok(
            "脚本实验室已刷新。",
            script_market_payload_from_manifest(&manifest, "ok", "脚本实验室已刷新。"),
        ),
        Err(error) => failed(
            &format!("脚本实验室加载失败：{error}"),
            failed_script_market_payload(&format!("脚本实验室加载失败：{error}")),
        ),
    }
}

#[tauri::command]
pub async fn refresh_theme_market() -> CommandResult<ThemeMarketPayload> {
    let payload = |themes: Value| ThemeMarketPayload {
        index_url: THEME_MARKET_INDEX_URL.to_string(),
        themes,
    };
    match reqwest::get(THEME_MARKET_INDEX_URL).await {
        Ok(response) => match response.error_for_status() {
            Ok(response) => match response.json::<Value>().await {
                Ok(themes) => match validate_theme_market(&themes) {
                    Ok(()) => ok("主题市场已刷新。", payload(themes)),
                    Err(error) => failed(
                        &format!("主题市场清单校验失败：{error}"),
                        payload(json!({ "themes": [] })),
                    ),
                },
                Err(error) => failed(
                    &format!("主题市场清单解析失败：{error}"),
                    payload(json!({ "themes": [] })),
                ),
            },
            Err(error) => failed(
                &format!("主题市场加载失败：{error}"),
                payload(json!({ "themes": [] })),
            ),
        },
        Err(error) => failed(
            &format!("主题市场加载失败：{error}"),
            payload(json!({ "themes": [] })),
        ),
    }
}

#[tauri::command]
pub async fn install_theme(id: String) -> CommandResult<Value> {
    let id = id.trim().to_string();
    if id.is_empty() {
        return failed("主题 id 不能为空。", json!({"installed": false}));
    }
    let index = match reqwest::get(THEME_MARKET_INDEX_URL).await {
        Ok(response) => match response.error_for_status() {
            Ok(response) => match response.json::<Value>().await {
                Ok(value) => {
                    if let Err(error) = validate_theme_market(&value) {
                        return failed(
                            &format!("主题市场清单校验失败：{error}"),
                            json!({"installed": false}),
                        );
                    }
                    value
                }
                Err(error) => {
                    return failed(
                        &format!("主题清单解析失败：{error}"),
                        json!({"installed": false}),
                    );
                }
            },
            Err(error) => {
                return failed(
                    &format!("主题市场加载失败：{error}"),
                    json!({"installed": false}),
                );
            }
        },
        Err(error) => {
            return failed(
                &format!("主题市场加载失败：{error}"),
                json!({"installed": false}),
            );
        }
    };
    let Some(theme) = index
        .get("themes")
        .and_then(Value::as_array)
        .and_then(|themes| {
            themes
                .iter()
                .find(|theme| theme.get("id").and_then(Value::as_str) == Some(id.as_str()))
        })
    else {
        return failed("主题清单中未找到该主题。", json!({"installed": false}));
    };
    let Some(theme_url) = theme
        .get("theme_url")
        .or_else(|| theme.get("themeUrl"))
        .and_then(Value::as_str)
    else {
        return failed("该主题没有可下载地址。", json!({"installed": false}));
    };
    let body = match reqwest::get(theme_url).await {
        Ok(response) => match response.error_for_status() {
            Ok(response) => match response.bytes().await {
                Ok(bytes) => bytes,
                Err(error) => {
                    return failed(
                        &format!("主题下载失败：{error}"),
                        json!({"installed": false}),
                    );
                }
            },
            Err(error) => {
                return failed(
                    &format!("主题下载失败：{error}"),
                    json!({"installed": false}),
                );
            }
        },
        Err(error) => {
            return failed(
                &format!("主题下载失败：{error}"),
                json!({"installed": false}),
            );
        }
    };
    if let Some(expected_hash) = theme
        .get("theme_sha256")
        .or_else(|| theme.get("themeSha256"))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
    {
        if let Err(error) = verify_theme_hash(&body, expected_hash, "主题配置") {
            return failed(&error, json!({"installed": false}));
        }
    }
    let theme_json: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(error) => {
            return failed(
                &format!("主题配置解析失败：{error}"),
                json!({"installed": false}),
            );
        }
    };
    let theme_dir = codexx_core::paths::default_app_state_dir()
        .join("dream-skin/themes")
        .join(&id);
    if let Err(error) = fs::create_dir_all(&theme_dir) {
        return failed(
            &format!("主题目录创建失败：{error}"),
            json!({"installed": false}),
        );
    }
    let theme_path = theme_dir.join("theme.json");
    if let Err(error) = fs::write(&theme_path, &body) {
        return failed(
            &format!("主题保存失败：{error}"),
            json!({"installed": false}),
        );
    }

    let mut background_path = None;
    if let Some(image_url) = theme
        .get("image_url")
        .or_else(|| theme.get("imageUrl"))
        .and_then(Value::as_str)
    {
        let image_bytes = match reqwest::get(image_url).await {
            Ok(response) => match response.error_for_status() {
                Ok(response) => match response.bytes().await {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        return failed(
                            &format!("主题背景下载失败：{error}"),
                            json!({"installed": false}),
                        );
                    }
                },
                Err(error) => {
                    return failed(
                        &format!("主题背景下载失败：{error}"),
                        json!({"installed": false}),
                    );
                }
            },
            Err(error) => {
                return failed(
                    &format!("主题背景下载失败：{error}"),
                    json!({"installed": false}),
                );
            }
        };
        if let Some(expected_hash) = theme
            .get("image_sha256")
            .or_else(|| theme.get("imageSha256"))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        {
            if let Err(error) = verify_theme_hash(&image_bytes, expected_hash, "主题背景") {
                return failed(&error, json!({"installed": false}));
            }
        }
        let extension = Path::new(image_url.split('?').next().unwrap_or(image_url))
            .extension()
            .and_then(|value| value.to_str())
            .filter(|value| matches!(*value, "png" | "jpg" | "jpeg" | "webp"))
            .unwrap_or("png");
        let image_path = theme_dir.join(format!("image.{extension}"));
        if let Err(error) = fs::write(&image_path, image_bytes) {
            return failed(
                &format!("主题背景保存失败：{error}"),
                json!({"installed": false}),
            );
        }
        background_path = Some(image_path);
    }

    let mut runtime_theme = theme_json.clone();
    if let Some(theme_object) = runtime_theme.as_object_mut() {
        if let Some(version) = theme.get("version").and_then(Value::as_str) {
            theme_object.insert("packageVersion".to_string(), json!(version));
        }
        if let Some(license) = theme.get("license").and_then(Value::as_str) {
            theme_object.insert("packageLicense".to_string(), json!(license));
        }
        if !theme_object.contains_key("schemaVersion")
            && let Some(schema_version) = theme_object.get("schema_version").cloned()
        {
            theme_object.insert("schemaVersion".to_string(), schema_version);
        }
        if !theme_object.contains_key("colors") {
            let accent = theme_object
                .get("accent")
                .cloned()
                .unwrap_or_else(|| json!("#8b7cff"));
            let background = theme_object
                .get("background")
                .cloned()
                .unwrap_or_else(|| json!("#11121a"));
            let panel = theme_object
                .get("surface")
                .cloned()
                .unwrap_or_else(|| json!("#1b1c28"));
            let text = theme_object
                .get("text")
                .cloned()
                .unwrap_or_else(|| json!("#f4f4f5"));
            theme_object.insert(
                "colors".to_string(),
                json!({
                    "background": background,
                    "panel": panel,
                    "panelAlt": panel,
                    "accent": accent,
                    "accentAlt": accent,
                    "secondary": accent,
                    "highlight": accent,
                    "text": text,
                    "muted": text,
                    "line": accent,
                }),
            );
        }
    }

    let store = SettingsStore::default();
    let mut settings = store.load().unwrap_or_default();
    settings.codex_app_dream_skin_enabled = true;
    settings.codex_app_dream_skin_theme = theme_json
        .get("name")
        .or_else(|| theme.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    settings.codex_app_dream_skin_theme_config = runtime_theme;
    if let Some(path) = background_path.as_ref() {
        settings.codex_app_dream_skin_background_path = path.to_string_lossy().to_string();
    }
    settings.codex_app_dream_skin_accent = theme_json
        .get("accent")
        .or_else(|| {
            theme_json
                .get("colors")
                .and_then(|colors| colors.get("accent"))
        })
        .or_else(|| theme.get("accent"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if let Err(error) = store.save(&settings) {
        return failed(
            &format!("主题已下载，但设置保存失败：{error}"),
            json!({"installed": false, "id": id, "path": theme_path.to_string_lossy()}),
        );
    }

    ok(
        "主题已安装并启用，重新注入或重启 Codex 后生效。",
        json!({
            "installed": true,
            "id": id,
            "version": theme.get("version").and_then(Value::as_str).unwrap_or(""),
            "path": theme_path.to_string_lossy(),
            "backgroundPath": background_path.map(|path| path.to_string_lossy().to_string()),
            "accent": settings.codex_app_dream_skin_accent,
        }),
    )
}

fn validate_theme_market(index: &Value) -> anyhow::Result<()> {
    let themes = index
        .get("themes")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("缺少 themes 数组"))?;
    if themes.len() > 200 {
        anyhow::bail!("主题数量超过 200 个上限");
    }
    for theme in themes {
        let id = theme.get("id").and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() || id.len() > 128 || id.contains('/') || id.contains('\\') {
            anyhow::bail!("存在无效主题 id");
        }
        let theme_url = theme
            .get("theme_url")
            .or_else(|| theme.get("themeUrl"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !(theme_url.starts_with("https://") || theme_url.starts_with("http://")) {
            anyhow::bail!("主题 {id} 的下载地址无效");
        }
    }
    Ok(())
}

fn verify_theme_hash(bytes: &[u8], expected: &str, label: &str) -> Result<(), String> {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("{label}哈希格式无效。"));
    }
    let actual = format!("{:x}", Sha256::digest(bytes));
    if actual != expected {
        return Err(format!("{label}校验失败，文件可能已被替换。"));
    }
    Ok(())
}

#[tauri::command]
pub async fn test_stepwise_settings(settings: BackendSettings) -> CommandResult<Value> {
    match codexx_core::stepwise::test_connection(&settings).await {
        Ok(payload) => {
            let status = payload
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("ok");
            CommandResult {
                status: status.to_string(),
                message: if status == "ok" {
                    "Stepwise 连接测试完成。".to_string()
                } else {
                    payload
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("Stepwise 测试失败")
                        .to_string()
                },
                payload,
            }
        }
        Err(error) => failed(&format!("Stepwise 测试失败：{error}"), json!({"items":[]})),
    }
}

#[tauri::command]
pub async fn generate_stepwise(
    request: codexx_core::stepwise::StepwiseRequest,
) -> CommandResult<Value> {
    let settings = SettingsStore::default().load().unwrap_or_default();
    match codexx_core::stepwise::generate(request, &settings).await {
        Ok(payload) => {
            let status = payload
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("ok");
            CommandResult {
                status: status.to_string(),
                message: payload
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("Stepwise 建议已生成")
                    .to_string(),
                payload,
            }
        }
        Err(error) => failed(&format!("Stepwise 生成失败：{error}"), json!({"items":[]})),
    }
}

#[tauri::command]
pub fn inspect_relay_environment()
-> CommandResult<codexx_core::relay_environment::RelayEnvironmentReport> {
    let report = codexx_core::relay_environment::inspect_relay_environment();
    ok("中转环境检查完成。", report)
}

#[tauri::command]
pub async fn install_market_script(id: String) -> CommandResult<ScriptMarketPayload> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return failed(
            "脚本 id 不能为空。",
            failed_script_market_payload("脚本 id 不能为空。"),
        );
    }
    let manifest =
        match script_market::fetch_market_manifest(script_market::DEFAULT_MARKET_INDEX_URL).await {
            Ok(manifest) => manifest,
            Err(error) => {
                return failed(
                    &format!("脚本实验室加载失败：{error}"),
                    failed_script_market_payload(&format!("脚本实验室加载失败：{error}")),
                );
            }
        };
    let Some(script) = manifest.scripts.iter().find(|script| script.id == trimmed) else {
        return failed(
            "市场清单中未找到该脚本。",
            script_market_payload_from_manifest(&manifest, "failed", "市场清单中未找到该脚本。"),
        );
    };
    let manager = default_user_script_manager();
    match script_market::install_market_script(&manager, script).await {
        Ok(()) => ok(
            "脚本已安装。",
            script_market_payload_from_manifest(&manifest, "ok", "脚本已安装。"),
        ),
        Err(error) => failed(
            &format!("安装脚本失败：{error}"),
            script_market_payload_from_manifest(
                &manifest,
                "failed",
                &format!("安装脚本失败：{error}"),
            ),
        ),
    }
}

#[tauri::command]
pub fn set_user_script_enabled(key: String, enabled: bool) -> CommandResult<SettingsPayload> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return failed("脚本 key 不能为空。", fallback_settings_payload());
    }
    let manager = default_user_script_manager();
    match manager.set_script_enabled(trimmed, enabled) {
        Ok(_) => settings_payload(
            if enabled {
                "脚本已启用。"
            } else {
                "脚本已禁用。"
            },
            "脚本启停失败",
        ),
        Err(error) => failed(
            &format!("脚本启停失败：{error}"),
            fallback_settings_payload(),
        ),
    }
}

#[tauri::command]
pub fn delete_user_script(key: String) -> CommandResult<SettingsPayload> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return failed("脚本 key 不能为空。", fallback_settings_payload());
    }
    let manager = default_user_script_manager();
    match manager.delete_user_script(trimmed) {
        Ok(_) => settings_payload("脚本已删除。", "脚本删除失败"),
        Err(error) => failed(
            &format!("脚本删除失败：{error}"),
            fallback_settings_payload(),
        ),
    }
}

#[tauri::command]
pub async fn refresh_skill_catalog() -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    let repos = manager.list_repos();
    let mut remote = Vec::new();
    let mut repo_errors = Vec::new();

    for repo in repos.iter().filter(|repo| repo.enabled) {
        let cached = cached_repo_skills(&repo.key());
        match codexx_core::skills::fetch_repo_skills(repo, &cached).await {
            Ok(skills) => {
                store_repo_skills(&repo.key(), &skills);
                remote.extend(skills);
            }
            Err(error) => {
                repo_errors.push(format!("{}/{}：{error}", repo.owner, repo.name));
                // 拉不动就先用上一次的结果撑着，别让已知的 skill 从列表里消失
                remote.extend(cached.into_values());
            }
        }
    }

    let message = if repo_errors.is_empty() {
        "Skills 列表已刷新。".to_string()
    } else {
        format!("Skills 列表已刷新，{} 个仓库拉取失败。", repo_errors.len())
    };
    let payload = skills_payload(&manager, &remote, repo_errors);
    if payload.repo_errors.is_empty() {
        ok(&message, payload)
    } else {
        failed(&message, payload)
    }
}

/// 只读本地状态，不联网。切到 Skills 页时先用它把已装的列出来。
#[tauri::command]
pub fn list_installed_skills() -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    let remote = all_cached_repo_skills();
    ok(
        "已加载本地 Skills。",
        skills_payload(&manager, &remote, Vec::new()),
    )
}

#[tauri::command]
pub async fn install_skill(repo_key: String, id: String) -> CommandResult<SkillsPayload> {
    install_or_update_skill(&repo_key, &id, "Skill 已安装。", "安装 Skill 失败").await
}

#[tauri::command]
pub async fn update_skill(repo_key: String, id: String) -> CommandResult<SkillsPayload> {
    install_or_update_skill(&repo_key, &id, "Skill 已更新。", "更新 Skill 失败").await
}

async fn install_or_update_skill(
    repo_key: &str,
    id: &str,
    success_message: &str,
    failure_prefix: &str,
) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    let Some(repo) = codexx_core::skills::parse_repo_key(repo_key) else {
        return failed(
            &format!("{failure_prefix}：仓库标识无法解析（{repo_key}）。"),
            current_skills_payload(&manager),
        );
    };

    // 装之前重新拉一次树，拿到当前的 repo_path 和哈希，避免用陈旧缓存装错版本。
    let cached = cached_repo_skills(repo_key);
    let skills = match codexx_core::skills::fetch_repo_skills(&repo, &cached).await {
        Ok(skills) => {
            store_repo_skills(repo_key, &skills);
            skills
        }
        Err(error) => {
            return failed(
                &format!("{failure_prefix}：{error}"),
                current_skills_payload(&manager),
            );
        }
    };
    let Some(skill) = skills.iter().find(|skill| skill.id == id) else {
        return failed(
            &format!("{failure_prefix}：仓库里没有找到 {id}。"),
            current_skills_payload(&manager),
        );
    };

    let zip = match codexx_core::skills::download_repo_zip(&repo).await {
        Ok(bytes) => bytes,
        Err(error) => {
            return failed(
                &format!("{failure_prefix}：{error}"),
                current_skills_payload(&manager),
            );
        }
    };
    match manager.install_from_zip(skill, &zip) {
        Ok(_) => ok(success_message, current_skills_payload(&manager)),
        Err(error) => failed(
            &format!("{failure_prefix}：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn set_skill_enabled(id: String, enabled: bool) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.set_enabled(id.trim(), enabled) {
        Ok(()) => ok(
            if enabled {
                "Skill 已启用，下次对话生效。"
            } else {
                "Skill 已停用。"
            },
            current_skills_payload(&manager),
        ),
        Err(error) => failed(
            &format!("Skill 启停失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn uninstall_skill(id: String) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.uninstall(id.trim()) {
        Ok(_) => ok(
            "Skill 已卸载，源目录已备份，可随时恢复。",
            current_skills_payload(&manager),
        ),
        Err(error) => failed(
            &format!("卸载 Skill 失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn restore_skill_backup(backup_id: String) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.restore_backup(backup_id.trim()) {
        Ok(_) => ok("Skill 已从备份恢复。", current_skills_payload(&manager)),
        Err(error) => failed(
            &format!("从备份恢复失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn delete_skill_backup(backup_id: String) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.delete_backup(backup_id.trim()) {
        Ok(_) => ok("备份已删除。", current_skills_payload(&manager)),
        Err(error) => failed(
            &format!("删除备份失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn upsert_skill_repo(repo: codexx_core::skills::SkillRepo) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.upsert_repo(repo) {
        Ok(_) => ok("仓库源已保存。", current_skills_payload(&manager)),
        Err(error) => failed(
            &format!("保存仓库源失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

#[tauri::command]
pub fn delete_skill_repo(key: String) -> CommandResult<SkillsPayload> {
    let manager = default_skills_manager();
    match manager.delete_repo(key.trim()) {
        Ok(_) => {
            forget_repo_skills(key.trim());
            ok("仓库源已删除。", current_skills_payload(&manager))
        }
        Err(error) => failed(
            &format!("删除仓库源失败：{error}"),
            current_skills_payload(&manager),
        ),
    }
}

fn skills_payload(
    manager: &codexx_core::skills::SkillsManager,
    remote: &[codexx_core::skills::RemoteSkill],
    repo_errors: Vec<String>,
) -> SkillsPayload {
    SkillsPayload {
        skills: manager.merge_entries(remote),
        repos: manager.list_repos(),
        backups: manager.list_backups(),
        repo_errors,
        skills_dir: manager.source_dir().to_string_lossy().to_string(),
        codex_skills_dir: manager.linked_dir().to_string_lossy().to_string(),
    }
}

fn current_skills_payload(manager: &codexx_core::skills::SkillsManager) -> SkillsPayload {
    skills_payload(manager, &all_cached_repo_skills(), Vec::new())
}

fn default_skills_manager() -> codexx_core::skills::SkillsManager {
    codexx_core::skills::SkillsManager::new(
        codexx_core::paths::default_skills_source_dir(),
        codexx_core::paths::default_skill_backups_dir(),
        codexx_core::paths::default_skills_state_path(),
        codexx_core::codex_home::default_codex_home_dir(),
    )
}

/// 上一次成功拉取的远端清单，按仓库 key 存。
///
/// 两个用途：拉取时传给 `fetch_repo_skills` 跳过没变的 SKILL.md 请求；
/// 以及在只读命令里还原出完整视图，不必每次都联网。进程内缓存，重启即失效。
type RepoSkillCache = std::collections::HashMap<
    String,
    std::collections::BTreeMap<String, codexx_core::skills::RemoteSkill>,
>;

fn repo_skill_cache() -> &'static std::sync::Mutex<RepoSkillCache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<RepoSkillCache>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(RepoSkillCache::new()))
}

fn cached_repo_skills(
    repo_key: &str,
) -> std::collections::BTreeMap<String, codexx_core::skills::RemoteSkill> {
    repo_skill_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(repo_key).cloned())
        .unwrap_or_default()
}

fn all_cached_repo_skills() -> Vec<codexx_core::skills::RemoteSkill> {
    repo_skill_cache()
        .lock()
        .ok()
        .map(|cache| {
            cache
                .values()
                .flat_map(|skills| skills.values().cloned())
                .collect()
        })
        .unwrap_or_default()
}

fn store_repo_skills(repo_key: &str, skills: &[codexx_core::skills::RemoteSkill]) {
    if let Ok(mut cache) = repo_skill_cache().lock() {
        cache.insert(
            repo_key.to_string(),
            skills
                .iter()
                .map(|skill| (skill.id.clone(), skill.clone()))
                .collect(),
        );
    }
}

fn forget_repo_skills(repo_key: &str) {
    if let Ok(mut cache) = repo_skill_cache().lock() {
        cache.remove(repo_key);
    }
}

#[tauri::command]
pub fn open_external_url(url: String) -> CommandResult<Value> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return failed("只允许打开 http 或 https 链接。", json!({}));
    }
    match open_url(trimmed) {
        Ok(()) => ok("已在系统浏览器打开链接。", json!({ "url": trimmed })),
        Err(error) => failed(&format!("打开链接失败：{error}"), json!({ "url": trimmed })),
    }
}

#[tauri::command]
pub async fn install_entrypoints() -> InstallActionResult {
    tauri::async_runtime::spawn_blocking(install::install_entrypoints)
        .await
        .unwrap_or_else(|error| install_background_failure("安装入口", error))
}

#[tauri::command]
pub async fn uninstall_entrypoints(options: InstallOptions) -> InstallActionResult {
    tauri::async_runtime::spawn_blocking(move || install::uninstall_entrypoints(options))
        .await
        .unwrap_or_else(|error| install_background_failure("卸载入口", error))
}

#[tauri::command]
pub async fn repair_shortcuts() -> InstallActionResult {
    tauri::async_runtime::spawn_blocking(install::repair_shortcuts)
        .await
        .unwrap_or_else(|error| install_background_failure("修复入口", error))
}

#[tauri::command]
pub fn repair_backend() -> CommandResult<SettingsPayload> {
    let settings = SettingsStore::default().load().unwrap_or_default();
    let message = match codexx_core::cli_wrapper::ensure_cli_wrapper(&settings) {
        Ok(Some(install)) => format!(
            "后端已修复，命令包装器已指向 {}。",
            install.real_codex.to_string_lossy()
        ),
        Ok(None) => "后端已修复，命令包装器当前未启用。".to_string(),
        Err(error) => format!("后端修复部分失败：{error}"),
    };
    settings_payload(&message, "修复后重新读取设置失败")
}

#[tauri::command]
pub async fn check_update() -> CommandResult<Value> {
    match codexx_core::update::check_for_update(codexx_core::version::VERSION).await {
        Ok(update) => {
            let cached = if update.update_available {
                update
                    .latest_version
                    .as_deref()
                    .zip(update.asset_name.as_deref())
                    .and_then(|(version, name)| {
                        codexx_core::update::cached_update_installer(&update_root(), version, name)
                    })
            } else {
                None
            };
            CommandResult {
                status: "ok".to_string(),
                message: if update.update_available {
                    "发现可用更新。".to_string()
                } else {
                    "当前已是最新版本。".to_string()
                },
                payload: json!({
                    "currentVersion": update.current_version,
                    "latestVersion": update.latest_version,
                    "releaseSummary": update.release_summary,
                    "assetName": update.asset_name,
                    "assetUrl": update.asset_url,
                    "updateAvailable": update.update_available,
                    "readyToInstall": cached.is_some(),
                    "installedPath": cached.as_ref().map(|path| path.to_string_lossy())
                }),
            }
        }
        Err(error) => {
            let _ = codexx_core::diagnostic_log::append_diagnostic_log(
                "update.check.failed",
                json!({ "error": error.to_string() }),
            );
            failed(
                "暂时无法检查更新，请检查网络后重试。",
                json!({
                    "currentVersion": codexx_core::version::VERSION,
                    "latestVersion": Value::Null,
                    "releaseSummary": "",
                    "assetName": Value::Null,
                    "assetUrl": Value::Null,
                    "updateAvailable": false,
                    "progress": 0
                }),
            )
        }
    }
}

#[tauri::command]
pub async fn download_update(
    release: Option<codexx_core::update::Release>,
    on_progress: tauri::ipc::Channel<codexx_core::update::UpdateDownloadProgress>,
) -> CommandResult<Value> {
    let Some(release) = release else {
        return failed(
            "请先检查更新并选择可下载的 Release asset。",
            json!({
                "currentVersion": codexx_core::version::VERSION,
                "progress": 0
            }),
        );
    };
    let download_dir =
        match codexx_core::update::update_download_directory(&update_root(), &release.version) {
            Ok(path) => path,
            Err(error) => {
                return failed(
                    &format!("无法保存安装包：{error}"),
                    json!({"readyToInstall": false}),
                );
            }
        };
    match codexx_core::update::download_update_with_progress(&release, &download_dir, |progress| {
        let _ = on_progress.send(progress);
    })
    .await
    {
        Ok(result) => ok(
            "安装包已下载，确认退出相关程序后即可运行。",
            json!({
                "currentVersion": codexx_core::version::VERSION,
                "latestVersion": result.release.version,
                "releaseSummary": result.release.body,
                "installedPath": result.installer_path.to_string_lossy(),
                "readyToInstall": true,
                "progress": 100
            }),
        ),
        Err(error) => failed(
            &format!("下载安装包失败：{error:#}"),
            json!({
                "currentVersion": codexx_core::version::VERSION,
                "latestVersion": release.version,
                "releaseSummary": release.body,
                "progress": 0
            }),
        ),
    }
}

fn update_root() -> PathBuf {
    codexx_core::paths::default_app_state_dir().join("updates")
}

#[tauri::command]
pub async fn apply_downloaded_update(
    app: tauri::AppHandle,
    installer_path: String,
    force_codex_quit: Option<bool>,
    debug_port: Option<u16>,
) -> CommandResult<Value> {
    let download_dir = update_root();
    let installer_path = match codexx_core::update::validate_downloaded_installer(
        Path::new(&installer_path),
        &download_dir,
    ) {
        Ok(path) => path,
        Err(error) => {
            return failed(
                &format!("安装包校验失败：{error}"),
                json!({ "readyToInstall": false, "launched": false }),
            );
        }
    };

    #[cfg(windows)]
    if !codexx_core::watcher::find_codex_processes().is_empty() {
        return failed(
            "Codex 仍在运行，请保存工作并手动退出 Codex 后重试。",
            json!({
                "codexRunning": true,
                "needsForceQuit": false,
                "readyToInstall": true,
                "launched": false,
                "installedPath": installer_path.to_string_lossy()
            }),
        );
    }

    #[cfg(target_os = "macos")]
    {
        let debug_port = debug_port.unwrap_or_else(default_debug_port);
        if !codexx_core::watcher::find_macos_codex_processes_for_debug_port(debug_port).is_empty() {
            let quit_result = if force_codex_quit.unwrap_or(false) {
                codexx_core::update::force_quit_macos_codex(debug_port)
            } else {
                codexx_core::update::request_macos_codex_quit(debug_port)
            };
            if let Err(error) = quit_result {
                return failed(
                    &format!("退出 Codex 失败：{error}"),
                    json!({
                        "codexRunning": true,
                        "needsForceQuit": !force_codex_quit.unwrap_or(false),
                        "readyToInstall": true,
                        "launched": false,
                        "installedPath": installer_path.to_string_lossy()
                    }),
                );
            }
        }
        if !codexx_core::watcher::find_macos_codex_processes_for_debug_port(debug_port).is_empty() {
            return failed(
                "Codex 未能正常退出，是否强制关闭后继续安装？",
                json!({
                    "codexRunning": true,
                    "needsForceQuit": true,
                    "readyToInstall": true,
                    "launched": false,
                    "installedPath": installer_path.to_string_lossy()
                }),
            );
        }
    }

    if let Err(error) = codexx_core::update::launch_installer(&installer_path) {
        return failed(
            &format!("启动安装包失败：{error}"),
            json!({
                "readyToInstall": true,
                "launched": false,
                "installedPath": installer_path.to_string_lossy()
            }),
        );
    }

    let app_to_exit = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        app_to_exit.exit(0);
    });
    ok(
        if cfg!(target_os = "macos") {
            "DMG 已挂载，CodexGO 即将退出。"
        } else {
            "安装程序已启动，CodexGO 即将退出。"
        },
        json!({
            "codexRunning": false,
            "needsForceQuit": false,
            "readyToInstall": false,
            "launched": true,
            "installedPath": installer_path.to_string_lossy(),
            "progress": 100
        }),
    )
}

#[tauri::command]
pub fn load_watcher_state() -> CommandResult<WatcherPayload> {
    ok("watcher 状态已加载。", watcher_payload())
}

#[tauri::command]
pub fn install_watcher() -> CommandResult<WatcherPayload> {
    let launcher_path =
        codexx_core::install::companion_binary_path(codexx_core::install::SILENT_BINARY);
    match codexx_core::watcher::install_watcher(&launcher_path, default_debug_port()) {
        Ok(()) => ok("watcher 已安装。", watcher_payload()),
        Err(error) => failed(&format!("安装 watcher 失败：{error}"), watcher_payload()),
    }
}

#[tauri::command]
pub fn uninstall_watcher() -> CommandResult<WatcherPayload> {
    match codexx_core::watcher::uninstall_watcher() {
        Ok(()) => ok("watcher 已移除。", watcher_payload()),
        Err(error) => failed(&format!("移除 watcher 失败：{error}"), watcher_payload()),
    }
}

#[tauri::command]
pub fn enable_watcher() -> CommandResult<WatcherPayload> {
    match codexx_core::watcher::enable_watcher() {
        Ok(()) => ok("watcher 已启用。", watcher_payload()),
        Err(error) => failed(&format!("启用 watcher 失败：{error}"), watcher_payload()),
    }
}

#[tauri::command]
pub fn disable_watcher() -> CommandResult<WatcherPayload> {
    match codexx_core::watcher::disable_watcher() {
        Ok(()) => ok("watcher 已禁用。", watcher_payload()),
        Err(error) => failed(&format!("禁用 watcher 失败：{error}"), watcher_payload()),
    }
}

#[tauri::command]
pub fn read_latest_logs(request: LogRequest) -> CommandResult<LogsPayload> {
    let path = codexx_core::paths::default_diagnostic_log_path();
    match read_tail(&path, request.lines) {
        Ok(text) => ok(
            "日志已读取。",
            LogsPayload {
                path: path.to_string_lossy().to_string(),
                text,
                lines: request.lines,
            },
        ),
        Err(error) => failed(
            &format!("读取日志失败：{error}"),
            LogsPayload {
                path: path.to_string_lossy().to_string(),
                text: String::new(),
                lines: request.lines,
            },
        ),
    }
}

#[tauri::command]
pub fn copy_diagnostics() -> CommandResult<DiagnosticsPayload> {
    ok(
        "诊断报告已生成。",
        DiagnosticsPayload {
            report: diagnostics_report(),
        },
    )
}

#[tauri::command]
pub fn reset_settings() -> CommandResult<SettingsPayload> {
    let settings = BackendSettings::default();
    match SettingsStore::default().save(&settings) {
        Ok(()) => settings_payload("设置已重置为默认值。", "设置重置后重新读取失败"),
        Err(error) => failed(
            &format!("重置设置失败：{error}"),
            SettingsPayload {
                settings,
                settings_path: codexx_core::paths::default_settings_path()
                    .to_string_lossy()
                    .to_string(),
                user_scripts: user_script_inventory(),
            },
        ),
    }
}

#[tauri::command]
pub fn reset_image_overlay_settings() -> CommandResult<SettingsPayload> {
    let store = SettingsStore::default();
    let mut settings = store.load().unwrap_or_default();
    let defaults = BackendSettings::default();
    settings.codex_app_image_overlay_enabled = defaults.codex_app_image_overlay_enabled;
    settings.codex_app_image_overlay_path = defaults.codex_app_image_overlay_path;
    settings.codex_app_image_overlay_opacity = defaults.codex_app_image_overlay_opacity;
    let settings = normalize_settings_before_save(settings);
    match store.save(&settings) {
        Ok(()) => settings_payload("图片覆盖层设置已重置。", "图片覆盖层重置后重新读取失败"),
        Err(error) => failed(
            &format!("重置图片覆盖层失败：{error}"),
            SettingsPayload {
                settings,
                settings_path: codexx_core::paths::default_settings_path()
                    .to_string_lossy()
                    .to_string(),
                user_scripts: user_script_inventory(),
            },
        ),
    }
}

#[tauri::command]
pub fn relay_status() -> CommandResult<RelayPayload> {
    let status = codexx_core::relay_config::default_relay_status();
    let message = if status.authenticated {
        "已检测到 ChatGPT 登录状态。"
    } else {
        "未检测到 ChatGPT 登录状态，请先在 Codex/ChatGPT 中正常登录。"
    };
    ok(message, relay_payload(status, None))
}

#[tauri::command]
pub fn read_relay_files() -> CommandResult<RelayFilesPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    match relay_files_payload_from_home(&home) {
        Ok(payload) => ok("配置文件内容已读取。", payload),
        Err(error) => failed(
            &format!("读取配置文件失败：{error}"),
            RelayFilesPayload {
                config_path: home.join("config.toml").to_string_lossy().to_string(),
                auth_path: home.join("auth.json").to_string_lossy().to_string(),
                config_contents: String::new(),
                auth_contents: String::new(),
            },
        ),
    }
}

#[tauri::command]
pub fn check_env_conflicts() -> CommandResult<EnvConflictsPayload> {
    let conflicts = codexx_core::env_conflicts::detect_env_conflicts();
    let message = if conflicts.is_empty() {
        "未检测到会覆盖 Codex 供应商配置的 OPENAI 环境变量。"
    } else {
        "检测到可能覆盖 Codex 供应商配置的 OPENAI 环境变量。"
    };
    ok(message, EnvConflictsPayload { conflicts })
}

#[tauri::command]
pub fn remove_env_conflicts(
    request: RemoveEnvConflictsRequest,
) -> CommandResult<RemoveEnvConflictsPayload> {
    let backup_dir = codexx_core::paths::default_app_state_dir().join("backups");
    match codexx_core::env_conflicts::remove_env_conflicts(&request.names, backup_dir) {
        Ok(result) => {
            let remaining = codexx_core::env_conflicts::detect_env_conflicts();
            ok(
                "环境变量已按确认项删除；重新启动 Codex 后生效。",
                RemoveEnvConflictsPayload {
                    removed: result.removed,
                    backup_path: result.backup_path,
                    remaining,
                },
            )
        }
        Err(error) => failed(
            &format!("删除环境变量失败：{error}"),
            RemoveEnvConflictsPayload {
                removed: Vec::new(),
                backup_path: None,
                remaining: codexx_core::env_conflicts::detect_env_conflicts(),
            },
        ),
    }
}

#[tauri::command]
pub fn save_relay_file(request: SaveRelayFileRequest) -> CommandResult<RelayFilesPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    match save_relay_file_in_home(&home, &request.kind, &request.contents)
        .and_then(|_| relay_files_payload_from_home(&home))
    {
        Ok(payload) => ok("配置文件已保存。", payload),
        Err(error) => failed(
            &format!("保存配置文件失败：{error}"),
            relay_files_payload_from_home(&home).unwrap_or_else(|_| RelayFilesPayload {
                config_path: home.join("config.toml").to_string_lossy().to_string(),
                auth_path: home.join("auth.json").to_string_lossy().to_string(),
                config_contents: String::new(),
                auth_contents: String::new(),
            }),
        ),
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayProfileSwitchRequest {
    pub settings: BackendSettings,
    #[serde(default)]
    pub previous_active_relay_id: String,
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickConfigMode {
    PureApi,
    MixedApi,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickConfigureTokenRequest {
    pub token: String,
    pub mode: QuickConfigMode,
    #[serde(default)]
    pub model_families: QuickModelFamilies,
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickModelFamilies {
    #[serde(default = "default_true")]
    pub gpt: bool,
    #[serde(default)]
    pub claude: bool,
    #[serde(default)]
    pub gemini: bool,
    #[serde(default)]
    pub grok: bool,
}

impl Default for QuickModelFamilies {
    fn default() -> Self {
        Self {
            gpt: true,
            claude: false,
            gemini: false,
            grok: false,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickSwitchProfileRequest {
    pub profile_id: String,
}

const QUICK_PROFILE_ID: &str = "codexx-quick";
const QUICK_PROFILE_NAME: &str = "SCD_Ai";
const QUICK_CONFIG_BASE_URL: &str = codexx_core::brand::OFFICIAL_RELAY_BASE_URL;
const QUICK_AUDIO_TRANSCRIPTION_MODEL: &str = "gpt-4o-transcribe";

#[tauri::command]
pub fn switch_relay_profile(
    request: RelayProfileSwitchRequest,
) -> CommandResult<RelaySwitchPayload> {
    let Ok(_guard) = relay_switch_mutex().lock() else {
        let status = codexx_core::relay_config::default_relay_status();
        return failed(
            "供应商切换锁已损坏，请重启管理器后再试。",
            relay_switch_payload(
                SettingsStore::default().load().unwrap_or_default(),
                status,
                None,
            ),
        );
    };
    let home = codexx_core::relay_config::default_codex_home_dir();
    let store = SettingsStore::default();
    let previous_active_relay_id = request.previous_active_relay_id;
    let settings = normalize_settings_before_save(request.settings);
    codexx_core::codex_app_state::capture_app_state_snapshot_nonfatal(
        &home,
        "manager.switch_relay_profile.before",
    );
    log_manager_event(
        "manager.switch_relay_profile.start",
        json!({
            "previousActiveRelayId": previous_active_relay_id,
            "targetRelayId": settings.active_relay_id
        }),
    );
    match codexx_core::relay_switch::switch_relay_profile_in_home(
        &store,
        &home,
        settings,
        &previous_active_relay_id,
    ) {
        Ok(result) => {
            codexx_core::codex_app_state::sync_app_state_after_provider_switch_nonfatal(
                &home,
                "manager.switch_relay_profile.after",
            );
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_manager_event(
                "manager.switch_relay_profile.ok",
                json!({
                    "targetRelayId": result.settings.active_relay_id,
                    "configured": status.configured,
                    "backupPath": result.backup_path.as_ref()
                }),
            );
            ok(
                "供应商已切换。",
                relay_switch_payload(result.settings, status, result.backup_path),
            )
        }
        Err(error) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            let settings = store.load().unwrap_or_default();
            log_manager_event(
                "manager.switch_relay_profile.failed",
                json!({
                    "previousActiveRelayId": previous_active_relay_id,
                    "activeRelayId": settings.active_relay_id,
                    "error": error.to_string()
                }),
            );
            failed(
                &format!("供应商切换失败：{error}"),
                relay_switch_payload(settings, status, None),
            )
        }
    }
}

#[tauri::command]
pub async fn quick_configure_token(
    request: QuickConfigureTokenRequest,
) -> CommandResult<RelaySwitchPayload> {
    let token = request.token.trim().to_string();
    if token.is_empty() {
        let settings = SettingsStore::default().load().unwrap_or_default();
        let status = codexx_core::relay_config::relay_status_from_home(
            &codexx_core::relay_config::default_codex_home_dir(),
        );
        return failed(
            "令牌不能为空，请输入 API Key 后再保存。",
            relay_switch_payload(settings, status, None),
        );
    }
    if matches!(request.mode, QuickConfigMode::MixedApi) {
        let home = codexx_core::relay_config::default_codex_home_dir();
        let auth = codexx_core::relay_config::chatgpt_auth_status_from_home(&home);
        if !auth.authenticated {
            let settings = SettingsStore::default().load().unwrap_or_default();
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            return failed(
                "混合 API 模式需要先在 Codex 中完成 ChatGPT 官方登录。当前未检测到登录状态。",
                relay_switch_payload(settings, status, None),
            );
        }
    }

    let mut settings = SettingsStore::default().load().unwrap_or_default();
    let relay_mode = match request.mode {
        QuickConfigMode::PureApi => RelayMode::PureApi,
        QuickConfigMode::MixedApi => RelayMode::Official,
    };
    let official_mix_api_key = matches!(request.mode, QuickConfigMode::MixedApi);
    let mut profile = quick_relay_profile(&token, relay_mode, official_mix_api_key);
    match codexx_core::model_catalog::fetch_relay_profile_model_ids(&profile).await {
        Ok((models, endpoint)) => {
            let filtered_models = match collect_quick_profile_models(models, request.model_families)
            {
                Ok(models) => models,
                Err(error) => {
                    let home = codexx_core::relay_config::default_codex_home_dir();
                    let status = codexx_core::relay_config::relay_status_from_home(&home);
                    return failed(&error, relay_switch_payload(settings, status, None));
                }
            };
            profile.model_list = filtered_models.join("\n");
            log_manager_event(
                "manager.quick_configure_token.models.ok",
                json!({
                    "endpoint": endpoint,
                    "filteredModelCount": filtered_models.len()
                }),
            );
        }
        Err(error) => {
            log_manager_event(
                "manager.quick_configure_token.models.failed",
                json!({
                    "error": error.to_string()
                }),
            );
            let home = codexx_core::relay_config::default_codex_home_dir();
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            return failed(
                "模型列表拉取失败，请检查网络环境或令牌权限。",
                relay_switch_payload(settings, status, None),
            );
        }
    }
    upsert_quick_relay_profile(&mut settings, profile);
    settings.relay_profiles_enabled = true;
    settings.active_relay_id = QUICK_PROFILE_ID.to_string();
    settings.launch_mode = match request.mode {
        QuickConfigMode::PureApi => codexx_core::settings::LaunchMode::Patch,
        QuickConfigMode::MixedApi => codexx_core::settings::LaunchMode::Relay,
    };

    switch_relay_profile(RelayProfileSwitchRequest {
        settings,
        previous_active_relay_id: String::new(),
    })
}

#[tauri::command]
pub fn quick_switch_profile(
    request: QuickSwitchProfileRequest,
) -> CommandResult<RelaySwitchPayload> {
    let profile_id = request.profile_id.trim().to_string();
    let mut settings = SettingsStore::default().load().unwrap_or_default();
    if !settings
        .relay_profiles
        .iter()
        .any(|profile| profile.id == profile_id)
    {
        let status = codexx_core::relay_config::relay_status_from_home(
            &codexx_core::relay_config::default_codex_home_dir(),
        );
        return failed(
            "所选配置不存在，请进入高级配置确认供应商列表。",
            relay_switch_payload(settings, status, None),
        );
    }
    let previous_active_relay_id = settings.active_relay_id.clone();
    sync_quick_launch_audio_model(&mut settings, &profile_id);
    settings.active_relay_id = profile_id;
    switch_relay_profile(RelayProfileSwitchRequest {
        settings,
        previous_active_relay_id,
    })
}

#[tauri::command]
pub fn write_diagnostic_event(event: String, detail: Value) -> CommandResult<Value> {
    let event = sanitize_manager_event(&event);
    match codexx_core::diagnostic_log::append_diagnostic_log(&event, detail) {
        Ok(()) => ok("诊断日志已写入。", json!({})),
        Err(error) => failed(&format!("写入诊断日志失败：{error}"), json!({})),
    }
}

#[tauri::command]
pub fn backfill_relay_profile_from_live(
    request: BackfillRelayProfileRequest,
) -> CommandResult<SettingsBackfillPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let mut settings = request.settings;
    let requested_profile_id = request.profile_id.clone();
    log_manager_event(
        "manager.backfill_relay_profile_from_live.start",
        json!({
            "profileId": requested_profile_id,
            "activeRelayId": settings.active_relay_id
        }),
    );
    let Some(profile) = settings
        .relay_profiles
        .iter_mut()
        .find(|profile| profile.id == request.profile_id)
    else {
        log_manager_event(
            "manager.backfill_relay_profile_from_live.missing_profile",
            json!({
                "profileId": requested_profile_id
            }),
        );
        return failed(
            "当前供应商已不在配置列表中，已停止切换以避免覆盖用户改动。",
            SettingsBackfillPayload { settings },
        );
    };

    match codexx_core::relay_config::backfill_relay_profile_from_home_with_common(
        &home,
        profile,
        &mut settings.relay_context_config_contents,
    ) {
        Ok(()) => {
            log_manager_event(
                "manager.backfill_relay_profile_from_live.ok",
                json!({
                    "profileId": requested_profile_id
                }),
            );
            ok(
                "当前供应商配置已从 live 文件回填。",
                SettingsBackfillPayload { settings },
            )
        }
        Err(error) => {
            log_manager_event(
                "manager.backfill_relay_profile_from_live.failed",
                json!({
                    "profileId": requested_profile_id,
                    "error": error.to_string()
                }),
            );
            failed(
                &format!("回填当前供应商配置失败：{error}"),
                SettingsBackfillPayload { settings },
            )
        }
    }
}

#[tauri::command]
pub fn list_context_entries(
    request: ContextSettingsRequest,
) -> CommandResult<ContextEntriesPayload> {
    match codexx_core::relay_config::list_context_entries_from_common_config(
        &request.settings.relay_context_config_contents,
    ) {
        Ok(entries) => ok(
            "工具与插件列表已读取。",
            ContextEntriesPayload {
                settings: request.settings,
                entries,
            },
        ),
        Err(error) => failed(
            &format!("读取工具与插件列表失败：{error}"),
            ContextEntriesPayload {
                settings: request.settings,
                entries: empty_context_entries(),
            },
        ),
    }
}

#[tauri::command]
pub fn read_live_context_entries() -> CommandResult<LiveContextEntriesPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let config_path = home.join("config.toml");
    let config = read_optional_text_file(&config_path).unwrap_or_default();
    match codexx_core::relay_config::list_context_entries_from_common_config(&config) {
        Ok(entries) => ok(
            "live 工具与插件已读取。",
            LiveContextEntriesPayload { entries },
        ),
        Err(error) => failed(
            &format!("读取 live 工具与插件失败：{error}"),
            LiveContextEntriesPayload {
                entries: empty_context_entries(),
            },
        ),
    }
}

#[tauri::command]
pub fn inspect_plugin_configuration() -> CommandResult<PluginMaintenancePayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    match codexx_core::plugin_maintenance::inspect_plugin_configuration(&home) {
        Ok(report) => {
            let status = if report.issues.is_empty() {
                "ok"
            } else {
                "failed"
            };
            let message = if report.issues.is_empty() {
                format!(
                    "插件配置正常，已检测 {} 个插件和 {} 个市场。",
                    report.plugin_count, report.marketplace_count
                )
            } else {
                format!("检测到 {} 个插件配置问题。", report.issues.len())
            };
            CommandResult {
                status: status.to_string(),
                message,
                payload: PluginMaintenancePayload { report },
            }
        }
        Err(error) => CommandResult {
            status: "failed".to_string(),
            message: format!("检查插件配置失败：{error}"),
            payload: PluginMaintenancePayload {
                report: codexx_core::plugin_maintenance::PluginMaintenanceReport::default(),
            },
        },
    }
}

#[tauri::command]
pub fn repair_plugin_configuration() -> CommandResult<PluginMaintenancePayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    match codexx_core::plugin_maintenance::repair_plugin_configuration(&home) {
        Ok(report) => {
            let status = if report.issues.is_empty() {
                "ok"
            } else {
                "failed"
            };
            let message = if report.issues.is_empty() {
                format!(
                    "插件配置已修复并创建备份：{}",
                    report.backup_path.as_deref().unwrap_or("未知路径")
                )
            } else {
                format!(
                    "已完成安全修复，但仍有 {} 个问题需要手动处理。",
                    report.issues.len()
                )
            };
            CommandResult {
                status: status.to_string(),
                message,
                payload: PluginMaintenancePayload { report },
            }
        }
        Err(error) => CommandResult {
            status: "failed".to_string(),
            message: format!("修复插件配置失败：{error}"),
            payload: PluginMaintenancePayload {
                report: codexx_core::plugin_maintenance::PluginMaintenanceReport::default(),
            },
        },
    }
}

#[tauri::command]
pub fn restore_plugin_configuration_backup() -> CommandResult<PluginMaintenancePayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    match codexx_core::plugin_maintenance::restore_latest_plugin_configuration_backup(&home) {
        Ok(report) => CommandResult {
            status: "ok".to_string(),
            message: format!(
                "已恢复插件配置备份：{}",
                report.backup_path.as_deref().unwrap_or("未知路径")
            ),
            payload: PluginMaintenancePayload { report },
        },
        Err(error) => CommandResult {
            status: "failed".to_string(),
            message: format!("恢复插件配置备份失败：{error}"),
            payload: PluginMaintenancePayload {
                report: codexx_core::plugin_maintenance::PluginMaintenanceReport::default(),
            },
        },
    }
}

#[tauri::command]
pub fn upsert_context_entry(request: ContextEntryRequest) -> CommandResult<ContextEntriesPayload> {
    let mut settings = request.settings;
    match codexx_core::relay_config::upsert_context_entry_in_common_config(
        &settings.relay_context_config_contents,
        &request.kind,
        &request.id,
        &request.toml_body,
    ) {
        Ok(common) => {
            settings.relay_context_config_contents = common;
            list_context_entries(ContextSettingsRequest { settings })
        }
        Err(error) => failed(
            &format!("保存工具与插件失败：{error}"),
            ContextEntriesPayload {
                settings,
                entries: empty_context_entries(),
            },
        ),
    }
}

#[tauri::command]
pub fn parse_mcp_entry(toml_body: String) -> CommandResult<McpFormPayload> {
    match codexx_core::mcp_config::parse_mcp_toml_body(&toml_body) {
        Ok(form) => ok("已解析 MCP 配置。", McpFormPayload { form }),
        Err(error) => failed(
            &format!("解析 MCP 配置失败：{error}"),
            McpFormPayload {
                form: Default::default(),
            },
        ),
    }
}

#[tauri::command]
pub fn build_mcp_entry(
    form: codexx_core::mcp_config::McpServerForm,
) -> CommandResult<McpTomlPayload> {
    match codexx_core::mcp_config::build_mcp_toml_body(&form) {
        Ok(toml_body) => ok("已生成 MCP 配置。", McpTomlPayload { toml_body }),
        Err(error) => failed(
            &format!("生成 MCP 配置失败：{error}"),
            McpTomlPayload {
                toml_body: String::new(),
            },
        ),
    }
}

#[tauri::command]
pub fn preview_mcp_servers_json(json: String) -> CommandResult<McpImportPreviewPayload> {
    match codexx_core::mcp_config::parse_mcp_servers_json(&json) {
        Ok(import) => {
            let message = if import.warnings.is_empty() {
                format!("解析出 {} 个 MCP 服务器。", import.entries.len())
            } else {
                format!(
                    "解析出 {} 个 MCP 服务器，{} 处需要注意。",
                    import.entries.len(),
                    import.warnings.len()
                )
            };
            ok(
                &message,
                McpImportPreviewPayload {
                    entries: import.entries,
                    warnings: import.warnings,
                },
            )
        }
        Err(error) => failed(
            &format!("解析 JSON 失败：{error}"),
            McpImportPreviewPayload {
                entries: Vec::new(),
                warnings: Vec::new(),
            },
        ),
    }
}

#[tauri::command]
pub fn import_mcp_servers_json(request: McpImportRequest) -> CommandResult<ContextEntriesPayload> {
    let mut settings = request.settings;
    let import = match codexx_core::mcp_config::parse_mcp_servers_json(&request.json) {
        Ok(import) => import,
        Err(error) => {
            return failed(
                &format!("解析 JSON 失败：{error}"),
                ContextEntriesPayload {
                    settings,
                    entries: empty_context_entries(),
                },
            );
        }
    };

    let total = import.entries.len();
    let mut common = settings.relay_context_config_contents.clone();
    for entry in &import.entries {
        match codexx_core::relay_config::upsert_context_entry_in_common_config(
            &common,
            "mcp",
            &entry.id,
            &entry.toml_body,
        ) {
            Ok(updated) => common = updated,
            Err(error) => {
                return failed(
                    &format!("导入 {} 失败：{error}", entry.id),
                    ContextEntriesPayload {
                        settings,
                        entries: empty_context_entries(),
                    },
                );
            }
        }
    }

    settings.relay_context_config_contents = common;
    let mut result = list_context_entries(ContextSettingsRequest { settings });
    result.message = if import.warnings.is_empty() {
        format!("已导入 {total} 个 MCP 服务器。")
    } else {
        format!(
            "已导入 {total} 个 MCP 服务器：{}",
            import.warnings.join("；")
        )
    };
    result
}

#[tauri::command]
pub fn sync_live_context_entries(
    request: ContextSettingsRequest,
) -> CommandResult<LiveContextEntriesPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let config_path = home.join("config.toml");
    let current_config = match read_optional_text_file(&config_path) {
        Ok(config) => config,
        Err(error) => {
            return failed(
                &format!("读取 live config.toml 失败：{error}"),
                LiveContextEntriesPayload {
                    entries: empty_context_entries(),
                },
            );
        }
    };
    let updated_config = match codexx_core::relay_config::sync_live_config_context_entries(
        &current_config,
        &request.settings.relay_context_config_contents,
    ) {
        Ok(config) => config,
        Err(error) => {
            return failed(
                &format!("同步 live 工具与插件失败：{error}"),
                LiveContextEntriesPayload {
                    entries: empty_context_entries(),
                },
            );
        }
    };
    if let Some(parent) = config_path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            return failed(
                &format!("创建 Codex 配置目录失败：{error}"),
                LiveContextEntriesPayload {
                    entries: empty_context_entries(),
                },
            );
        }
    }
    if let Err(error) = std::fs::write(&config_path, &updated_config) {
        return failed(
            &format!("写入 live config.toml 失败：{error}"),
            LiveContextEntriesPayload {
                entries: empty_context_entries(),
            },
        );
    }
    match codexx_core::relay_config::list_context_entries_from_common_config(&updated_config) {
        Ok(entries) => ok(
            "live 工具与插件已同步。",
            LiveContextEntriesPayload { entries },
        ),
        Err(error) => failed(
            &format!("读取同步后的 live 工具与插件失败：{error}"),
            LiveContextEntriesPayload {
                entries: empty_context_entries(),
            },
        ),
    }
}

#[tauri::command]
pub fn delete_context_entry(request: ContextDeleteRequest) -> CommandResult<ContextEntriesPayload> {
    let mut settings = request.settings;
    match codexx_core::relay_config::delete_context_entry_from_common_config(
        &settings.relay_context_config_contents,
        &request.kind,
        &request.id,
    ) {
        Ok(common) => {
            settings.relay_context_config_contents = common;
            list_context_entries(ContextSettingsRequest { settings })
        }
        Err(error) => failed(
            &format!("删除工具与插件失败：{error}"),
            ContextEntriesPayload {
                settings,
                entries: empty_context_entries(),
            },
        ),
    }
}

#[tauri::command]
pub fn extract_relay_common_config(
    request: ExtractRelayCommonConfigRequest,
) -> CommandResult<ExtractRelayCommonConfigPayload> {
    match codexx_core::relay_config::extract_common_config_from_config(&request.config_contents)
        .and_then(|common_config_contents| {
            let profile_config_contents =
                codexx_core::relay_config::strip_common_config_from_config(
                    &request.config_contents,
                    &common_config_contents,
                )?;
            Ok(ExtractRelayCommonConfigPayload {
                common_config_contents,
                profile_config_contents,
            })
        }) {
        Ok(payload) => ok("通用配置已按兼容切换规则提取。", payload),
        Err(error) => failed(
            &format!("提取通用配置失败：{error}"),
            ExtractRelayCommonConfigPayload {
                common_config_contents: String::new(),
                profile_config_contents: request.config_contents,
            },
        ),
    }
}

#[tauri::command]
pub async fn test_relay_profile(profile: RelayProfile) -> CommandResult<RelayProfileTestPayload> {
    let profile_name = if profile.name.trim().is_empty() {
        "未命名供应商"
    } else {
        profile.name.trim()
    };
    let settings = SettingsStore::default().load().unwrap_or_default();
    let test_model: String = if !profile.test_model.trim().is_empty() {
        // 1. 使用者在該供應商明確填的測試模型
        profile.test_model.trim().to_string()
    } else {
        // 2. 該供應商自己 config.toml 裡的 model（避免串味）
        let from_profile = codexx_core::relay_config::relay_profile_model(&profile);
        if from_profile.trim().is_empty() {
            // 3. 最後才用全域預設
            settings.relay_test_model.trim().to_string()
        } else {
            from_profile
        }
    };
    match codexx_core::relay_config::test_relay_profile(&profile, &test_model).await {
        Ok(result) => {
            let status = if result.http_status < 400 {
                "ok"
            } else {
                "failed"
            };
            let preview = result.response_preview.trim();
            let detail = if preview.is_empty() {
                "响应内容为空".to_string()
            } else {
                format!("响应：{preview}")
            };
            CommandResult {
                status: status.to_string(),
                message: format!(
                    "已向「{profile_name}」用模型「{test_model}」发送 hi，HTTP {}。{detail}",
                    result.http_status
                ),
                payload: RelayProfileTestPayload {
                    http_status: result.http_status,
                    endpoint: result.endpoint,
                    response_preview: result.response_preview,
                },
            }
        }
        Err(error) => failed(
            &format!("测试「{profile_name}」失败：{error}"),
            RelayProfileTestPayload {
                http_status: 0,
                endpoint: String::new(),
                response_preview: String::new(),
            },
        ),
    }
}

#[tauri::command]
pub async fn fetch_relay_profile_models(
    profile: RelayProfile,
) -> CommandResult<RelayProfileModelsPayload> {
    let profile_name = if profile.name.trim().is_empty() {
        "未命名供应商"
    } else {
        profile.name.trim()
    };
    match codexx_core::model_catalog::fetch_relay_profile_model_ids(&profile).await {
        Ok((models, endpoint)) => ok(
            &format!("已从「{profile_name}」获取 {} 个模型。", models.len()),
            RelayProfileModelsPayload { models, endpoint },
        ),
        Err(error) => failed(
            &format!("从「{profile_name}」获取模型失败：{error}"),
            RelayProfileModelsPayload {
                models: Vec::new(),
                endpoint: String::new(),
            },
        ),
    }
}

#[tauri::command]
pub fn apply_relay_injection() -> CommandResult<RelayPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let settings = SettingsStore::default().load().unwrap_or_default();
    if !settings.relay_profiles_enabled {
        let status = codexx_core::relay_config::relay_status_from_home(&home);
        return failed(
            "供应商配置总开关已关闭，未写入 config.toml / auth.json。",
            relay_payload(status, None),
        );
    }
    let relay = settings.active_relay_profile();
    log_relay_apply_request("manager.apply_relay_injection", &settings, &relay);
    if settings.active_aggregate_relay_profile().is_some() {
        return apply_aggregate_relay_injection_to_home(&home);
    }
    if relay_has_complete_files(&relay) {
        return match codexx_core::relay_config::apply_relay_profile_to_home_with_switch_rules_and_computer_use_guard(
            &home,
            &relay,
            &relay_combined_common_config(&settings),
            settings.computer_use_guard_enabled,
        ) {
            Ok(result) => {
                let status = codexx_core::relay_config::relay_status_from_home(&home);
                log_relay_apply_result(
                    "manager.apply_relay_injection.ok",
                    &relay,
                    &status,
                    result.backup_path.as_ref(),
                    None,
                );
                ok(
                    "已按兼容切换规则切换供应商。",
                    relay_payload(status, result.backup_path),
                )
            }
            Err(error) => {
                let status = codexx_core::relay_config::relay_status_from_home(&home);
                log_relay_apply_result(
                    "manager.apply_relay_injection.failed",
                    &relay,
                    &status,
                    None,
                    Some(error.to_string()),
                );
                failed(
                    &format!("切换完整中转配置失败：{error}"),
                    relay_payload(status, None),
                )
            }
        };
    }

    let auth = codexx_core::relay_config::chatgpt_auth_status_from_home(&home);
    if !auth.authenticated {
        let status = codexx_core::relay_config::relay_status_from_home(&home);
        log_relay_apply_result(
            "manager.apply_relay_injection.failed",
            &relay,
            &status,
            None,
            Some("未检测到 ChatGPT 登录状态".to_string()),
        );
        return failed(
            "未检测到 ChatGPT 登录状态，已停止写入中转配置。",
            relay_payload(status, None),
        );
    }

    match codexx_core::relay_config::apply_relay_config_to_home_with_protocol(
        &home,
        &relay.base_url,
        &relay.api_key,
        relay.protocol,
        codexx_core::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT,
    ) {
        Ok(result) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_relay_apply_result(
                "manager.apply_relay_injection.ok",
                &relay,
                &status,
                result.backup_path.as_ref(),
                None,
            );
            ok(
                "中转配置已写入，密钥未在界面明文显示。",
                relay_payload(status, result.backup_path),
            )
        }
        Err(error) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_relay_apply_result(
                "manager.apply_relay_injection.failed",
                &relay,
                &status,
                None,
                Some(error.to_string()),
            );
            failed(
                &format!("写入中转配置失败：{error}"),
                relay_payload(status, None),
            )
        }
    }
}

fn apply_aggregate_relay_injection_to_home(home: &Path) -> CommandResult<RelayPayload> {
    match codexx_core::relay_config::apply_relay_config_to_home_with_protocol(
        home,
        &codexx_core::protocol_proxy::local_responses_proxy_base_url(
            codexx_core::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT,
        ),
        "codex-plus-aggregate",
        codexx_core::settings::RelayProtocol::Responses,
        codexx_core::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT,
    ) {
        Ok(result) => {
            let status = codexx_core::relay_config::relay_status_from_home(home);
            ok(
                "聚合供应商配置已写入，真实请求会由本地代理按策略轮转。",
                relay_payload(status, result.backup_path),
            )
        }
        Err(error) => {
            let status = codexx_core::relay_config::relay_status_from_home(home);
            failed(
                &format!("写入聚合供应商配置失败：{error}"),
                relay_payload(status, None),
            )
        }
    }
}

#[tauri::command]
pub fn apply_pure_api_injection() -> CommandResult<RelayPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let settings = SettingsStore::default().load().unwrap_or_default();
    if !settings.relay_profiles_enabled {
        let status = codexx_core::relay_config::relay_status_from_home(&home);
        return failed(
            "供应商配置总开关已关闭，未写入 config.toml / auth.json。",
            relay_payload(status, None),
        );
    }
    let relay = settings.active_relay_profile();
    log_relay_apply_request("manager.apply_pure_api_injection", &settings, &relay);
    if relay_has_complete_files(&relay) {
        return match codexx_core::relay_config::apply_relay_profile_to_home_with_switch_rules_and_computer_use_guard(
            &home,
            &relay,
            &relay_combined_common_config(&settings),
            settings.computer_use_guard_enabled,
        ) {
            Ok(result) => {
                let status = codexx_core::relay_config::relay_status_from_home(&home);
                log_relay_apply_result(
                    "manager.apply_pure_api_injection.ok",
                    &relay,
                    &status,
                    result.backup_path.as_ref(),
                    None,
                );
                if !status.configured {
                    return failed(
                        "纯 API 配置写入后未检测到完整 custom provider，请检查 config.toml 和供应商 API Key。",
                        relay_payload(status, result.backup_path),
                    );
                }
                ok(
                    "已按兼容切换规则切换供应商。",
                    relay_payload(status, result.backup_path),
                )
            }
            Err(error) => {
                let status = codexx_core::relay_config::relay_status_from_home(&home);
                log_relay_apply_result(
                    "manager.apply_pure_api_injection.failed",
                    &relay,
                    &status,
                    None,
                    Some(error.to_string()),
                );
                failed(
                    &format!("切换纯 API 配置失败：{error}"),
                    relay_payload(status, None),
                )
            }
        };
    }

    match codexx_core::relay_config::apply_pure_api_config_to_home_with_protocol(
        &home,
        &relay.base_url,
        &relay.api_key,
        relay.protocol,
        codexx_core::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT,
    ) {
        Ok(result) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_relay_apply_result(
                "manager.apply_pure_api_injection.ok",
                &relay,
                &status,
                result.backup_path.as_ref(),
                None,
            );
            if !status.configured {
                return failed(
                    "纯 API 配置写入后未检测到完整 custom provider，请检查 config.toml 和供应商 API Key。",
                    relay_payload(status, result.backup_path),
                );
            }
            ok(
                "纯 API 模式已写入：config.toml 已写入 custom provider，auth.json 已切换为当前供应商。",
                relay_payload(status, result.backup_path),
            )
        }
        Err(error) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_relay_apply_result(
                "manager.apply_pure_api_injection.failed",
                &relay,
                &status,
                None,
                Some(error.to_string()),
            );
            failed(
                &format!("写入纯 API 模式失败：{error}"),
                relay_payload(status, None),
            )
        }
    }
}

#[tauri::command]
pub fn clear_relay_injection() -> CommandResult<RelayPayload> {
    let home = codexx_core::relay_config::default_codex_home_dir();
    let settings = SettingsStore::default().load().unwrap_or_default();
    let relay = settings.active_relay_profile();
    log_manager_event("manager.clear_relay_injection.start", json!({}));
    let auth_contents = (relay.relay_mode == codexx_core::settings::RelayMode::Official
        && !relay.official_mix_api_key
        && !relay.auth_contents.trim().is_empty())
    .then_some(relay.auth_contents.as_str());
    match codexx_core::relay_config::clear_relay_config_to_home_with_auth(&home, auth_contents) {
        Ok(result) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_manager_event(
                "manager.clear_relay_injection.ok",
                json!({
                    "configured": status.configured,
                    "backupPath": result.backup_path.as_ref()
                }),
            );
            ok(
                "已清除 custom 中转 API 模式，并切换到官方 ChatGPT 登录模式。",
                relay_payload(status, result.backup_path),
            )
        }
        Err(error) => {
            let status = codexx_core::relay_config::relay_status_from_home(&home);
            log_manager_event(
                "manager.clear_relay_injection.failed",
                json!({
                    "configured": status.configured,
                    "error": error.to_string()
                }),
            );
            failed(
                &format!("清除中转配置失败：{error}"),
                relay_payload(status, None),
            )
        }
    }
}

fn relay_has_complete_files(relay: &codexx_core::settings::RelayProfile) -> bool {
    if relay.relay_mode == codexx_core::settings::RelayMode::Official && relay.official_mix_api_key
    {
        return !relay.config_contents.trim().is_empty();
    }
    !relay.config_contents.trim().is_empty() && !relay.auth_contents.trim().is_empty()
}

fn log_relay_apply_request(
    event: &str,
    settings: &BackendSettings,
    relay: &codexx_core::settings::RelayProfile,
) {
    let _ = codexx_core::diagnostic_log::append_diagnostic_log(
        event,
        json!({
            "activeRelayId": settings.active_relay_id,
            "relayId": relay.id,
            "relayName": relay.name,
            "relayMode": relay.relay_mode,
            "protocol": relay.protocol,
            "baseUrl": relay.base_url,
            "hasConfigContents": !relay.config_contents.trim().is_empty(),
            "hasAuthContents": !relay.auth_contents.trim().is_empty(),
            "configContainsProxy": relay.config_contents.contains("127.0.0.1:58321")
        }),
    );
}

fn log_relay_apply_result(
    event: &str,
    relay: &codexx_core::settings::RelayProfile,
    status: &codexx_core::relay_config::RelayStatus,
    backup_path: Option<&String>,
    error: Option<String>,
) {
    log_manager_event(
        event,
        json!({
            "relayId": relay.id,
            "relayName": relay.name,
            "relayMode": relay.relay_mode,
            "protocol": relay.protocol,
            "configured": status.configured,
            "requiresOpenaiAuth": status.requires_openai_auth,
            "hasBearerToken": status.has_bearer_token,
            "backupPath": backup_path,
            "error": error
        }),
    );
}

fn log_manager_event(event: &str, detail: Value) {
    let _ = codexx_core::diagnostic_log::append_diagnostic_log(event, detail);
}

fn sanitize_manager_event(event: &str) -> String {
    let suffix = event
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    let suffix = suffix.trim_matches(['.', '_', '-']).trim();
    if suffix.is_empty() {
        "manager.ui.event".to_string()
    } else if suffix.starts_with("manager.") {
        suffix.to_string()
    } else {
        format!("manager.ui.{suffix}")
    }
}

fn refresh_cli_wrapper_after_settings_save(settings: &BackendSettings) -> String {
    match codexx_core::cli_wrapper::ensure_cli_wrapper(settings) {
        Ok(Some(install)) => format!(
            " 命令包装器已更新：{}。",
            install.real_codex.to_string_lossy()
        ),
        Ok(None) => String::new(),
        Err(error) => format!(" 但命令包装器更新失败：{error}。"),
    }
}

fn relay_payload(
    status: codexx_core::relay_config::RelayStatus,
    backup_path: Option<String>,
) -> RelayPayload {
    RelayPayload {
        authenticated: status.authenticated,
        auth_source: status.auth_source,
        account_label: status.account_label,
        config_path: status.config_path,
        configured: status.configured,
        requires_openai_auth: status.requires_openai_auth,
        has_bearer_token: status.has_bearer_token,
        backup_path,
    }
}

fn relay_switch_payload(
    settings: BackendSettings,
    status: codexx_core::relay_config::RelayStatus,
    backup_path: Option<String>,
) -> RelaySwitchPayload {
    RelaySwitchPayload {
        settings,
        relay: relay_payload(status, backup_path),
        settings_path: codexx_core::paths::default_settings_path()
            .to_string_lossy()
            .to_string(),
        user_scripts: user_script_inventory(),
    }
}

fn relay_switch_mutex() -> &'static Mutex<()> {
    static RELAY_SWITCH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    RELAY_SWITCH_LOCK.get_or_init(|| Mutex::new(()))
}

fn quick_relay_profile(
    token: &str,
    relay_mode: RelayMode,
    official_mix_api_key: bool,
) -> RelayProfile {
    let config_contents = quick_config_contents(QUICK_CONFIG_BASE_URL, token);
    let auth_contents = if official_mix_api_key {
        "{}\n".to_string()
    } else {
        quick_auth_contents(token)
    };
    RelayProfile {
        id: QUICK_PROFILE_ID.to_string(),
        name: QUICK_PROFILE_NAME.to_string(),
        model: String::new(),
        base_url: QUICK_CONFIG_BASE_URL.to_string(),
        upstream_base_url: QUICK_CONFIG_BASE_URL.to_string(),
        api_key: token.to_string(),
        protocol: RelayProtocol::Responses,
        relay_mode,
        official_mix_api_key,
        test_model: String::new(),
        config_contents,
        auth_contents,
        use_common_config: true,
        context_selection: Default::default(),
        context_selection_initialized: false,
        context_window: String::new(),
        auto_compact_limit: String::new(),
        model_insert_mode: Default::default(),
        model_list: String::new(),
        audio_transcription_model: QUICK_AUDIO_TRANSCRIPTION_MODEL.to_string(),
        user_agent: String::new(),
    }
}

fn upsert_quick_relay_profile(settings: &mut BackendSettings, profile: RelayProfile) {
    if let Some(existing) = settings
        .relay_profiles
        .iter_mut()
        .find(|existing| existing.id == QUICK_PROFILE_ID)
    {
        *existing = profile;
    } else {
        settings.relay_profiles.push(profile);
    }
}

fn sync_quick_launch_audio_model(settings: &mut BackendSettings, profile_id: &str) {
    if profile_id != QUICK_PROFILE_ID {
        return;
    }
    if let Some(profile) = settings
        .relay_profiles
        .iter_mut()
        .find(|profile| profile.id == QUICK_PROFILE_ID)
    {
        profile.audio_transcription_model = QUICK_AUDIO_TRANSCRIPTION_MODEL.to_string();
    }
}

fn collect_quick_profile_models(
    models: Vec<String>,
    families: QuickModelFamilies,
) -> Result<Vec<String>, String> {
    if !families.gpt {
        return Err("GPT 模型为必选项，不能取消。".to_string());
    }
    let gpt_models = sorted_model_family(models.iter(), |normalized| {
        normalized.contains("gpt")
            && !normalized.contains("image")
            && normalized != "gpt-4o-mini-transcribe"
            && normalized != "gpt-4o-transcribe"
    });
    if gpt_models.is_empty() {
        return Err("模型列表中没有符合条件的 GPT 模型，请检查上游模型列表。".to_string());
    }

    let claude_models = if families.claude {
        require_model_family(
            sorted_model_family(models.iter(), |normalized| normalized.starts_with("claude")),
            "Claude",
        )?
    } else {
        Vec::new()
    };
    let gemini_models = if families.gemini {
        require_model_family(
            sorted_model_family(models.iter(), |normalized| {
                normalized.starts_with("gemini") && !normalized.contains("image")
            }),
            "Gemini",
        )?
    } else {
        Vec::new()
    };
    let grok_models = if families.grok {
        require_model_family(
            sorted_model_family(models.iter(), |normalized| {
                normalized.starts_with("grok")
                    && !normalized.contains("image")
                    && !normalized.contains("video")
                    && !normalized.contains("grok1.5")
                    && !normalized.contains("grok-1.5")
            }),
            "Grok",
        )?
    } else {
        Vec::new()
    };

    Ok(gpt_models
        .into_iter()
        .chain(claude_models)
        .chain(gemini_models)
        .chain(grok_models)
        .collect())
}

fn sorted_model_family<'a>(
    models: impl Iterator<Item = &'a String>,
    matches: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut models = models
        .filter_map(|model| {
            let trimmed = model.trim();
            matches(&trimmed.to_lowercase()).then(|| trimmed.to_string())
        })
        .collect::<Vec<_>>();
    models.sort_by(|left, right| right.to_lowercase().cmp(&left.to_lowercase()));
    models.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    models
}

fn require_model_family(models: Vec<String>, name: &str) -> Result<Vec<String>, String> {
    if models.is_empty() {
        Err(format!("未找到所选的 {name} 模型，请检查上游模型列表。"))
    } else {
        Ok(models)
    }
}

fn quick_config_contents(base_url: &str, token: &str) -> String {
    let escaped_base_url = toml_escape(base_url);
    let escaped_token = toml_escape(token);
    codexx_core::relay_config::normalize_config_text(&format!(
        r#"model_provider = "custom"

[model_providers.custom]
name = "custom"
wire_api = "responses"
requires_openai_auth = true
base_url = "{escaped_base_url}"
experimental_bearer_token = "{escaped_token}"
"#
    ))
}

fn quick_auth_contents(token: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "OPENAI_API_KEY": token
    }))
    .map(|contents| format!("{contents}\n"))
    .unwrap_or_else(|_| "{}\n".to_string())
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn empty_context_entries() -> codexx_core::relay_config::CodexContextEntries {
    codexx_core::relay_config::CodexContextEntries {
        mcp_servers: Vec::new(),
        skills: Vec::new(),
        plugins: Vec::new(),
    }
}

fn relay_files_payload_from_home(home: &std::path::Path) -> anyhow::Result<RelayFilesPayload> {
    let config_path = home.join("config.toml");
    let auth_path = home.join("auth.json");
    Ok(RelayFilesPayload {
        config_path: config_path.to_string_lossy().to_string(),
        auth_path: auth_path.to_string_lossy().to_string(),
        config_contents: read_optional_text_file(&config_path)?,
        auth_contents: read_optional_text_file(&auth_path)?,
    })
}

fn save_relay_file_in_home(
    home: &std::path::Path,
    kind: &str,
    contents: &str,
) -> anyhow::Result<()> {
    let path = match kind {
        "config" => home.join("config.toml"),
        "auth" => home.join("auth.json"),
        other => anyhow::bail!("未知配置文件类型：{other}"),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, contents)?;
    Ok(())
}

fn read_optional_text_file(path: &std::path::Path) -> anyhow::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(contents),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error.into()),
    }
}

fn open_url(url: &str) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        codexx_core::windows_open_url(url)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("启动系统浏览器失败：{error}"))
    }
}

fn settings_payload(message: &str, failure_context: &str) -> CommandResult<SettingsPayload> {
    match settings_payload_value() {
        Ok(payload) => ok(message, payload),
        Err((error, payload)) => failed(&format!("{failure_context}：{error}"), payload),
    }
}

fn settings_payload_value() -> Result<SettingsPayload, (anyhow::Error, SettingsPayload)> {
    let store = SettingsStore::default();
    let settings_path = codexx_core::paths::default_settings_path()
        .to_string_lossy()
        .to_string();
    match store.load() {
        Ok(settings) => Ok(SettingsPayload {
            settings,
            settings_path,
            user_scripts: user_script_inventory(),
        }),
        Err(error) => Err((
            error,
            SettingsPayload {
                settings: BackendSettings::default(),
                settings_path,
                user_scripts: user_script_inventory(),
            },
        )),
    }
}

fn fallback_settings_payload() -> SettingsPayload {
    SettingsPayload {
        settings: SettingsStore::default().load().unwrap_or_default(),
        settings_path: codexx_core::paths::default_settings_path()
            .to_string_lossy()
            .to_string(),
        user_scripts: user_script_inventory(),
    }
}

fn user_script_inventory() -> Value {
    default_user_script_manager()
        .inventory()
        .unwrap_or_else(|error| {
            json!({
                "enabled": true,
                "scripts": [],
                "error": error.to_string()
            })
        })
}

fn failed_script_market_payload(message: &str) -> ScriptMarketPayload {
    ScriptMarketPayload {
        market: json!({
            "status": "failed",
            "message": message,
            "indexUrl": script_market::DEFAULT_MARKET_INDEX_URL,
            "updatedAt": "",
            "scripts": []
        }),
        user_scripts: user_script_inventory(),
    }
}

fn script_market_payload_from_manifest(
    manifest: &ScriptMarketManifest,
    status: &str,
    message: &str,
) -> ScriptMarketPayload {
    let user_scripts = user_script_inventory();
    let installed = installed_market_versions(&user_scripts);
    let scripts = manifest
        .scripts
        .iter()
        .map(|script| market_script_payload(script, &installed))
        .collect::<Vec<_>>();
    ScriptMarketPayload {
        market: json!({
            "status": status,
            "message": message,
            "indexUrl": script_market::DEFAULT_MARKET_INDEX_URL,
            "updatedAt": manifest.updated_at.clone().unwrap_or_default(),
            "scripts": scripts
        }),
        user_scripts,
    }
}

fn installed_market_versions(user_scripts: &Value) -> BTreeMap<String, String> {
    user_scripts
        .get("scripts")
        .and_then(Value::as_array)
        .map(|scripts| {
            scripts
                .iter()
                .filter_map(|script| {
                    let id = script.get("market_id").and_then(Value::as_str)?;
                    if id.is_empty() {
                        return None;
                    }
                    let version = script
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    Some((id.to_string(), version))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn market_script_payload(script: &MarketScript, installed: &BTreeMap<String, String>) -> Value {
    let installed_version = installed.get(&script.id).cloned().unwrap_or_default();
    let is_installed = !installed_version.is_empty();
    json!({
        "id": script.id,
        "name": script.name,
        "description": script.description,
        "version": script.version,
        "author": script.author,
        "tags": script.tags,
        "homepage": script.homepage,
        "script_url": script.script_url,
        "sha256": script.sha256,
        "installed": is_installed,
        "installedVersion": installed_version,
        "updateAvailable": is_installed && installed.get(&script.id).map(|version| version != &script.version).unwrap_or(false)
    })
}

fn default_user_script_manager() -> UserScriptManager {
    let config_dir = user_scripts_config_dir();
    UserScriptManager::new(
        builtin_user_scripts_dir(),
        config_dir.join("user_scripts"),
        config_dir.join("user_scripts.json"),
    )
}

fn user_scripts_config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(roaming) = std::env::var_os("APPDATA") {
            return PathBuf::from(roaming).join("CodexX");
        }
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| directories::BaseDirs::new().map(|dirs| dirs.home_dir().join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
        .join("CodexX")
}

fn builtin_user_scripts_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .map(|path| path.join("user_scripts"))
        .unwrap_or_else(|| PathBuf::from("user_scripts"))
}

fn diagnostics_report() -> String {
    let (codex_app_path, entrypoints, latest_launch) = load_overview_payload();
    let overview = ok(
        "概览已加载。",
        OverviewPayload {
            codex_version: codex_app_path
                .as_deref()
                .and_then(codexx_core::app_paths::codex_app_version),
            codex_app: path_state(codex_app_path),
            silent_shortcut: shortcut_state(entrypoints.silent_shortcut),
            management_shortcut: shortcut_state(entrypoints.management_shortcut),
            latest_launch,
            current_version: codexx_core::version::VERSION.to_string(),
            update_status: "not_checked".to_string(),
            settings_path: codexx_core::paths::default_settings_path()
                .to_string_lossy()
                .to_string(),
            logs_path: codexx_core::paths::default_diagnostic_log_path()
                .to_string_lossy()
                .to_string(),
        },
    );
    let settings = SettingsStore::default().load().unwrap_or_default();
    let generated_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    serde_json::to_string_pretty(&json!({
        "generatedAtMs": generated_at_ms,
        "version": codexx_core::version::VERSION,
        "overview": overview.payload,
        "settings": settings,
        "logs": {
            "diagnosticLogPath": codexx_core::paths::default_diagnostic_log_path(),
            "latestStatusPath": codexx_core::paths::default_latest_status_path()
        },
        "platform": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH
        }
    }))
    .unwrap_or_else(|error| format!("诊断报告序列化失败：{error}"))
}

fn load_overview_payload() -> (
    Option<PathBuf>,
    install::EntryPointState,
    Option<LaunchStatus>,
) {
    let settings = SettingsStore::default().load().unwrap_or_default();
    (
        codexx_core::app_paths::resolve_codex_app_dir_with_saved(
            None,
            Some(settings.codex_app_path.as_str()),
        ),
        install::inspect_entrypoints(),
        StatusStore::default().load_latest().unwrap_or(None),
    )
}

fn install_background_failure(action: &str, error: impl std::fmt::Display) -> InstallActionResult {
    let state = install::inspect_entrypoints();
    InstallActionResult {
        status: "failed".to_string(),
        message: format!("{action}后台任务失败：{error}"),
        silent_shortcut: state.silent_shortcut,
        management_shortcut: state.management_shortcut,
    }
}

fn watcher_payload() -> WatcherPayload {
    let flag = codexx_core::watcher::default_watcher_disabled_flag();
    WatcherPayload {
        enabled: !flag.exists(),
        disabled_flag: flag.to_string_lossy().to_string(),
    }
}

fn read_tail(path: &Path, max_lines: usize) -> std::io::Result<String> {
    let contents = fs::read_to_string(path)?;
    let mut lines = contents.lines().rev().take(max_lines).collect::<Vec<_>>();
    lines.reverse();
    Ok(lines.join("\n"))
}

fn path_state(path: Option<PathBuf>) -> PathState {
    match path {
        Some(path) => PathState {
            status: "found".to_string(),
            path: Some(path.to_string_lossy().to_string()),
        },
        None => PathState {
            status: "missing".to_string(),
            path: None,
        },
    }
}

fn shortcut_state(shortcut: install::ShortcutState) -> PathState {
    PathState {
        status: if shortcut.installed {
            "installed".to_string()
        } else {
            "missing".to_string()
        },
        path: shortcut.path,
    }
}

fn ok<T: Serialize>(message: &str, payload: T) -> CommandResult<T> {
    CommandResult {
        status: "ok".to_string(),
        message: message.to_string(),
        payload,
    }
}

fn failed<T: Serialize>(message: &str, payload: T) -> CommandResult<T> {
    CommandResult {
        status: "failed".to_string(),
        message: message.to_string(),
        payload,
    }
}

fn default_debug_port() -> u16 {
    9329
}

fn default_helper_port() -> u16 {
    58321
}

fn default_log_lines() -> usize {
    200
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_version_returns_structured_payload() {
        let result = backend_version();

        assert_eq!(result.status, "ok");
        assert!(!result.payload.version.is_empty());
    }

    #[test]
    fn startup_options_returns_structured_payload() {
        let result = startup_options();

        assert_eq!(result.status, "ok");
        assert_eq!(result.payload.launch_panel, startup_is_launch_panel());
    }

    #[test]
    fn startup_options_honors_show_update_environment() {
        unsafe {
            std::env::set_var("CODEXX_SHOW_UPDATE", "1");
        }

        let result = startup_options();

        unsafe {
            std::env::remove_var("CODEXX_SHOW_UPDATE");
        }

        assert_eq!(result.status, "ok");
        assert!(result.payload.show_update);
    }

    #[test]
    fn startup_options_honors_show_update_argument() {
        assert!(should_show_update(
            ["codexgo-manager.exe", "--show-update"],
            None
        ));
    }

    #[test]
    fn theme_market_validation_requires_safe_download_urls() {
        let valid = json!({
            "themes": [{"id": "codexgo-blue", "theme_url": "https://example.com/theme.json"}]
        });
        assert!(validate_theme_market(&valid).is_ok());

        let invalid = json!({
            "themes": [{"id": "../theme", "theme_url": "file:///tmp/theme.json"}]
        });
        assert!(validate_theme_market(&invalid).is_err());
    }

    #[test]
    fn theme_hash_validation_rejects_tampered_content() {
        let expected = format!("{:x}", Sha256::digest(b"theme"));
        assert!(verify_theme_hash(b"theme", &expected, "主题配置").is_ok());
        assert!(verify_theme_hash(b"tampered", &expected, "主题配置").is_err());
    }

    #[test]
    fn overview_contains_expected_operational_fields() {
        let result = tauri::async_runtime::block_on(load_overview());

        assert_eq!(result.status, "ok");
        assert!(!result.payload.current_version.is_empty());
        assert!(
            result.payload.codex_version.is_none()
                || result
                    .payload
                    .codex_version
                    .as_deref()
                    .is_some_and(|version| !version.is_empty())
        );
        assert!(matches!(
            result.payload.codex_app.status.as_str(),
            "found" | "missing"
        ));
        assert!(matches!(
            result.payload.silent_shortcut.status.as_str(),
            "installed" | "missing"
        ));
    }

    #[test]
    fn update_download_requires_release_payload() {
        let result = tauri::async_runtime::block_on(download_update(
            None,
            tauri::ipc::Channel::new(|_| Ok(())),
        ));

        assert_eq!(result.status, "failed");
        assert!(result.message.contains("请先检查更新"));
    }

    #[test]
    fn watcher_state_returns_disabled_flag_path() {
        let result = load_watcher_state();

        assert_eq!(result.status, "ok");
        assert!(result.payload.disabled_flag.contains("watcher.disabled"));
    }

    #[test]
    fn missing_logs_return_failed_status() {
        let result = read_latest_logs(LogRequest { lines: 25 });

        if result.payload.text.is_empty() {
            assert_eq!(result.status, "failed");
        }
    }

    #[test]
    fn relay_payload_does_not_expose_token_text() {
        let payload = relay_payload(
            codexx_core::relay_config::RelayStatus {
                authenticated: true,
                auth_source: "registry.json".to_string(),
                account_label: Some("user@example.test".to_string()),
                config_path: "config.toml".to_string(),
                configured: true,
                requires_openai_auth: true,
                has_bearer_token: true,
            },
            None,
        );
        let text = serde_json::to_string(&payload).unwrap();

        assert!(!text.contains("sk-"));
        assert!(text.contains("hasBearerToken"));
    }

    #[test]
    fn aggregate_relay_injection_writes_local_proxy_without_chatgpt_auth() {
        let temp = tempfile::tempdir().unwrap();

        let result = apply_aggregate_relay_injection_to_home(temp.path());
        let config = std::fs::read_to_string(temp.path().join("config.toml")).unwrap();

        assert_eq!(result.status, "ok");
        assert!(result.payload.configured);
        assert!(!result.payload.authenticated);
        assert!(config.contains(r#"base_url = "http://127.0.0.1:58321/v1""#));
        assert!(config.contains(r#"experimental_bearer_token = "codex-plus-aggregate""#));
    }

    #[test]
    fn relay_files_payload_reads_config_and_auth_contents() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(
            temp.path().join("config.toml"),
            "model_provider = \"custom\"\n",
        )
        .unwrap();
        std::fs::write(
            temp.path().join("auth.json"),
            "{\"OPENAI_API_KEY\":\"sk-test\"}\n",
        )
        .unwrap();

        let payload = relay_files_payload_from_home(temp.path()).unwrap();

        assert!(payload.config_path.ends_with("config.toml"));
        assert!(payload.auth_path.ends_with("auth.json"));
        assert_eq!(payload.config_contents, "model_provider = \"custom\"\n");
        assert_eq!(payload.auth_contents, "{\"OPENAI_API_KEY\":\"sk-test\"}\n");
    }

    #[test]
    fn env_conflict_commands_ignore_codex_home_and_remove_openai_vars() {
        let test_openai_name = "OPENAI_CODEX_PLUS_ENV_CONFLICT_TEST";
        let previous_openai = std::env::var_os(test_openai_name);
        let previous_codex_home = std::env::var_os("CODEX_HOME");
        let temp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var(test_openai_name, "sk-test");
            std::env::set_var("CODEX_HOME", temp.path());
        }

        let check = check_env_conflicts();
        assert_eq!(check.status, "ok");
        assert!(
            check
                .payload
                .conflicts
                .iter()
                .any(|item| item.name == test_openai_name)
        );
        assert!(
            !check
                .payload
                .conflicts
                .iter()
                .any(|item| item.name == "CODEX_HOME")
        );

        codexx_core::env_conflicts::remove_process_env_conflicts_for_tests(
            &[test_openai_name.to_string(), "CODEX_HOME".to_string()],
            codexx_core::paths::default_app_state_dir().join("test-backups"),
        )
        .unwrap();
        assert!(std::env::var_os(test_openai_name).is_none());
        assert_eq!(
            std::env::var_os("CODEX_HOME"),
            Some(temp.path().as_os_str().to_os_string())
        );

        unsafe {
            match previous_openai {
                Some(value) => std::env::set_var(test_openai_name, value),
                None => std::env::remove_var(test_openai_name),
            }
            match previous_codex_home {
                Some(value) => std::env::set_var("CODEX_HOME", value),
                None => std::env::remove_var("CODEX_HOME"),
            }
        }
    }

    #[test]
    fn delete_local_session_falls_back_when_requested_db_no_longer_contains_thread() {
        let temp = tempfile::tempdir().unwrap();
        let previous_codex_home = std::env::var_os("CODEX_HOME");
        let codex_home = temp.path().join("codex-home");
        let sqlite_dir = codex_home.join("sqlite");
        std::fs::create_dir_all(&sqlite_dir).unwrap();
        let stale_db = sqlite_dir.join("codex-dev.db");
        let active_db = sqlite_dir.join("state_5.sqlite");
        let rollout_path = temp.path().join("rollout.jsonl");
        std::fs::write(&rollout_path, "{\"type\":\"message\"}\n").unwrap();
        let stale = rusqlite::Connection::open(&stale_db).unwrap();
        stale
            .execute(
                "CREATE TABLE threads (id TEXT PRIMARY KEY, rollout_path TEXT, title TEXT)",
                [],
            )
            .unwrap();
        drop(stale);
        let active = rusqlite::Connection::open(&active_db).unwrap();
        active
            .execute(
                "CREATE TABLE threads (id TEXT PRIMARY KEY, rollout_path TEXT, title TEXT)",
                [],
            )
            .unwrap();
        active
            .execute(
                "INSERT INTO threads VALUES ('t1', ?1, 'Active Thread')",
                [rollout_path.to_string_lossy().to_string()],
            )
            .unwrap();
        drop(active);

        unsafe {
            std::env::set_var("CODEX_HOME", &codex_home);
        }
        let result = delete_local_session(DeleteLocalSessionRequest {
            session_id: "t1".to_string(),
            title: "Active Thread".to_string(),
            db_path: Some(stale_db.to_string_lossy().to_string()),
        });
        unsafe {
            if let Some(value) = previous_codex_home {
                std::env::set_var("CODEX_HOME", value);
            } else {
                std::env::remove_var("CODEX_HOME");
            }
        }

        assert_eq!(result.status, "ok");
        assert_eq!(
            result.payload.status,
            codexx_core::models::DeleteStatus::LocalDeleted
        );
        let active = rusqlite::Connection::open(&active_db).unwrap();
        assert_eq!(
            active
                .query_row("SELECT COUNT(*) FROM threads WHERE id = 't1'", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );
    }

    #[test]
    fn list_local_sessions_deduplicates_threads_across_current_and_legacy_dbs() {
        let temp = tempfile::tempdir().unwrap();
        let previous_codex_home = std::env::var_os("CODEX_HOME");
        let codex_home = temp.path().join("codex-home");
        let sqlite_dir = codex_home.join("sqlite");
        std::fs::create_dir_all(&sqlite_dir).unwrap();
        let current_db = sqlite_dir.join("state_5.sqlite");
        let legacy_db = codex_home.join("state_5.sqlite");
        create_minimal_thread_db(&current_db, "t1", "Current Copy", 100);
        create_minimal_thread_db(&legacy_db, "t1", "Legacy Copy", 200);

        unsafe {
            std::env::set_var("CODEX_HOME", &codex_home);
        }
        let result = list_local_sessions();
        restore_codex_home(previous_codex_home);

        assert_eq!(result.status, "ok");
        assert_eq!(result.payload.sessions.len(), 1);
        assert_eq!(result.payload.sessions[0].id, "t1");
        assert_eq!(result.payload.sessions[0].title, "Legacy Copy");
        assert_eq!(
            result.payload.sessions[0].db_path,
            legacy_db.to_string_lossy()
        );
    }

    #[test]
    fn delete_local_session_removes_duplicate_threads_from_all_candidate_dbs() {
        let temp = tempfile::tempdir().unwrap();
        let previous_codex_home = std::env::var_os("CODEX_HOME");
        let codex_home = temp.path().join("codex-home");
        let sqlite_dir = codex_home.join("sqlite");
        std::fs::create_dir_all(&sqlite_dir).unwrap();
        let current_db = sqlite_dir.join("state_5.sqlite");
        let legacy_db = codex_home.join("state_5.sqlite");
        create_minimal_thread_db(&current_db, "t1", "Current Copy", 100);
        create_minimal_thread_db(&legacy_db, "t1", "Legacy Copy", 200);

        unsafe {
            std::env::set_var("CODEX_HOME", &codex_home);
        }
        let result = delete_local_session(DeleteLocalSessionRequest {
            session_id: "t1".to_string(),
            title: "Legacy Copy".to_string(),
            db_path: Some(legacy_db.to_string_lossy().to_string()),
        });
        restore_codex_home(previous_codex_home);

        assert_eq!(result.status, "ok");
        assert_eq!(thread_count(&current_db, "t1"), 0);
        assert_eq!(thread_count(&legacy_db, "t1"), 0);
    }

    fn create_minimal_thread_db(path: &Path, id: &str, title: &str, updated_at_ms: i64) {
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute(
            "CREATE TABLE threads (id TEXT PRIMARY KEY, rollout_path TEXT, title TEXT, updated_at_ms INTEGER)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO threads VALUES (?1, '', ?2, ?3)",
            (id, title, updated_at_ms),
        )
        .unwrap();
    }

    fn thread_count(path: &Path, id: &str) -> i64 {
        let db = rusqlite::Connection::open(path).unwrap();
        db.query_row("SELECT COUNT(*) FROM threads WHERE id = ?1", [id], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    }

    fn restore_codex_home(previous: Option<std::ffi::OsString>) {
        unsafe {
            if let Some(value) = previous {
                std::env::set_var("CODEX_HOME", value);
            } else {
                std::env::remove_var("CODEX_HOME");
            }
        }
    }

    #[test]
    fn apply_relay_profile_to_home_with_switch_rules_preserves_custom_provider_id() {
        let temp = tempfile::tempdir().unwrap();
        let profile = RelayProfile {
            relay_mode: codexx_core::settings::RelayMode::PureApi,
            protocol: codexx_core::settings::RelayProtocol::Responses,
            config_contents: "model_provider = \"ai\"\nmodel = \"gpt-image-2\"\n\n[model_providers.ai]\nname = \"ai\"\nwire_api = \"responses\"\nrequires_openai_auth = true\nbase_url = \"https://ahg.codes\"\n"
                .to_string(),
            auth_contents: "{}\n".to_string(),
            ..RelayProfile::default()
        };

        codexx_core::relay_config::apply_relay_profile_to_home_with_switch_rules(
            temp.path(),
            &profile,
            "",
        )
        .unwrap();

        let applied = std::fs::read_to_string(temp.path().join("config.toml")).unwrap();
        assert!(applied.contains("model_provider = \"ai\""));
        assert!(applied.contains("[model_providers.ai]"));
        assert!(!applied.contains("[model_providers.custom]"));
    }

    #[test]
    fn save_relay_file_in_home_only_allows_known_files() {
        let temp = tempfile::tempdir().unwrap();

        save_relay_file_in_home(temp.path(), "config", "model = \"gpt-5\"\n").unwrap();
        save_relay_file_in_home(temp.path(), "auth", "{}\n").unwrap();

        assert_eq!(
            std::fs::read_to_string(temp.path().join("config.toml")).unwrap(),
            "model = \"gpt-5\"\n"
        );
        assert_eq!(
            std::fs::read_to_string(temp.path().join("auth.json")).unwrap(),
            "{}\n"
        );
        assert!(save_relay_file_in_home(temp.path(), "../bad", "").is_err());
    }

    #[test]
    fn normalize_settings_before_save_preserves_profile_context_until_manual_extract() {
        let settings = BackendSettings {
            relay_common_config_contents: "[mcp_servers.context7]\ncommand = \"npx\"\n".to_string(),
            relay_profiles: vec![RelayProfile {
                use_common_config: false,
                config_contents: "model = \"gpt-5\"\n\n[mcp_servers.context7]\ncommand = \"npx\"\n"
                    .to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };

        let normalized = normalize_settings_before_save(settings);

        assert!(
            normalized.relay_profiles[0]
                .config_contents
                .contains("model = \"gpt-5\"")
        );
        assert!(
            normalized.relay_profiles[0]
                .config_contents
                .contains("[mcp_servers.context7]")
        );
        assert!(
            normalized
                .relay_context_config_contents
                .contains("[mcp_servers.context7]")
        );
        assert!(
            !normalized
                .relay_common_config_contents
                .contains("[mcp_servers")
        );
    }

    #[test]
    fn reset_image_overlay_settings_preserves_supplier_settings() {
        let temp = tempfile::tempdir().unwrap();
        let settings_path = temp.path().join("settings.json");
        let previous = codexx_core::paths::set_settings_path_for_tests(Some(settings_path));

        let settings = BackendSettings {
            codex_app_image_overlay_enabled: true,
            codex_app_image_overlay_path: "C:\\Users\\me\\Pictures\\overlay.png".to_string(),
            codex_app_image_overlay_opacity: 42,
            active_relay_id: "supplier-a".to_string(),
            relay_profiles: vec![RelayProfile {
                id: "supplier-a".to_string(),
                name: "供应商 A".to_string(),
                relay_mode: codexx_core::settings::RelayMode::PureApi,
                api_key: "sk-test".to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };
        SettingsStore::default().save(&settings).unwrap();

        let result = reset_image_overlay_settings();
        codexx_core::paths::set_settings_path_for_tests(previous);

        assert_eq!(result.status, "ok");
        assert!(!result.payload.settings.codex_app_image_overlay_enabled);
        assert_eq!(result.payload.settings.codex_app_image_overlay_path, "");
        assert_eq!(result.payload.settings.codex_app_image_overlay_opacity, 35);
        assert_eq!(result.payload.settings.active_relay_id, "supplier-a");
        assert_eq!(result.payload.settings.relay_profiles.len(), 1);
        assert_eq!(result.payload.settings.relay_profiles[0].id, "supplier-a");
        assert_eq!(result.payload.settings.relay_profiles[0].api_key, "sk-test");
    }

    #[test]
    fn normalize_settings_before_save_preserves_official_profile_auth() {
        let settings = BackendSettings {
            relay_profiles: vec![RelayProfile {
                relay_mode: codexx_core::settings::RelayMode::Official,
                official_mix_api_key: false,
                auth_contents: r#"{"auth_mode":"chatgpt","tokens":{"access_token":"edited"}}"#
                    .to_string(),
                config_contents: "model_provider = \"custom\"\n".to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };

        let normalized = normalize_settings_before_save(settings);

        let auth_json: serde_json::Value =
            serde_json::from_str(&normalized.relay_profiles[0].auth_contents).unwrap();
        assert_eq!(
            auth_json,
            serde_json::json!({
                "auth_mode": "chatgpt",
                "tokens": {
                    "access_token": "edited"
                }
            })
        );
        assert!(normalized.relay_profiles[0].config_contents.is_empty());
    }

    #[test]
    fn normalize_settings_before_save_strips_common_from_enabled_profile() {
        let settings = BackendSettings {
            relay_common_config_contents: r#"model_reasoning_effort = "high"

[features]
goals = true

[plugins."superpowers@openai-curated"]
enabled = true
"#
            .to_string(),
            relay_profiles: vec![RelayProfile {
                use_common_config: true,
                config_contents: r#"model = "gpt-5"
model_reasoning_effort = "high"

[features]
goals = true
model_reasoning_effort = "high"

[plugins."superpowers@openai-curated"]
enabled = true
"#
                .to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };

        let normalized = normalize_settings_before_save(settings);
        let config = &normalized.relay_profiles[0].config_contents;

        assert!(config.contains("model = \"gpt-5\""));
        assert!(!config.contains("model_reasoning_effort"));
        assert!(!config.contains("[features]"));
        assert!(!config.contains("[plugins.\"superpowers@openai-curated\"]"));
    }

    #[test]
    fn normalize_settings_before_save_repairs_invalid_profile_common_duplication() {
        let settings = BackendSettings {
            relay_common_config_contents: r#"model_reasoning_effort = "high"

[marketplaces.openai-bundled]
last_updated = "2026-05-25T11:52:46Z"
"#
            .to_string(),
            relay_profiles: vec![RelayProfile {
                use_common_config: true,
                config_contents: r#"model = "gpt-5"
model_reasoning_effort = "high"

[marketplaces.openai-bundled]
last_updated = "2026-05-25T11:52:46Z"

[marketplaces.openai-bundled]
last_updated = "2026-05-25T11:52:46Z"
"#
                .to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };

        let normalized = normalize_settings_before_save(settings);
        let config = &normalized.relay_profiles[0].config_contents;

        assert!(config.contains("model = \"gpt-5\""));
        assert!(!config.contains("model_reasoning_effort"));
        assert!(!config.contains("[marketplaces.openai-bundled]"));
    }

    #[test]
    fn normalize_settings_before_save_removes_model_catalog_from_common_config() {
        let settings = BackendSettings {
            relay_common_config_contents: r#"model_catalog_json = "C:\\Users\\Administrator\\.codex\\model-catalogs\\relay-a.json"
model_catalog_json = 'C:\Users\Administrator\.codex\model-catalogs\relay-b.json'
model_reasoning_effort = "high"
"#
            .to_string(),
            ..BackendSettings::default()
        };

        let normalized = normalize_settings_before_save(settings);

        assert!(
            !normalized
                .relay_common_config_contents
                .contains("model_catalog_json")
        );
        assert!(
            normalized
                .relay_common_config_contents
                .contains("model_reasoning_effort = \"high\"")
        );
    }

    #[test]
    fn context_entry_commands_update_settings_payload() {
        let settings = BackendSettings::default();
        let upsert = upsert_context_entry(ContextEntryRequest {
            settings: settings.clone(),
            kind: "mcp".to_string(),
            id: "context7".to_string(),
            toml_body: "command = \"npx\"\n".to_string(),
        });

        assert_eq!(upsert.status, "ok");
        assert!(
            upsert
                .payload
                .settings
                .relay_context_config_contents
                .contains("[mcp_servers.context7]")
        );

        let listed = list_context_entries(ContextSettingsRequest {
            settings: upsert.payload.settings.clone(),
        });
        assert_eq!(listed.payload.entries.mcp_servers[0].id, "context7");

        let deleted = delete_context_entry(ContextDeleteRequest {
            settings: upsert.payload.settings,
            kind: "mcp".to_string(),
            id: "context7".to_string(),
        });
        assert_eq!(deleted.status, "ok");
        assert!(
            !deleted
                .payload
                .settings
                .relay_context_config_contents
                .contains("[mcp_servers.context7]")
        );
    }

    #[test]
    fn open_external_url_rejects_non_http_urls() {
        let result = open_external_url("file:///C:/Windows/win.ini".to_string());

        assert_eq!(result.status, "failed");
        assert!(result.message.contains("只允许打开 http 或 https 链接"));
    }

    #[test]
    fn quick_scd_profile_sets_default_audio_transcription_model() {
        let profile = quick_relay_profile("sk-test", RelayMode::PureApi, false);

        assert_eq!(QUICK_AUDIO_TRANSCRIPTION_MODEL, "gpt-4o-transcribe");
        assert_eq!(
            profile.audio_transcription_model,
            QUICK_AUDIO_TRANSCRIPTION_MODEL
        );
    }

    #[test]
    fn upserting_quick_profile_preserves_other_profiles_audio_models() {
        let mut settings = BackendSettings {
            relay_profiles: vec![RelayProfile {
                id: "custom-provider".to_string(),
                audio_transcription_model: "whisper-custom".to_string(),
                ..RelayProfile::default()
            }],
            ..BackendSettings::default()
        };

        upsert_quick_relay_profile(
            &mut settings,
            quick_relay_profile("sk-test", RelayMode::PureApi, false),
        );

        assert_eq!(settings.relay_profiles[0].id, "custom-provider");
        assert_eq!(
            settings.relay_profiles[0].audio_transcription_model,
            "whisper-custom"
        );
    }

    #[test]
    fn quick_launch_audio_sync_only_updates_scd_profile() {
        let mut settings = BackendSettings {
            relay_profiles: vec![
                RelayProfile {
                    id: QUICK_PROFILE_ID.to_string(),
                    audio_transcription_model: String::new(),
                    ..RelayProfile::default()
                },
                RelayProfile {
                    id: "custom-provider".to_string(),
                    audio_transcription_model: "whisper-custom".to_string(),
                    ..RelayProfile::default()
                },
            ],
            ..BackendSettings::default()
        };

        sync_quick_launch_audio_model(&mut settings, QUICK_PROFILE_ID);
        assert_eq!(
            settings.relay_profiles[0].audio_transcription_model,
            QUICK_AUDIO_TRANSCRIPTION_MODEL
        );
        assert_eq!(
            settings.relay_profiles[1].audio_transcription_model,
            "whisper-custom"
        );

        sync_quick_launch_audio_model(&mut settings, "custom-provider");
        assert_eq!(
            settings.relay_profiles[1].audio_transcription_model,
            "whisper-custom"
        );
    }

    #[test]
    fn quick_profile_model_filter_groups_and_sorts_selected_families() {
        let models = collect_quick_profile_models(
            vec![
                "gpt-5.4".to_string(),
                "gpt-5.5".to_string(),
                "gpt-4o-mini-transcribe".to_string(),
                "gpt-image-1".to_string(),
                "claude-4-sonnet".to_string(),
                "Claude-4-opus".to_string(),
                "gemini-2.5-flash".to_string(),
                "gemini-2.5-pro-image".to_string(),
                "grok-3".to_string(),
                "grok1.5-turbo".to_string(),
                "grok-1.5-turbo".to_string(),
                "grok-video".to_string(),
            ],
            QuickModelFamilies {
                gpt: true,
                claude: true,
                gemini: true,
                grok: true,
            },
        )
        .unwrap();

        assert_eq!(
            models,
            vec![
                "gpt-5.5",
                "gpt-5.4",
                "claude-4-sonnet",
                "Claude-4-opus",
                "gemini-2.5-flash",
                "grok-3",
            ]
        );
    }

    #[test]
    fn quick_profile_model_filter_requires_gpt_models() {
        let error = collect_quick_profile_models(
            vec!["claude-4-sonnet".to_string()],
            QuickModelFamilies {
                gpt: true,
                ..QuickModelFamilies::default()
            },
        )
        .unwrap_err();

        assert!(error.contains("GPT"));
    }

    #[test]
    fn quick_profile_model_filter_rejects_disabled_gpt_family() {
        let error = collect_quick_profile_models(
            vec!["gpt-5.5".to_string()],
            QuickModelFamilies {
                gpt: false,
                ..QuickModelFamilies::default()
            },
        )
        .unwrap_err();

        assert!(error.contains("必选"));
    }
}
