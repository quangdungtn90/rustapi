use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqlitePool;
use url::Url;
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::http::{
    AuthConfig, FormDataItem, HttpMethod, KeyValueItem, RequestBody, RequestSettings,
};

/// HAR recordings often embed large response bodies that we skip during deserialization,
/// so we allow up to 50 MiB while keeping memory usage strictly bounded.
const MAX_HAR_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_PRETTY_JSON_BYTES: usize = 256 * 1024;
const MAX_REQUEST_NAME_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHarReport {
    pub collection_id: String,
    pub collection_name: String,
    pub folders_imported: u32,
    pub requests_imported: u32,
    pub total_entries: u32,
    pub filtered_out_count: u32,
    pub duplicates_skipped: u32,
    pub warnings: Vec<String>,
}

// Targeted HAR 1.2 deserialization structs — intentionally omit `response.content.text`
// so huge base64 response payloads are ignored by Serde without allocating megabytes of strings.
#[derive(Debug, Deserialize)]
struct HarDocument {
    log: HarLog,
}

#[derive(Debug, Deserialize)]
struct HarLog {
    #[serde(default)]
    entries: Vec<HarEntry>,
}

#[derive(Debug, Deserialize)]
struct HarEntry {
    #[serde(rename = "_resourceType", default)]
    resource_type: Option<String>,
    request: HarRequest,
    #[serde(default)]
    response: Option<HarResponse>,
}

#[derive(Debug, Deserialize)]
struct HarRequest {
    #[serde(default)]
    method: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    headers: Vec<HarNameValue>,
    #[serde(rename = "queryString", default)]
    query_string: Vec<HarNameValue>,
    #[serde(rename = "postData", default)]
    post_data: Option<HarPostData>,
}

#[derive(Debug, Deserialize)]
struct HarNameValue {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize)]
struct HarPostData {
    #[serde(rename = "mimeType", default)]
    mime_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    params: Vec<HarPostParam>,
}

#[derive(Debug, Deserialize)]
struct HarPostParam {
    #[serde(default)]
    name: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(rename = "fileName", default)]
    file_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HarResponse {
    #[serde(default)]
    content: Option<HarResponseContent>,
}

#[derive(Debug, Deserialize)]
struct HarResponseContent {
    #[serde(rename = "mimeType", default)]
    mime_type: Option<String>,
}

#[derive(Debug, Clone)]
struct ParsedHarRequest {
    host_label: String,
    first_segment: Option<String>,
    base_name: String,
    query_hint: Option<String>,
    method: HttpMethod,
    url: String,
    query_params: Vec<KeyValueItem>,
    headers: Vec<KeyValueItem>,
    auth: AuthConfig,
    body: RequestBody,
}

async fn read_bounded_har_file(file_path: &Path) -> AppResult<String> {
    let meta = tokio::fs::metadata(file_path).await.map_err(|e| {
        AppError::Io(format!(
            "Failed to access HAR file '{}': {e}",
            file_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!(
            "Selected path is not a file: '{}'",
            file_path.display()
        )));
    }
    if meta.len() > MAX_HAR_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "HAR file exceeds maximum size limit of {} MiB",
            MAX_HAR_FILE_BYTES / (1024 * 1024)
        )));
    }
    tokio::fs::read_to_string(file_path).await.map_err(|e| {
        AppError::Io(format!(
            "Failed to read UTF-8 HAR file '{}': {e}",
            file_path.display()
        ))
    })
}

fn push_unique_warning(warnings: &mut Vec<String>, msg: String) {
    if !warnings.iter().any(|existing| existing == &msg) {
        warnings.push(msg);
    }
}

fn is_xhr_or_fetch(resource_type: Option<&str>) -> bool {
    matches!(
        resource_type.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("xhr" | "fetch" | "eventsource")
    )
}

fn is_noise_resource_type(resource_type: Option<&str>) -> bool {
    matches!(
        resource_type.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some(
            "image"
                | "stylesheet"
                | "script"
                | "font"
                | "media"
                | "manifest"
                | "texttrack"
                | "websocket"
                | "cspviolationreport"
                | "preflight"
                | "signedexchange"
                | "favicon"
        )
    )
}

fn is_static_asset_extension(path: &str, xhr_or_fetch: bool) -> bool {
    let last_segment = path.rsplit('/').next().unwrap_or("");
    let Some((_, ext)) = last_segment.rsplit_once('.') else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "js" | "mjs"
            | "cjs"
            | "css"
            | "map"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "eot"
            | "ico"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "avif"
            | "bmp"
            | "mp4"
            | "webm"
            | "mp3"
            | "ogg"
            | "wav"
            | "wasm"
    ) {
        return true;
    }
    // Keep `.svg` if it was fetched via XHR/fetch (e.g., API-generated SVG), skip static SVG assets.
    !xhr_or_fetch && lower == "svg"
}

fn is_noise_response_mime(mime: Option<&str>, method: HttpMethod, xhr_or_fetch: bool) -> bool {
    let Some(raw) = mime else {
        return false;
    };
    let normalized = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    if matches!(
        normalized.as_str(),
        "text/css"
            | "text/javascript"
            | "application/javascript"
            | "application/x-javascript"
            | "application/ecmascript"
            | "application/wasm"
            | "application/vnd.ms-fontobject"
            | "application/font-woff"
            | "application/font-woff2"
    ) {
        return true;
    }
    if normalized.starts_with("font/")
        || normalized.starts_with("video/")
        || normalized.starts_with("audio/")
    {
        return true;
    }
    if normalized.starts_with("image/") && !xhr_or_fetch {
        return true;
    }
    // Skip browser HTML document navigations when filtering to API requests only
    normalized == "text/html" && method == HttpMethod::Get && !xhr_or_fetch
}

fn should_filter_entry(entry: &HarEntry, method: HttpMethod, parsed_url: &Url) -> bool {
    if method == HttpMethod::Options {
        return true;
    }
    let rt = entry.resource_type.as_deref();
    if is_noise_resource_type(rt) {
        return true;
    }
    let xhr_or_fetch = is_xhr_or_fetch(rt);
    if is_static_asset_extension(parsed_url.path(), xhr_or_fetch) {
        return true;
    }
    let response_mime = entry
        .response
        .as_ref()
        .and_then(|r| r.content.as_ref())
        .and_then(|c| c.mime_type.as_deref());
    is_noise_response_mime(response_mime, method, xhr_or_fetch)
}

fn is_skipped_transport_header(name: &str) -> bool {
    if name.starts_with(':') {
        return true;
    }
    matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "content-length"
            | "connection"
            | "accept-encoding"
            | "transfer-encoding"
            | "keep-alive"
            | "proxy-connection"
            | "te"
            | "upgrade-insecure-requests"
    )
}

fn extract_headers_and_auth(
    raw_headers: &[HarNameValue],
    has_captured_credentials: &mut bool,
) -> (Vec<KeyValueItem>, AuthConfig, Option<String>) {
    let mut headers = Vec::new();
    let mut auth = AuthConfig::None;
    let mut content_type: Option<String> = None;

    for h in raw_headers {
        let name = h.name.trim();
        if name.is_empty() || is_skipped_transport_header(name) {
            continue;
        }

        if name.eq_ignore_ascii_case("content-type") && content_type.is_none() {
            let trimmed = h.value.trim();
            if !trimmed.is_empty() {
                content_type = Some(trimmed.to_string());
            }
        }

        if name.eq_ignore_ascii_case("cookie") {
            *has_captured_credentials = true;
        }

        if name.eq_ignore_ascii_case("authorization") && auth == AuthConfig::None {
            let val = h.value.trim();
            if let Some((scheme, rest)) = val.split_once(char::is_whitespace) {
                let token_part = rest.trim();
                if scheme.eq_ignore_ascii_case("bearer") && !token_part.is_empty() {
                    auth = AuthConfig::Bearer {
                        token: token_part.to_string(),
                    };
                    *has_captured_credentials = true;
                    continue;
                }
                if scheme.eq_ignore_ascii_case("basic")
                    && !token_part.is_empty()
                    && let Ok(decoded_bytes) = BASE64_STANDARD.decode(token_part)
                    && let Ok(decoded_str) = String::from_utf8(decoded_bytes)
                    && let Some((username, password)) = decoded_str.split_once(':')
                {
                    auth = AuthConfig::Basic {
                        username: username.to_string(),
                        password: password.to_string(),
                    };
                    *has_captured_credentials = true;
                    continue;
                }
            }
            if !val.is_empty() {
                *has_captured_credentials = true;
            }
        }

        headers.push(KeyValueItem {
            key: name.to_string(),
            value: h.value.clone(),
            enabled: true,
        });
    }

    (headers, auth, content_type)
}

fn try_extract_graphql(parsed_json: &Value) -> Option<RequestBody> {
    let obj = parsed_json.as_object()?;
    let query = obj.get("query")?.as_str()?.to_string();
    if query.trim().is_empty() {
        return None;
    }
    let only_graphql_keys = obj
        .keys()
        .all(|k| matches!(k.as_str(), "query" | "variables" | "operationName" | "extensions"));
    if !only_graphql_keys {
        return None;
    }
    let variables = match obj.get("variables") {
        Some(Value::Null) | None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    Some(RequestBody::Graphql { query, variables })
}

fn parse_har_body(
    post_data: Option<&HarPostData>,
    header_content_type: Option<&str>,
) -> RequestBody {
    let Some(pd) = post_data else {
        return RequestBody::None;
    };

    let raw_text = pd.text.as_deref().unwrap_or("");
    if raw_text.is_empty() && pd.params.is_empty() {
        return RequestBody::None;
    }

    let raw_mime = pd
        .mime_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(header_content_type)
        .unwrap_or("");
    let mime_base = raw_mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if mime_base == "application/x-www-form-urlencoded" {
        let items = if !pd.params.is_empty() {
            pd.params
                .iter()
                .filter(|p| !p.name.is_empty())
                .map(|p| KeyValueItem {
                    key: p.name.clone(),
                    value: p.value.clone().unwrap_or_default(),
                    enabled: true,
                })
                .collect()
        } else {
            url::form_urlencoded::parse(raw_text.as_bytes())
                .map(|(k, v)| KeyValueItem {
                    key: k.into_owned(),
                    value: v.into_owned(),
                    enabled: true,
                })
                .collect()
        };
        return RequestBody::UrlEncoded { items };
    }

    if mime_base == "multipart/form-data" && !pd.params.is_empty() {
        let items = pd
            .params
            .iter()
            .filter(|p| !p.name.is_empty())
            .map(|p| {
                if let Some(file_name) = p.file_name.as_deref().filter(|f| !f.is_empty()) {
                    FormDataItem::File {
                        key: p.name.clone(),
                        file_path: file_name.to_string(),
                        enabled: true,
                    }
                } else {
                    FormDataItem::Text {
                        key: p.name.clone(),
                        value: p.value.clone().unwrap_or_default(),
                        enabled: true,
                    }
                }
            })
            .collect();
        return RequestBody::FormData { items };
    }

    let looks_json = mime_base == "application/json"
        || mime_base.ends_with("+json")
        || (mime_base.is_empty()
            && matches!(raw_text.trim_start().as_bytes().first(), Some(b'{' | b'[')));

    if looks_json && !raw_text.trim().is_empty() {
        if raw_text.len() <= MAX_PRETTY_JSON_BYTES
            && let Ok(parsed) = serde_json::from_str::<Value>(raw_text)
        {
            if let Some(gql) = try_extract_graphql(&parsed) {
                return gql;
            }
            if let Ok(pretty) = serde_json::to_string_pretty(&parsed) {
                return RequestBody::Json { content: pretty };
            }
        }
        return RequestBody::Json {
            content: raw_text.to_string(),
        };
    }

    if !raw_text.is_empty() {
        return RequestBody::Text {
            content: raw_text.to_string(),
            content_type: if raw_mime.is_empty() {
                None
            } else {
                Some(raw_mime.to_string())
            },
        };
    }

    RequestBody::None
}

fn format_host_label(url: &Url) -> String {
    let host = url.host_str().unwrap_or("unknown-host");
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    }
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let prefix: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

fn build_request_base_name(url: &Url, host_label: &str) -> String {
    let path = url.path();
    if path.is_empty() || path == "/" {
        return truncate_chars(host_label, MAX_REQUEST_NAME_CHARS);
    }
    truncate_chars(path, MAX_REQUEST_NAME_CHARS)
}

fn build_query_hint(query_params: &[KeyValueItem]) -> Option<String> {
    let first = query_params.first()?;
    if first.value.is_empty() {
        Some(format!("?{}", first.key))
    } else {
        Some(truncate_chars(
            &format!("?{}={}", first.key, first.value),
            28,
        ))
    }
}

fn body_dedup_key(body: &RequestBody) -> String {
    serde_json::to_string(body).unwrap_or_default()
}

pub async fn import_har_from_file(
    pool: &SqlitePool,
    file_path: &Path,
    api_only: bool,
) -> AppResult<ImportHarReport> {
    let content = read_bounded_har_file(file_path).await?;
    let fallback_name = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported HAR Collection")
        .to_string();

    import_har_from_str(pool, &content, &fallback_name, api_only).await
}

pub async fn import_har_from_str(
    pool: &SqlitePool,
    content: &str,
    default_collection_name: &str,
    api_only: bool,
) -> AppResult<ImportHarReport> {
    let doc: HarDocument = serde_json::from_str(content)
        .map_err(|e| AppError::Validation(format!("Invalid HAR 1.2 JSON file: {e}")))?;

    let total_entries = doc.log.entries.len() as u32;
    if doc.log.entries.is_empty() {
        return Err(AppError::Validation(
            "HAR file does not contain any recorded HTTP entries".to_string(),
        ));
    }

    let mut parsed_requests: Vec<ParsedHarRequest> = Vec::new();
    let mut seen_dedup: HashSet<(String, String, String)> = HashSet::new();
    let mut filtered_out_count: u32 = 0;
    let mut duplicates_skipped: u32 = 0;
    let mut warnings: Vec<String> = Vec::new();
    let mut has_captured_credentials = false;

    for entry in &doc.log.entries {
        let Some(method) = HttpMethod::parse_method(&entry.request.method) else {
            filtered_out_count += 1;
            continue;
        };

        let raw_url = entry.request.url.trim();
        let Ok(mut parsed_url) = Url::parse(raw_url) else {
            filtered_out_count += 1;
            continue;
        };
        if !matches!(parsed_url.scheme(), "http" | "https") {
            filtered_out_count += 1;
            continue;
        }
        // Strip URL fragment (never sent over HTTP)
        parsed_url.set_fragment(None);

        if api_only && should_filter_entry(entry, method, &parsed_url) {
            filtered_out_count += 1;
            continue;
        }

        let clean_url = parsed_url.to_string();
        let query_params: Vec<KeyValueItem> = if parsed_url.query().is_some() {
            parsed_url
                .query_pairs()
                .map(|(k, v)| KeyValueItem {
                    key: k.into_owned(),
                    value: v.into_owned(),
                    enabled: true,
                })
                .collect()
        } else {
            entry
                .request
                .query_string
                .iter()
                .filter(|q| !q.name.trim().is_empty())
                .map(|q| KeyValueItem {
                    key: q.name.clone(),
                    value: q.value.clone(),
                    enabled: true,
                })
                .collect()
        };

        let (headers, auth, header_ct) =
            extract_headers_and_auth(&entry.request.headers, &mut has_captured_credentials);
        let body = parse_har_body(entry.request.post_data.as_ref(), header_ct.as_deref());

        let dedup_key = (
            method.as_str().to_string(),
            clean_url.clone(),
            body_dedup_key(&body),
        );
        if !seen_dedup.insert(dedup_key) {
            duplicates_skipped += 1;
            continue;
        }

        let host_label = format_host_label(&parsed_url);
        let first_segment = parsed_url
            .path_segments()
            .and_then(|mut segs| segs.find(|s| !s.is_empty()))
            .map(ToOwned::to_owned);
        let base_name = build_request_base_name(&parsed_url, &host_label);
        let query_hint = build_query_hint(&query_params);

        parsed_requests.push(ParsedHarRequest {
            host_label,
            first_segment,
            base_name,
            query_hint,
            method,
            url: clean_url,
            query_params,
            headers,
            auth,
            body,
        });
    }

    if parsed_requests.is_empty() {
        let hint = if api_only && filtered_out_count > 0 {
            " All entries were filtered out as static assets or OPTIONS preflights — try unchecking \"API requests only\"."
        } else {
            ""
        };
        return Err(AppError::Validation(format!(
            "No importable HTTP requests found in HAR file.{hint}"
        )));
    }

    if has_captured_credentials {
        push_unique_warning(
            &mut warnings,
            "Imported requests contain captured Authorization or Cookie headers from the browser session — review or replace them with {{variables}} before exporting.".to_string(),
        );
    }

    // Decide folder grouping strategy:
    // 1. Multiple hosts -> group by hostname
    // 2. Single host with >= 2 distinct first path segments -> group by first path segment
    // 3. Otherwise -> flat requests at collection root
    let mut ordered_hosts: Vec<String> = Vec::new();
    for req in &parsed_requests {
        if !ordered_hosts.iter().any(|h| h == &req.host_label) {
            ordered_hosts.push(req.host_label.clone());
        }
    }

    let mut ordered_segments: Vec<String> = Vec::new();
    if ordered_hosts.len() == 1 {
        for req in &parsed_requests {
            if let Some(ref seg) = req.first_segment
                && !ordered_segments.iter().any(|s| s == seg)
            {
                ordered_segments.push(seg.clone());
            }
        }
    }

    let use_host_folders = ordered_hosts.len() >= 2;
    let use_segment_folders = !use_host_folders && ordered_segments.len() >= 2;
    let folder_names: Vec<String> = if use_host_folders {
        ordered_hosts
    } else if use_segment_folders {
        ordered_segments
    } else {
        Vec::new()
    };

    let collection_name = if default_collection_name.trim().is_empty() {
        "Imported HAR Collection".to_string()
    } else {
        default_collection_name.trim().to_string()
    };
    let description = format!(
        "Imported from HAR ({} requests, {} filtered, {} duplicates skipped)",
        parsed_requests.len(),
        filtered_out_count,
        duplicates_skipped
    );

    let now = Utc::now().to_rfc3339();
    let collection_id = Uuid::now_v7().to_string();

    let mut tx = begin_write_tx(pool).await?;

    let next_col_order: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM collections")
            .fetch_one(&mut *tx)
            .await?;

    sqlx::query(
        "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&collection_id)
    .bind(&collection_name)
    .bind(&description)
    .bind(next_col_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let mut folder_id_by_name: HashMap<String, String> = HashMap::with_capacity(folder_names.len());
    for (idx, fname) in folder_names.iter().enumerate() {
        let folder_id = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at)
             VALUES (?, ?, NULL, ?, ?, ?, ?)",
        )
        .bind(&folder_id)
        .bind(&collection_id)
        .bind(fname)
        .bind(idx as i64)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        folder_id_by_name.insert(fname.clone(), folder_id);
    }

    // Disambiguate repeated request names within the same folder
    let mut name_counts: HashMap<(Option<String>, String), u32> = HashMap::new();
    let mut per_parent_order: HashMap<Option<String>, i64> = HashMap::new();
    let default_settings_json =
        serde_json::to_string(&RequestSettings::default()).unwrap_or_else(|_| "{}".to_string());

    for req in &parsed_requests {
        let folder_id = if use_host_folders {
            folder_id_by_name.get(&req.host_label).cloned()
        } else if use_segment_folders {
            req.first_segment
                .as_ref()
                .and_then(|seg| folder_id_by_name.get(seg))
                .cloned()
        } else {
            None
        };

        let key = (folder_id.clone(), req.base_name.clone());
        let occurrence = {
            let count = name_counts.entry(key).or_insert(0);
            *count += 1;
            *count
        };
        let final_name = if occurrence == 1 {
            req.base_name.clone()
        } else if let Some(ref qh) = req.query_hint {
            truncate_chars(&format!("{} ({qh})", req.base_name), MAX_REQUEST_NAME_CHARS)
        } else {
            format!("{} #{occurrence}", req.base_name)
        };

        let sort_order = *per_parent_order.entry(folder_id.clone()).or_insert(0);
        *per_parent_order.entry(folder_id.clone()).or_insert(0) += 1;

        let req_id = Uuid::now_v7().to_string();
        let headers_json = serde_json::to_string(&req.headers).unwrap_or_else(|_| "[]".to_string());
        let params_json =
            serde_json::to_string(&req.query_params).unwrap_or_else(|_| "[]".to_string());
        let auth_type = req.auth.auth_type_str().to_string();
        let auth_config_json =
            serde_json::to_string(&req.auth).unwrap_or_else(|_| "{}".to_string());
        let body_type = req.body.body_type_str().to_string();
        let body_content = serde_json::to_string(&req.body).unwrap_or_else(|_| "{}".to_string());

        sqlx::query(
            "INSERT INTO requests
                (id, collection_id, folder_id, name, method, url, headers_json, query_params_json,
                 auth_type, auth_config_json, body_type, body_content, settings_json, sort_order,
                 created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&req_id)
        .bind(&collection_id)
        .bind(&folder_id)
        .bind(&final_name)
        .bind(req.method.as_str())
        .bind(&req.url)
        .bind(&headers_json)
        .bind(&params_json)
        .bind(&auth_type)
        .bind(&auth_config_json)
        .bind(&body_type)
        .bind(&body_content)
        .bind(&default_settings_json)
        .bind(sort_order)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(ImportHarReport {
        collection_id,
        collection_name,
        folders_imported: folder_names.len() as u32,
        requests_imported: parsed_requests.len() as u32,
        total_entries,
        filtered_out_count,
        duplicates_skipped,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_sqlite_pool;
    use crate::services::collection_service;

    async fn test_pool() -> SqlitePool {
        let dir = std::env::temp_dir().join(format!("rustapi-har-test-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        init_sqlite_pool(&dir.join("test.db"))
            .await
            .expect("init sqlite pool")
    }

    fn sample_browser_har() -> String {
        serde_json::json!({
            "log": {
                "version": "1.2",
                "entries": [
                    {
                        "_resourceType": "document",
                        "request": {
                            "method": "GET",
                            "url": "https://app.example.com/dashboard",
                            "headers": [{ "name": ":method", "value": "GET" }]
                        },
                        "response": { "content": { "mimeType": "text/html; charset=utf-8", "text": "<html>giant page</html>" } }
                    },
                    {
                        "_resourceType": "script",
                        "request": { "method": "GET", "url": "https://cdn.example.com/app.bundle.js" },
                        "response": { "content": { "mimeType": "application/javascript" } }
                    },
                    {
                        "_resourceType": "stylesheet",
                        "request": { "method": "GET", "url": "https://cdn.example.com/styles.css" },
                        "response": { "content": { "mimeType": "text/css" } }
                    },
                    {
                        "_resourceType": "font",
                        "request": { "method": "GET", "url": "https://cdn.example.com/inter.woff2" },
                        "response": { "content": { "mimeType": "font/woff2" } }
                    },
                    {
                        "_resourceType": "image",
                        "request": { "method": "GET", "url": "https://cdn.example.com/logo.png" },
                        "response": { "content": { "mimeType": "image/png" } }
                    },
                    {
                        "_resourceType": "preflight",
                        "request": { "method": "OPTIONS", "url": "https://api.example.com/v1/orders" },
                        "response": { "content": { "mimeType": "" } }
                    },
                    {
                        "_resourceType": "fetch",
                        "request": {
                            "method": "GET",
                            "url": "https://api.example.com/v1/orders?status=open&limit=20",
                            "headers": [
                                { "name": ":authority", "value": "api.example.com" },
                                { "name": "Host", "value": "api.example.com" },
                                { "name": "Authorization", "value": "Bearer jwt_secret_123" },
                                { "name": "Accept", "value": "application/json" }
                            ],
                            "queryString": [
                                { "name": "status", "value": "open" },
                                { "name": "limit", "value": "20" }
                            ]
                        },
                        "response": { "content": { "mimeType": "application/json" } }
                    },
                    {
                        "_resourceType": "fetch",
                        "request": {
                            "method": "GET",
                            "url": "https://api.example.com/v1/orders?status=open&limit=20",
                            "headers": [
                                { "name": "Authorization", "value": "Bearer jwt_secret_123" }
                            ]
                        },
                        "response": { "content": { "mimeType": "application/json" } }
                    },
                    {
                        "_resourceType": "xhr",
                        "request": {
                            "method": "POST",
                            "url": "https://graphql.example.com/graphql",
                            "headers": [
                                { "name": "Content-Type", "value": "application/json" }
                            ],
                            "postData": {
                                "mimeType": "application/json",
                                "text": "{\"query\":\"query Me { me { id } }\",\"variables\":{\"verbose\":true}}"
                            }
                        },
                        "response": { "content": { "mimeType": "application/json" } }
                    },
                    {
                        "_resourceType": "xhr",
                        "request": {
                            "method": "POST",
                            "url": "https://auth.example.com/oauth/token",
                            "headers": [
                                { "name": "Authorization", "value": "Basic dXNlcjpwYXNz" },
                                { "name": "Content-Type", "value": "application/x-www-form-urlencoded" }
                            ],
                            "postData": {
                                "mimeType": "application/x-www-form-urlencoded",
                                "params": [
                                    { "name": "grant_type", "value": "client_credentials" }
                                ]
                            }
                        },
                        "response": { "content": { "mimeType": "application/json" } }
                    }
                ]
            }
        })
        .to_string()
    }

    #[tokio::test]
    async fn imports_api_only_filtering_static_assets_and_deduplicating() {
        let pool = test_pool().await;
        let report = import_har_from_str(&pool, &sample_browser_har(), "checkout-session", true)
            .await
            .expect("import HAR api-only");

        assert_eq!(report.collection_name, "checkout-session");
        assert_eq!(report.total_entries, 10);
        assert_eq!(report.filtered_out_count, 6);
        assert_eq!(report.duplicates_skipped, 1);
        assert_eq!(report.requests_imported, 3);
        assert_eq!(report.folders_imported, 3); // api, graphql, auth hosts
        assert!(!report.warnings.is_empty());

        let trees = collection_service::get_collections_tree(&pool)
            .await
            .expect("load tree");
        let col = trees
            .iter()
            .find(|t| t.collection.id == report.collection_id)
            .expect("find imported collection");
        assert_eq!(col.folders.len(), 3);

        // Verify Bearer auth & pseudo-header stripping on api.example.com
        let api_folder = col
            .folders
            .iter()
            .find(|f| f.folder.name == "api.example.com")
            .expect("api folder");
        let orders_req = collection_service::get_saved_request(&pool, &api_folder.requests[0].id)
            .await
            .expect("get orders request");
        assert_eq!(
            orders_req.auth,
            AuthConfig::Bearer {
                token: "jwt_secret_123".to_string()
            }
        );
        assert!(
            !orders_req
                .headers
                .iter()
                .any(|h| h.key.starts_with(':') || h.key.eq_ignore_ascii_case("host"))
        );
        assert_eq!(orders_req.query_params.len(), 2);

        // Verify GraphQL auto-detection on graphql.example.com
        let gql_folder = col
            .folders
            .iter()
            .find(|f| f.folder.name == "graphql.example.com")
            .expect("graphql folder");
        let gql_req = collection_service::get_saved_request(&pool, &gql_folder.requests[0].id)
            .await
            .expect("get gql request");
        match gql_req.body {
            RequestBody::Graphql { query, variables } => {
                assert!(query.contains("query Me"));
                assert!(variables.contains("verbose"));
            }
            other => panic!("Expected Graphql body, got {other:?}"),
        }

        // Verify Basic auth & UrlEncoded body on auth.example.com
        let auth_folder = col
            .folders
            .iter()
            .find(|f| f.folder.name == "auth.example.com")
            .expect("auth folder");
        let token_req = collection_service::get_saved_request(&pool, &auth_folder.requests[0].id)
            .await
            .expect("get token request");
        assert_eq!(
            token_req.auth,
            AuthConfig::Basic {
                username: "user".to_string(),
                password: "pass".to_string()
            }
        );
        match token_req.body {
            RequestBody::UrlEncoded { items } => {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0].key, "grant_type");
                assert_eq!(items[0].value, "client_credentials");
            }
            other => panic!("Expected UrlEncoded body, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn imports_all_entries_when_api_only_disabled() {
        let pool = test_pool().await;
        let report = import_har_from_str(&pool, &sample_browser_har(), "full-session", false)
            .await
            .expect("import HAR unfiltered");

        assert_eq!(report.total_entries, 10);
        assert_eq!(report.filtered_out_count, 0);
        assert_eq!(report.duplicates_skipped, 1);
        assert_eq!(report.requests_imported, 9);
    }

    #[tokio::test]
    async fn keeps_xhr_svg_captcha_endpoint_even_in_api_only_mode() {
        let pool = test_pool().await;
        let har = serde_json::json!({
            "log": {
                "version": "1.2",
                "entries": [
                    {
                        "_resourceType": "xhr",
                        "request": { "method": "GET", "url": "https://api.example.com/v1/captcha.svg" },
                        "response": { "content": { "mimeType": "image/svg+xml" } }
                    },
                    {
                        "_resourceType": "image",
                        "request": { "method": "GET", "url": "https://api.example.com/assets/icon.svg" },
                        "response": { "content": { "mimeType": "image/svg+xml" } }
                    }
                ]
            }
        })
        .to_string();

        let report = import_har_from_str(&pool, &har, "captcha-test", true)
            .await
            .expect("import HAR");
        assert_eq!(report.requests_imported, 1);
        assert_eq!(report.filtered_out_count, 1);
    }
}
