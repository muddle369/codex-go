use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, anyhow, bail, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::model_suffix::{
    build_model_catalog_json, collect_catalog_entries, migrate_model_list_with_suffixes,
};
use crate::settings::{RelayMode, RelayProfile, RelayProtocol};

pub(crate) const PROVIDER: &str = "codexgo-mixed";
pub(crate) const HEADER: &str = "x-codexgo-mixed";
pub(crate) const PATH: &str = "/codexgo-mixed/v1";
const LEGACY_SCD_SUFFIX: &str = "/legacy-scd";
const LEGACY_API_SUFFIX: &str = "/legacy-api";
const OFFICIAL_MODELS: &str = include_str!("../../../assets/codex-models.json");
const OFFICIAL_RESPONSES_BASE: &str = "https://chatgpt.com/backend-api/codex";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    Official,
    Api,
}

impl Channel {
    fn key(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Api => "api",
        }
    }

    fn label(self, profile: &RelayProfile) -> &str {
        match self {
            Self::Official => "官方",
            Self::Api if profile.id == "codexx-quick" => "SCD_Ai",
            Self::Api if matches!(profile.name.trim(), "" | "官方") => "API",
            Self::Api => profile.name.trim(),
        }
    }

    fn alias(self, profile: &RelayProfile, model: &str) -> String {
        let prefix = if self == Self::Api && profile.id == "codexx-quick" {
            "scd-ai"
        } else {
            self.key()
        };
        format!("codexgo-{prefix}/{model}")
    }
}

pub fn enabled_for(profile: &RelayProfile) -> bool {
    profile.relay_mode == RelayMode::Official
        && profile.official_mix_api_key
        && profile.protocol == RelayProtocol::Responses
        && (profile.id == "codexx-quick" || !profile.model_list.trim().is_empty())
}

pub(crate) fn base_url() -> String {
    format!(
        "http://127.0.0.1:{}{PATH}",
        crate::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT
    )
}

pub(crate) fn legacy_api_base_url() -> String {
    format!("{}{LEGACY_API_SUFFIX}", base_url())
}

pub(crate) fn validate_api_base(base: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(base).context("混合 API 模式需要有效的供应商 API 地址")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && !(url.port() == Some(crate::protocol_proxy::DEFAULT_PROTOCOL_PROXY_PORT)
                && matches!(
                    url.host_str(),
                    Some("127.0.0.1" | "[::1]" | "localhost" | "0.0.0.0")
                )),
        "混合 API 模式需要有效的供应商 API 地址，不能使用 CodexGO 网关地址"
    );
    Ok(())
}

pub(crate) fn local_key(api_key: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"CodexGO mixed local transport v1\0");
    hash.update(api_key.as_bytes());
    format!("{:x}", hash.finalize())
}

fn model_entries(contents: &str) -> Option<Vec<Value>> {
    let mut catalog: Value = serde_json::from_str(contents).ok()?;
    match catalog.get_mut("models")?.take() {
        Value::Array(entries) => Some(entries),
        _ => None,
    }
}

fn official_entries(home: &Path) -> anyhow::Result<Vec<Value>> {
    if let Some(mut models) = std::fs::read_to_string(home.join("models_cache.json"))
        .ok()
        .and_then(|contents| model_entries(&contents))
    {
        models.retain(|model| model["visibility"] == "list");
        if !models.is_empty()
            && models.iter().all(|model| {
                model["slug"]
                    .as_str()
                    .is_some_and(|slug| !slug.trim().is_empty())
                    && model["display_name"].is_string()
            })
        {
            return Ok(models);
        }
    }
    let mut models = model_entries(OFFICIAL_MODELS).context("缺少内置官方模型目录")?;
    models.retain(|model| model["visibility"] == "list");
    Ok(models)
}

fn catalog_entry(
    model: &mut Value,
    channel: Channel,
    profile: &RelayProfile,
) -> anyhow::Result<()> {
    let slug = model["slug"].as_str().context("模型目录缺少模型 ID")?;
    let label = model["display_name"].as_str().unwrap_or(slug);
    let display_name = format!("{label} · {}", channel.label(profile));
    model["slug"] = json!(channel.alias(profile, slug));
    model["display_name"] = json!(display_name);
    model["upgrade"] = Value::Null;
    model["use_responses_lite"] = json!(false);
    Ok(())
}

pub(crate) fn catalog(home: &Path, profile: &RelayProfile) -> anyhow::Result<(String, String)> {
    let (models, windows) = migrate_model_list_with_suffixes(&profile.model_list);
    let api_entries = collect_catalog_entries(&models, &windows, "");
    ensure!(!api_entries.is_empty(), "混合模式需要至少一个三方 API 模型");
    let api_default = Channel::Api.alias(profile, &api_entries[0].slug);
    let mut entries = official_entries(home)?;
    for entry in &mut entries {
        catalog_entry(entry, Channel::Official, profile)?;
    }
    let mut api = serde_json::from_str::<Value>(&build_model_catalog_json(
        &api_entries,
        crate::model_suffix::parse_window_token(&profile.context_window),
    ))?;
    for mut entry in api["models"]
        .as_array_mut()
        .context("缺少三方 API 模型目录")?
        .drain(..)
    {
        catalog_entry(&mut entry, Channel::Api, profile)?;
        entries.push(entry);
    }
    Ok((
        serde_json::to_string_pretty(&json!({ "models": entries }))?,
        api_default,
    ))
}

fn resolve_model<'a>(
    home: &Path,
    profile: &RelayProfile,
    alias: &'a str,
    legacy_api: bool,
) -> anyhow::Result<(Channel, &'a str)> {
    if let Some(model) = alias.strip_prefix("codexgo-official/") {
        ensure!(!legacy_api, "三方 API 对话不能切换到官方模型，请新建对话。");
        let path = home.join(crate::relay_config::managed_model_catalog_relative_path(
            profile,
        ));
        let available = match std::fs::read_to_string(path) {
            Ok(contents) => model_entries(&contents)
                .context("混合模型目录无效，请重新启动 Codex。")?
                .iter()
                .any(|entry| entry["visibility"] == "list" && entry["slug"] == alias),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                model_entries(OFFICIAL_MODELS).is_some_and(|entries| {
                    entries
                        .iter()
                        .any(|entry| entry["visibility"] == "list" && entry["slug"] == model)
                })
            }
            Err(error) => return Err(error).context("无法读取混合模型目录，请重新启动 Codex。"),
        };
        if available {
            return Ok((Channel::Official, model));
        }
        bail!("该模型不在当前官方目录中，请重新选择模型。");
    } else if let Some(model) = alias
        .strip_prefix("codexgo-api/")
        .or_else(|| alias.strip_prefix("codexgo-scd-ai/"))
        .or_else(|| legacy_api.then_some(alias))
    {
        let (models, windows) = migrate_model_list_with_suffixes(&profile.model_list);
        if collect_catalog_entries(&models, &windows, "")
            .iter()
            .any(|entry| entry.slug == model)
        {
            return Ok((Channel::Api, model));
        }
        bail!("当前三方供应商不支持原模型，请重新选择模型。");
    }
    bail!("未找到明确的模型渠道，请重新选择模型。");
}

fn normalized_thread_id(thread_id: &str) -> anyhow::Result<String> {
    ensure!(
        thread_id.len() == 36
            && thread_id.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            }),
        "混合模式需要有效的对话 ID，请升级 Codex 或使用纯 API 模式。"
    );
    Ok(thread_id.to_ascii_lowercase())
}

fn check_recorded_thread_channel(
    home: &Path,
    thread_id: &str,
    channel: Channel,
) -> anyhow::Result<()> {
    for path in crate::codex_sqlite::codex_session_db_paths_from_home(home) {
        if !path.try_exists()? {
            continue;
        }
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let has_provider: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('threads') WHERE name = 'model_provider')",
            [],
            |row| row.get(0),
        )?;
        if !has_provider {
            continue;
        }
        let provider = connection
            .query_row(
                "SELECT model_provider FROM threads WHERE id = ?1",
                [thread_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        let recorded = match provider.as_deref() {
            Some("openai") => Channel::Official,
            Some(PROVIDER | "") | None => continue,
            Some(_) => Channel::Api,
        };
        ensure!(
            recorded == channel,
            "官方对话与三方 API 对话不能切换渠道，请新建对话。"
        );
    }
    Ok(())
}

fn bind_thread(home: &Path, thread_id: &str, channel: Channel) -> anyhow::Result<()> {
    let thread_id = normalized_thread_id(thread_id)?;
    static LOCK: Mutex<()> = Mutex::new(());
    let _lock = LOCK.lock().map_err(|_| anyhow!("无法读取对话渠道"))?;
    let directory = home.join("codexgo-mixed-channels");
    let path = directory.join(&thread_id);
    match std::fs::read_to_string(&path) {
        Ok(key) => ensure!(
            key == channel.key() || (key == "scd-ai" && channel == Channel::Api),
            "官方对话与三方 API 对话不能切换渠道，请新建对话。"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            check_recorded_thread_channel(home, &thread_id, channel)?;
            std::fs::create_dir_all(&directory)?;
            crate::settings::atomic_write(&path, channel.key().as_bytes())?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub(crate) struct Request<'a> {
    pub body: &'a str,
    pub path: &'a str,
    pub local_key: &'a str,
    pub authorization: &'a str,
    pub account_id: &'a str,
    pub thread_id: &'a str,
    pub user_agent: &'a str,
}

pub(crate) async fn forward(
    home: &Path,
    profile: &RelayProfile,
    api_key: &str,
    request: Request<'_>,
) -> anyhow::Result<crate::protocol_proxy::UpstreamProxyResponse> {
    forward_to(
        home,
        profile,
        api_key,
        request,
        OFFICIAL_RESPONSES_BASE,
        &crate::relay_config::relay_profile_base_url(profile),
    )
    .await
}

async fn forward_to(
    home: &Path,
    profile: &RelayProfile,
    api_key: &str,
    request: Request<'_>,
    official_base: &str,
    api_base: &str,
) -> anyhow::Result<crate::protocol_proxy::UpstreamProxyResponse> {
    ensure!(
        !api_key.is_empty() && local_key(api_key) == request.local_key,
        "混合网关配置无效，请重新启动 Codex。"
    );
    let path = request.path.strip_prefix(PATH).unwrap_or_default();
    let legacy_path = path
        .strip_prefix(LEGACY_API_SUFFIX)
        .or_else(|| path.strip_prefix(LEGACY_SCD_SUFFIX));
    let suffix = match legacy_path.unwrap_or(path) {
        "/responses" => "/responses",
        "/responses/compact" => "/responses/compact",
        _ => bail!("混合网关不支持此接口"),
    };
    let mut body = serde_json::from_str::<Value>(request.body)?;
    let alias = body["model"].as_str().context("请求没有指定模型")?;
    let (channel, model) = resolve_model(home, profile, alias, legacy_path.is_some())?;
    body["model"] = json!(model);
    let is_stream = body["stream"].as_bool().unwrap_or(false);
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(if request.user_agent.is_empty() {
            "CodexGO"
        } else {
            request.user_agent
        })
        .build()?;
    let mut upstream = match channel {
        Channel::Official => {
            ensure!(
                request.authorization.starts_with("Bearer ") && !request.account_id.is_empty(),
                "官方渠道需要有效的 ChatGPT 登录，请检查 Codex 登录状态。"
            );
            client
                .post(format!("{official_base}{suffix}"))
                .header(reqwest::header::AUTHORIZATION, request.authorization)
                .header("ChatGPT-Account-Id", request.account_id)
        }
        Channel::Api => {
            validate_api_base(api_base)?;
            client
                .post(format!("{}{suffix}", api_base.trim_end_matches('/')))
                .bearer_auth(api_key)
        }
    };
    bind_thread(home, request.thread_id, channel)?;
    if is_stream {
        upstream = upstream.header(reqwest::header::ACCEPT, "text/event-stream");
    }
    let response =
        crate::protocol_proxy::send_upstream_request_for_responses(upstream.json(&body), is_stream)
            .await
            .with_context(|| format!("{}渠道请求失败", channel.label(profile)))?;
    let status_code = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    Ok(crate::protocol_proxy::UpstreamProxyResponse {
        status_code,
        is_stream: is_stream || content_type.contains("text/event-stream"),
        content_type,
        wire_api: crate::protocol_proxy::UpstreamWireApi::Responses,
        response,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;

    async fn mock_upstream(
        status: &'static str,
    ) -> (
        String,
        mpsc::UnboundedReceiver<(String, Value)>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, receiver) = mpsc::unbounded_channel();
        let server = tokio::spawn(async move {
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut headers = String::new();
                loop {
                    let mut line = String::new();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line);
                }
                let headers = headers.to_ascii_lowercase();
                let length = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                let mut body = vec![0; length];
                socket.read_exact(&mut body).await.unwrap();
                sender
                    .send((headers, serde_json::from_slice(&body).unwrap()))
                    .unwrap();
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        (format!("http://{address}"), receiver, server)
    }

    #[tokio::test]
    async fn forwards_same_model_to_selected_channel_without_sharing_credentials_or_falling_back() {
        let home = tempfile::tempdir().unwrap();
        let profile = RelayProfile {
            model_list: "gpt-5.4".into(),
            ..Default::default()
        };
        let (official_base, mut official_requests, official_server) = mock_upstream("200 OK").await;
        let (scd_base, mut scd_requests, scd_server) = mock_upstream("429 Too Many Requests").await;
        let scd_key = "test-scd-token";
        let local = local_key(scd_key);
        let official_thread = "01234567-1234-7777-8888-123456789abc";
        let scd_thread = "01234567-1234-7777-8888-123456789abd";
        let forward = async |alias: &str, thread_id: &str, path: &str, gateway_key: &str| {
            let body = json!({"model": alias, "input": "fixture"}).to_string();
            forward_to(
                home.path(),
                &profile,
                scd_key,
                Request {
                    body: &body,
                    path,
                    local_key: gateway_key,
                    authorization: "Bearer test-chatgpt-token",
                    account_id: "test-chatgpt-account",
                    thread_id,
                    user_agent: "CodexGO tests",
                },
                &official_base,
                &scd_base,
            )
            .await
        };
        let official = "codexgo-official/gpt-5.4";
        let scd = "codexgo-scd-ai/gpt-5.4";
        let responses = "/codexgo-mixed/v1/responses";
        let compact = "/codexgo-mixed/v1/responses/compact";
        let legacy = "/codexgo-mixed/v1/legacy-api/responses";
        let legacy_thread = "01234567-1234-7777-8888-123456789abe";

        assert_eq!(
            forward(official, official_thread, responses, &local)
                .await
                .unwrap()
                .status_code,
            200
        );
        let (headers, body) = official_requests.try_recv().unwrap();
        assert!(headers.starts_with("post /responses http/"));
        assert!(headers.contains("authorization: bearer test-chatgpt-token\r\n"));
        assert!(headers.contains("chatgpt-account-id: test-chatgpt-account\r\n"));
        assert!(!headers.contains(scd_key) && !headers.contains(&local));
        assert_eq!(body["model"], "gpt-5.4");
        assert_eq!(body["input"], "fixture");

        assert_eq!(
            forward(scd, scd_thread, compact, &local)
                .await
                .unwrap()
                .status_code,
            429
        );
        let (headers, body) = scd_requests.try_recv().unwrap();
        assert!(headers.starts_with("post /responses/compact http/"));
        assert!(headers.contains("authorization: bearer test-scd-token\r\n"));
        assert!(!headers.contains("test-chatgpt") && !headers.contains(&local));
        assert_eq!(body["model"], "gpt-5.4");

        assert!(
            forward(official, scd_thread, responses, &local)
                .await
                .is_err()
        );
        assert!(
            forward(scd, official_thread, responses, &local)
                .await
                .is_err()
        );
        assert!(
            forward("gpt-5.4", scd_thread, responses, &local)
                .await
                .is_err()
        );
        assert!(
            forward(scd, scd_thread, responses, "wrong-key")
                .await
                .is_err()
        );
        assert!(matches!(
            official_requests.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        assert!(matches!(
            scd_requests.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        let database = Connection::open(crate::codex_sqlite::codex_session_db_path_from_home(
            home.path(),
        ))
        .unwrap();
        database
            .execute_batch("CREATE TABLE threads (id TEXT PRIMARY KEY, model_provider TEXT)")
            .unwrap();
        database
            .execute("INSERT INTO threads VALUES (?1, 'custom')", [legacy_thread])
            .unwrap();
        let previous_official = "01234567-1234-7777-8888-123456789abf";
        database
            .execute(
                "INSERT INTO threads VALUES (?1, 'openai')",
                [previous_official],
            )
            .unwrap();
        assert!(
            forward(official, legacy_thread, legacy, &local)
                .await
                .is_err()
        );
        assert!(
            forward(official, legacy_thread, responses, &local)
                .await
                .is_err()
        );
        assert_eq!(
            forward("gpt-5.4", legacy_thread, legacy, &local)
                .await
                .unwrap()
                .status_code,
            429
        );
        let (headers, body) = scd_requests.try_recv().unwrap();
        assert!(headers.starts_with("post /responses http/"));
        assert!(headers.contains("authorization: bearer test-scd-token\r\n"));
        assert!(!headers.contains("test-chatgpt"));
        assert_eq!(body["model"], "gpt-5.4");
        assert!(
            forward("gpt-5.4", previous_official, legacy, &local)
                .await
                .is_err()
        );
        assert!(
            forward("old-model-not-in-catalog", legacy_thread, legacy, &local)
                .await
                .err()
                .unwrap()
                .to_string()
                .contains("请重新选择模型")
        );
        let (second_base, mut second_requests, second_server) = mock_upstream("200 OK").await;
        let second_key = "test-second-token";
        let second_local = local_key(second_key);
        let second_profile = RelayProfile {
            id: "another-api".into(),
            name: "Another API".into(),
            config_contents: format!(
                "model_provider = \"custom\"\n[model_providers.custom]\nbase_url = \"{second_base}\"\n"
            ),
            model_list: "gpt-5.4".into(),
            ..Default::default()
        };
        let body = json!({"model": "gpt-5.4", "input": "fixture"}).to_string();
        let request = |local_key| Request {
            body: &body,
            path: legacy,
            local_key,
            authorization: "Bearer test-chatgpt-token",
            account_id: "test-chatgpt-account",
            thread_id: legacy_thread,
            user_agent: "CodexGO tests",
        };
        assert!(
            super::forward(home.path(), &second_profile, second_key, request(&local))
                .await
                .is_err()
        );
        assert_eq!(
            super::forward(
                home.path(),
                &second_profile,
                second_key,
                request(&second_local)
            )
            .await
            .unwrap()
            .status_code,
            200
        );
        let (headers, body) = second_requests.try_recv().unwrap();
        assert!(headers.contains("authorization: bearer test-second-token\r\n"));
        assert!(!headers.contains(scd_key) && !headers.contains("test-chatgpt"));
        assert_eq!(body["model"], "gpt-5.4");
        second_server.abort();
        assert!(matches!(
            official_requests.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        assert!(matches!(
            scd_requests.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        official_server.abort();
        scd_server.abort();
    }

    #[test]
    fn same_model_has_two_distinct_channel_identities() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path();
        let profile = RelayProfile {
            id: "codexx-quick".into(),
            model_list: "gpt-5.4\nclaude-sonnet".into(),
            ..Default::default()
        };
        let (catalog, default_model) = catalog(home, &profile).unwrap();
        assert_eq!(default_model, "codexgo-scd-ai/gpt-5.4");
        assert!(catalog.contains("官方") && catalog.contains("SCD_Ai"));
        assert_eq!(
            resolve_model(home, &profile, &default_model, false).unwrap(),
            (Channel::Api, "gpt-5.4")
        );
        assert_eq!(
            resolve_model(home, &profile, "codexgo-official/gpt-5.4", false).unwrap(),
            (Channel::Official, "gpt-5.4")
        );
        assert!(resolve_model(home, &profile, "gpt-5.4", false).is_err());
        assert!(resolve_model(home, &profile, "codexgo-official/claude-sonnet", false).is_err());
        assert!(resolve_model(home, &profile, "codexgo-scd-ai/gpt-5.4-mini", false).is_err());
        let other = RelayProfile {
            id: "other".into(),
            name: "Another API".into(),
            ..profile
        };
        let (other_catalog, default_model) = super::catalog(home, &other).unwrap();
        assert_eq!(default_model, "codexgo-api/gpt-5.4");
        assert!(other_catalog.contains("· Another API") && !other_catalog.contains("· SCD_Ai"));
    }

    #[test]
    fn official_dispatch_uses_the_installed_catalog_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path();
        let profile = RelayProfile {
            model_list: "gpt-6.3-astra".into(),
            ..Default::default()
        };
        let cache = home.join("models_cache.json");
        std::fs::write(&cache, json!({ "models": [
            { "slug": "gpt-6.3-astra", "display_name": "GPT-6.3 Astra", "visibility": "list", "context_window": 200000 },
            { "slug": "hidden", "display_name": "Hidden", "visibility": "hide" }
        ] }).to_string()).unwrap();
        let (catalog, default_model) = catalog(home, &profile).unwrap();
        assert_eq!(default_model, "codexgo-api/gpt-6.3-astra");
        let entries = model_entries(&catalog).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["display_name"], "GPT-6.3 Astra · 官方");
        assert_eq!(entries[0]["context_window"], 200000);
        let path = home.join(crate::relay_config::managed_model_catalog_relative_path(
            &profile,
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, catalog).unwrap();
        std::fs::write(cache, "invalid cache").unwrap();

        let official = "codexgo-official/gpt-6.3-astra";
        assert_eq!(
            resolve_model(home, &profile, official, false).unwrap(),
            (Channel::Official, "gpt-6.3-astra")
        );
        assert_eq!(
            resolve_model(home, &profile, &default_model, false).unwrap(),
            (Channel::Api, "gpt-6.3-astra")
        );
        assert!(resolve_model(home, &profile, official, true).is_err());
        assert!(resolve_model(home, &profile, "codexgo-official/gpt-5.4", false).is_err());
        assert!(resolve_model(home, &profile, "codexgo-official/hidden", false).is_err());
        assert!(
            official_entries(home)
                .unwrap()
                .iter()
                .any(|entry| entry["slug"] == "gpt-5.4")
        );
    }

    #[test]
    fn existing_thread_keeps_its_first_channel() {
        let home = tempfile::tempdir().unwrap();
        let thread_id = "01234567-1234-7777-8888-123456789abc";
        bind_thread(home.path(), thread_id, Channel::Official).unwrap();
        bind_thread(home.path(), thread_id, Channel::Official).unwrap();
        assert!(bind_thread(home.path(), thread_id, Channel::Api).is_err());
        assert!(bind_thread(home.path(), "../another-dir", Channel::Api).is_err());
    }
}
