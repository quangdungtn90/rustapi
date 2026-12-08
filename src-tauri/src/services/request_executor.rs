use std::path::Path;

use serde::Serialize;
use tokio::time::Instant;

use crate::database::repositories::{
    collection_repo, cookie_repo, history_repo, network_repo, settings_repo,
};
use crate::error::{AppError, AppResult};
use crate::http::auth_injector::apply_auth;
use crate::http::body_builder::TransferProgressSink;
use crate::http::engine::{DownloadProgressSink, NetworkExecutionContext, SseEventSink};
use crate::models::history::{HistorySummary, NewHistoryEntry};
use crate::models::http::{
    AssertionResult, AuthConfig, DownloadResponseOutput, ExtractedVariableResult,
    FileMetadataOutput, HttpRequestInput, HttpResponseOutput, KeyValueItem, ProxyMode,
    SseStreamSummary,
};
use crate::models::network::ResolvedProxyConfig;
use crate::services::post_response;
use crate::services::variable_resolver::{
    redact_secrets_in_text, resolve_with_active_environment,
};
use crate::state::AppState;

/// Resolves the effective proxy configuration (respecting per-request `ProxyMode` & legacy `proxy_url`)
/// and loads all enabled Custom CA certificate PEM bundles.
async fn resolve_network_context(
    state: &AppState,
    db: &sqlx::SqlitePool,
    request: &HttpRequestInput,
) -> AppResult<(NetworkExecutionContext, Vec<String>)> {
    let mut extra_secrets = Vec::new();
    let legacy_custom_url = request
        .settings
        .proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let proxy: Option<ResolvedProxyConfig> = match request.settings.proxy_mode {
        ProxyMode::Direct => None,
        ProxyMode::Custom => legacy_custom_url.map(ResolvedProxyConfig::from_custom_url),
        ProxyMode::Profile => {
            if let Some(ref pid) = request.settings.proxy_profile_id
                && !pid.trim().is_empty()
            {
                network_repo::resolve_proxy_profile(db, &state.secrets, pid).await?
            } else {
                None
            }
        }
        ProxyMode::Inherit => {
            // Backwards compatibility: saved Phase 1/2 requests with explicit proxy_url still honor it
            if let Some(raw) = legacy_custom_url {
                Some(ResolvedProxyConfig::from_custom_url(raw))
            } else {
                network_repo::resolve_default_proxy_profile(db, &state.secrets).await?
            }
        }
    };

    if let Some(ref p) = proxy
        && let Some(ref pw) = p.password
        && !pw.is_empty()
    {
        extra_secrets.push(pw.clone());
    }

    let (ca_pems, ca_fingerprint) = network_repo::load_enabled_ca_bundles(db).await?;

    Ok((
        NetworkExecutionContext {
            proxy,
            ca_pems,
            ca_fingerprint,
        },
        extra_secrets,
    ))
}

/// Combined result returned to Frontend when an HTTP request completes,
/// bundling the newly recorded history summary, any unresolved `{{variable}}` names,
/// extracted variables, and declarative assertion results.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteHttpResult {
    pub response: HttpResponseOutput,
    pub history_entry: Option<HistorySummary>,
    pub unresolved_variables: Vec<String>,
    pub extracted_variables: Vec<ExtractedVariableResult>,
    pub assertion_results: Vec<AssertionResult>,
}

async fn resolve_inherited_auth_if_needed(
    db: &sqlx::SqlitePool,
    input: &mut HttpRequestInput,
) {
    if input.auth == AuthConfig::Inherit
        && let Some(ref req_id) = input.request_id
        && let Ok(inherited) = collection_repo::resolve_inherited_auth(db, req_id).await
    {
        input.auth = inherited;
    }
}

async fn inject_cookie_jar_header(db: &sqlx::SqlitePool, request: &mut HttpRequestInput) {
    if !request.settings.use_cookie_jar {
        return;
    }
    let has_manual_cookie = request
        .headers
        .iter()
        .any(|h| h.enabled && h.key.trim().eq_ignore_ascii_case("cookie"));
    if has_manual_cookie {
        return;
    }
    if let Ok(cookies) = cookie_repo::find_matching_cookies(db, &request.url).await
        && !cookies.is_empty()
    {
        let cookie_header = cookies
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        request.headers.push(KeyValueItem {
            key: "Cookie".to_string(),
            value: cookie_header,
            enabled: true,
        });
    }
}

/// Executes an HTTP request using `AppState` defaults, resolving active environment variables
/// in RAM without mutating DB, and records a redacted summary in SQLite history.
pub async fn execute_and_record(
    state: &AppState,
    input: HttpRequestInput,
) -> AppResult<ExecuteHttpResult> {
    execute_and_record_with_progress(state, input, None).await
}

pub async fn execute_and_record_with_progress(
    state: &AppState,
    mut input: HttpRequestInput,
    progress_sink: Option<TransferProgressSink>,
) -> AppResult<ExecuteHttpResult> {
    let db = state.db_pool().await;
    let settings = settings_repo::get_settings(&db).await?;
    // Snapshot MUST be built from pre-resolution input so secret env values never enter SQLite
    let redacted_snapshot_json = input.redacted_snapshot_json();
    resolve_inherited_auth_if_needed(&db, &mut input).await;
    let mut resolved = resolve_with_active_environment(&db, &state.secrets, &input).await?;
    let auth_meta = apply_auth(&mut resolved.request);
    inject_cookie_jar_header(&db, &mut resolved.request).await;
    for val in auth_meta.sensitive_values {
        if !val.is_empty() && !resolved.secret_values.iter().any(|s| s == &val) {
            resolved.secret_values.push(val);
        }
    }
    let (network_ctx, proxy_secrets) = resolve_network_context(state, &db, &resolved.request).await?;
    for val in proxy_secrets {
        if !val.is_empty() && !resolved.secret_values.iter().any(|s| s == &val) {
            resolved.secret_values.push(val);
        }
    }
    let started = Instant::now();

    match state
        .http
        .execute_with_network(
            &resolved.request,
            &settings,
            &auth_meta.sensitive_headers,
            &network_ctx,
            progress_sink,
        )
        .await
    {
        Ok(mut response) => {
            if !resolved.secret_values.is_empty() {
                response.final_url =
                    redact_secrets_in_text(&response.final_url, &resolved.secret_values);
                response.redirect_chain = response
                    .redirect_chain
                    .into_iter()
                    .map(|hop| redact_secrets_in_text(&hop, &resolved.secret_values))
                    .collect();
            }

            let headers_json =
                serde_json::to_string(&response.headers).unwrap_or_else(|_| "[]".to_string());
            let entry = NewHistoryEntry {
                request_id: input.request_id.clone(),
                method: input.method.as_str().to_string(),
                url: response.final_url.clone(),
                status_code: Some(i64::from(response.status_code)),
                status_text: Some(response.status_text.clone()),
                duration_ms: i64::try_from(response.total_ms).unwrap_or(i64::MAX),
                ttfb_ms: Some(i64::try_from(response.ttfb_ms).unwrap_or(i64::MAX)),
                response_size_bytes: i64::try_from(response.size_bytes).unwrap_or(i64::MAX),
                request_snapshot_json: redacted_snapshot_json,
                response_headers_json: headers_json,
                error_message: None,
            };

            let history_entry = match history_repo::insert_and_prune(
                &db,
                &entry,
                settings.max_history_items,
            )
            .await
            {
                Ok(summary) => Some(summary),
                Err(db_err) => {
                    tracing::warn!(error = %db_err, "Failed to persist request history entry");
                    None
                }
            };

            if resolved.request.settings.use_cookie_jar && !response.cookies.is_empty()
                && let Err(cookie_err) = cookie_repo::store_response_cookies(
                    &db,
                    &response.final_url,
                    &response.cookies,
                )
                .await
            {
                tracing::warn!(error = %cookie_err, "Failed to persist response cookies to jar");
            }

            let (extracted_variables, assertion_results) = post_response::run_post_response(
                &db,
                &state.secrets,
                &input.post_response,
                &response,
            )
            .await;

            Ok(ExecuteHttpResult {
                response,
                history_entry,
                unresolved_variables: resolved.unresolved_variables,
                extracted_variables,
                assertion_results,
            })
        }
        Err(err) => {
            let safe_err_msg = redact_secrets_in_text(&err.to_string(), &resolved.secret_values);
            // Record network and timeout failures in history; skip validation typos and user cancellations
            if matches!(err, AppError::Network(_) | AppError::Timeout(_)) {
                let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                let safe_url = redact_secrets_in_text(&resolved.request.url, &resolved.secret_values);
                let failed_entry = NewHistoryEntry {
                    request_id: input.request_id.clone(),
                    method: input.method.as_str().to_string(),
                    url: safe_url,
                    status_code: None,
                    status_text: None,
                    duration_ms: elapsed,
                    ttfb_ms: None,
                    response_size_bytes: 0,
                    request_snapshot_json: redacted_snapshot_json,
                    response_headers_json: "[]".to_string(),
                    error_message: Some(safe_err_msg.clone()),
                };
                if let Err(db_err) = history_repo::insert_and_prune(
                    &db,
                    &failed_entry,
                    settings.max_history_items,
                )
                .await
                {
                    tracing::warn!(error = %db_err, "Failed to persist failed request history");
                }
            }
            if resolved.secret_values.is_empty() {
                Err(err)
            } else {
                Err(match err {
                    AppError::Validation(_) => AppError::Validation(safe_err_msg),
                    AppError::Network(_) => AppError::Network(safe_err_msg),
                    other => other,
                })
            }
        }
    }
}

/// Writes UTF-8 response body text safely to a user-selected file path.
pub async fn save_text_to_file(file_path: &str, content: &str) -> AppResult<u64> {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Destination file path cannot be empty".to_string(),
        ));
    }
    tokio::fs::write(trimmed, content.as_bytes())
        .await
        .map_err(|e| AppError::Io(format!("Failed to write file '{trimmed}': {e}")))?;
    Ok(content.len() as u64)
}

/// Streams a full HTTP response directly to a file path on disk without buffering into RAM.
pub async fn download_response_to_file(
    state: &AppState,
    input: HttpRequestInput,
    file_path: &str,
) -> AppResult<DownloadResponseOutput> {
    download_response_to_file_with_progress(state, input, file_path, None).await
}

pub async fn download_response_to_file_with_progress(
    state: &AppState,
    mut input: HttpRequestInput,
    file_path: &str,
    progress_sink: Option<DownloadProgressSink>,
) -> AppResult<DownloadResponseOutput> {
    let db = state.db_pool().await;
    let settings = settings_repo::get_settings(&db).await?;
    resolve_inherited_auth_if_needed(&db, &mut input).await;
    let mut resolved = resolve_with_active_environment(&db, &state.secrets, &input).await?;
    let auth_meta = apply_auth(&mut resolved.request);
    inject_cookie_jar_header(&db, &mut resolved.request).await;
    let (network_ctx, _proxy_secrets) =
        resolve_network_context(state, &db, &resolved.request).await?;
    state
        .http
        .download_to_file_with_network(
            &resolved.request,
            &settings,
            file_path,
            &auth_meta.sensitive_headers,
            &network_ctx,
            progress_sink,
        )
        .await
}

pub async fn stream_sse_with_events(
    state: &AppState,
    mut input: HttpRequestInput,
    event_sink: Option<SseEventSink>,
) -> AppResult<SseStreamSummary> {
    let db = state.db_pool().await;
    let settings = settings_repo::get_settings(&db).await?;
    resolve_inherited_auth_if_needed(&db, &mut input).await;
    let mut resolved = resolve_with_active_environment(&db, &state.secrets, &input).await?;
    let auth_meta = apply_auth(&mut resolved.request);
    inject_cookie_jar_header(&db, &mut resolved.request).await;

    let has_accept = resolved
        .request
        .headers
        .iter()
        .any(|h| h.enabled && h.key.trim().eq_ignore_ascii_case("accept"));
    if !has_accept {
        resolved.request.headers.push(KeyValueItem {
            key: "Accept".to_string(),
            value: "text/event-stream".to_string(),
            enabled: true,
        });
    }

    let (network_ctx, _proxy_secrets) =
        resolve_network_context(state, &db, &resolved.request).await?;

    state
        .http
        .stream_sse_with_network(
            &resolved.request,
            &settings,
            &auth_meta.sensitive_headers,
            &network_ctx,
            event_sink,
        )
        .await
}

/// Inspects basic file metadata (name & byte size) without reading file contents into memory.
pub async fn inspect_file_metadata(file_path: &str) -> AppResult<FileMetadataOutput> {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("File path cannot be empty".to_string()));
    }
    let path = Path::new(trimmed);
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| AppError::Io(format!("Failed to inspect file '{trimmed}': {e}")))?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!(
            "Path is not a regular file: '{trimmed}'"
        )));
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(trimmed)
        .to_string();

    Ok(FileMetadataOutput {
        file_path: trimmed.to_string(),
        file_name,
        size_bytes: meta.len(),
    })
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::database::repositories::environment_repo;
    use crate::http::engine::HttpEngine;
    use crate::models::environment::UpsertVariableInput;
    use crate::models::history::HistoryQuery;
    use crate::models::http::{AuthConfig, HttpMethod, KeyValueItem, RequestBody, RequestSettings};
    use crate::security::log_redactor::REDACTED_VALUE;

    async fn spawn_simple_server(body: String) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let body = body.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let _ = socket.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (format!("http://{addr}"), handle)
    }

    async fn spawn_echo_request_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let body = serde_json::json!({ "raw": req }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn executes_and_records_redacted_history_entry() {
        let (base_url, server) = spawn_simple_server(r#"{"ok":true}"#.to_string()).await;
        let pool = init_in_memory_pool().await.expect("pool");
        let engine = HttpEngine::new().expect("engine");
        let state = AppState::new_for_test(pool, engine);

        let input = HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Get,
            url: format!("{base_url}/secure"),
            query_params: vec![],
            headers: vec![
                KeyValueItem {
                    key: "Authorization".to_string(),
                    value: "Bearer top-secret-token".to_string(),
                    enabled: true,
                },
                KeyValueItem {
                    key: "Accept".to_string(),
                    value: "application/json".to_string(),
                    enabled: true,
                },
            ],
            auth: AuthConfig::None,
            body: RequestBody::None,
            settings: RequestSettings::default(),
            post_response: Default::default(),
        };

        let result = execute_and_record(&state, input).await.expect("execute");
        assert_eq!(result.response.status_code, 200);
        let entry = result.history_entry.expect("history recorded");
        assert_eq!(entry.status_code, Some(200));

        // Ensure stored snapshot redacted Authorization header
        let db = state.db_pool().await;
        let detail = history_repo::get_by_id(&db, &entry.id)
            .await
            .expect("detail");
        assert!(!detail.request_snapshot_json.contains("top-secret-token"));
        assert!(detail.request_snapshot_json.contains(REDACTED_VALUE));
        assert!(detail.request_snapshot_json.contains("application/json"));

        server.abort();
    }

    #[tokio::test]
    async fn resolves_active_environment_variables_and_keeps_secrets_out_of_history() {
        let (base_url, server) = spawn_echo_request_server().await;
        let pool = init_in_memory_pool().await.expect("pool");
        let engine = HttpEngine::new().expect("engine");
        let state = AppState::new_for_test(pool, engine);

        let db = state.db_pool().await;
        let env = environment_repo::create_environment(&db, "Dev")
            .await
            .expect("create env");
        environment_repo::set_active_environment(&db, Some(&env.id))
            .await
            .expect("activate");
        environment_repo::save_environment_variables(
            &db,
            &state.secrets,
            &env.id,
            &[
                UpsertVariableInput {
                    id: None,
                    key: "base_url".to_string(),
                    value: Some(base_url.clone()),
                    is_secret: false,
                    enabled: true,
                },
                UpsertVariableInput {
                    id: None,
                    key: "secret_key".to_string(),
                    value: Some("ultra-secret-999".to_string()),
                    is_secret: true,
                    enabled: true,
                },
            ],
        )
        .await
        .expect("save vars");

        let input = HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Get,
            url: "{{base_url}}/v1/profile".to_string(),
            query_params: vec![KeyValueItem {
                key: "api_key".to_string(),
                value: "{{secret_key}}".to_string(),
                enabled: true,
            }],
            headers: vec![KeyValueItem {
                key: "Authorization".to_string(),
                value: "Bearer {{secret_key}}".to_string(),
                enabled: true,
            }],
            auth: AuthConfig::None,
            body: RequestBody::None,
            settings: RequestSettings::default(),
            post_response: Default::default(),
        };

        let result = execute_and_record(&state, input).await.expect("execute");
        assert_eq!(result.response.status_code, 200);
        assert!(result.unresolved_variables.is_empty());

        // Server received resolved secret values
        let echoed: serde_json::Value = serde_json::from_str(&result.response.body).unwrap();
        let raw_req = echoed["raw"].as_str().unwrap();
        assert!(raw_req.contains("api_key=ultra-secret-999"));
        assert!(raw_req.to_ascii_lowercase().contains("authorization: bearer ultra-secret-999"));

        // History URL and snapshot NEVER contain the plaintext secret
        let entry = result.history_entry.expect("history entry");
        assert!(!entry.url.contains("ultra-secret-999"));
        assert!(entry.url.contains(REDACTED_VALUE));

        let detail = history_repo::get_by_id(&db, &entry.id)
            .await
            .expect("detail");
        assert!(!detail.request_snapshot_json.contains("ultra-secret-999"));
        // Template placeholder preserved safely in snapshot
        assert!(detail.request_snapshot_json.contains("{{secret_key}}"));

        server.abort();
    }

    #[tokio::test]
    async fn streams_large_response_directly_to_file() {
        let large_payload = "X".repeat(256 * 1024);
        let expected_len = large_payload.len() as u64;
        let (base_url, server) = spawn_simple_server(large_payload).await;

        let pool = init_in_memory_pool().await.expect("pool");
        let engine = HttpEngine::new().expect("engine");
        let state = AppState::new_for_test(pool, engine);

        let out_path = std::env::temp_dir().join(format!(
            "rustapi-download-test-{}.bin",
            uuid::Uuid::now_v7()
        ));
        let out_path_str = out_path.to_string_lossy().to_string();

        let input = HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Get,
            url: format!("{base_url}/file"),
            query_params: vec![],
            headers: vec![],
            auth: AuthConfig::None,
            body: RequestBody::None,
            settings: RequestSettings::default(),
            post_response: Default::default(),
        };

        let output = download_response_to_file(&state, input, &out_path_str)
            .await
            .expect("download");
        assert_eq!(output.status_code, 200);
        assert_eq!(output.bytes_written, expected_len);

        let metadata = tokio::fs::metadata(&out_path).await.expect("file exists");
        assert_eq!(metadata.len(), expected_len);

        // History is unchanged by file downloads
        let db = state.db_pool().await;
        let rows = history_repo::list(&db, &HistoryQuery::default())
            .await
            .expect("list");
        assert!(rows.is_empty());

        let _ = tokio::fs::remove_file(&out_path).await;
        server.abort();
    }

    #[tokio::test]
    async fn injects_auth_with_env_vars_and_strips_custom_auth_header_cross_origin() {
        use crate::models::http::ApiKeyLocation;

        // Target Server B (different port => different origin)
        let (url_b, server_b) = spawn_echo_request_server().await;
        let redirect_target = format!("{url_b}/after-redirect");

        // Origin Server A: echoes on `/check`, redirects cross-origin on `/redirect`
        let listener_a = TcpListener::bind("127.0.0.1:0").await.expect("bind A");
        let addr_a = listener_a.local_addr().expect("addr A");
        let url_a = format!("http://{addr_a}");
        let server_a = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener_a.accept().await else {
                    break;
                };
                let redirect_target = redirect_target.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let first_line = req.lines().next().unwrap_or("");
                    let resp = if first_line.starts_with("GET /redirect ") {
                        format!(
                            "HTTP/1.1 302 Found\r\nLocation: {redirect_target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                    } else {
                        let body = serde_json::json!({ "raw": req }).to_string();
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                    };
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        let pool = init_in_memory_pool().await.expect("pool");
        let engine = HttpEngine::new().expect("engine");
        let state = AppState::new_for_test(pool, engine);

        let db = state.db_pool().await;
        let env = environment_repo::create_environment(&db, "AuthEnv")
            .await
            .expect("env");
        environment_repo::set_active_environment(&db, Some(&env.id))
            .await
            .expect("activate");
        environment_repo::save_environment_variables(
            &db,
            &state.secrets,
            &env.id,
            &[UpsertVariableInput {
                id: None,
                key: "tenant_secret".to_string(),
                value: Some("secret-tenant-xyz".to_string()),
                is_secret: true,
                enabled: true,
            }],
        )
        .await
        .expect("save secret");

        // 1. Custom API Key header is sent on same-origin `/check`
        let res_direct = execute_and_record(
            &state,
            HttpRequestInput {
                execution_id: None,
                request_id: None,
                method: HttpMethod::Get,
                url: format!("{url_a}/check"),
                query_params: vec![],
                headers: vec![],
                auth: AuthConfig::ApiKey {
                    key: "X-Custom-Tenant-Auth".to_string(),
                    value: "{{tenant_secret}}".to_string(),
                    add_to: ApiKeyLocation::Header,
                },
                body: RequestBody::None,
                settings: RequestSettings::default(),
            post_response: Default::default(),
            },
        )
        .await
        .expect("direct");
        let raw_direct = serde_json::from_str::<serde_json::Value>(&res_direct.response.body)
            .unwrap()["raw"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase();
        assert!(raw_direct.contains("x-custom-tenant-auth: secret-tenant-xyz"));

        // 2. Custom API Key header is STRIPPED when redirected cross-origin to Server B
        let res_redirect = execute_and_record(
            &state,
            HttpRequestInput {
                execution_id: None,
                request_id: None,
                method: HttpMethod::Get,
                url: format!("{url_a}/redirect"),
                query_params: vec![],
                headers: vec![KeyValueItem {
                    key: "X-Safe".to_string(),
                    value: "keep".to_string(),
                    enabled: true,
                }],
                auth: AuthConfig::ApiKey {
                    key: "X-Custom-Tenant-Auth".to_string(),
                    value: "{{tenant_secret}}".to_string(),
                    add_to: ApiKeyLocation::Header,
                },
                body: RequestBody::None,
                settings: RequestSettings::default(),
            post_response: Default::default(),
            },
        )
        .await
        .expect("redirect");
        let raw_b = serde_json::from_str::<serde_json::Value>(&res_redirect.response.body)
            .unwrap()["raw"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase();
        assert!(!raw_b.contains("x-custom-tenant-auth"));
        assert!(raw_b.contains("x-safe: keep"));

        // 3. API Key in Query Param is sent on wire but scrubbed from history URL
        let res_query = execute_and_record(
            &state,
            HttpRequestInput {
                execution_id: None,
                request_id: None,
                method: HttpMethod::Get,
                url: format!("{url_a}/check"),
                query_params: vec![],
                headers: vec![],
                auth: AuthConfig::ApiKey {
                    key: "api_key".to_string(),
                    value: "literal-query-secret-42".to_string(),
                    add_to: ApiKeyLocation::Query,
                },
                body: RequestBody::None,
                settings: RequestSettings::default(),
            post_response: Default::default(),
            },
        )
        .await
        .expect("query auth");
        let raw_q = serde_json::from_str::<serde_json::Value>(&res_query.response.body)
            .unwrap()["raw"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(raw_q.contains("api_key=literal-query-secret-42"));
        let hist = res_query.history_entry.expect("history");
        assert!(!hist.url.contains("literal-query-secret-42"));
        assert!(hist.url.contains(REDACTED_VALUE));

        server_a.abort();
        server_b.abort();
    }
}
