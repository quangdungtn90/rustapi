use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use chrono::Utc;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sqlx::{Sqlite, SqlitePool, Transaction};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::database::repositories::{collection_repo, environment_repo};
use crate::error::{AppError, AppResult};
use crate::models::collection::{Folder, SavedRequest};
use crate::models::environment::UpsertVariableInput;
use crate::models::http::{
    ApiKeyLocation, AuthConfig, FormDataItem, HttpMethod, KeyValueItem, RequestBody,
    RequestSettings,
};
use crate::security::secret_store::SecretStore;

pub const POSTMAN_COLLECTION_V21_SCHEMA: &str =
    "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const MAX_IMPORT_FILE_BYTES: u64 = 25 * 1024 * 1024; // 25 MiB

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCollectionReport {
    pub collection_id: String,
    pub collection_name: String,
    pub folders_imported: u32,
    pub requests_imported: u32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCollectionReport {
    pub file_path: String,
    pub collection_name: String,
    pub folder_count: u32,
    pub request_count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportEnvironmentReport {
    pub environment_id: String,
    pub environment_name: String,
    pub variables_imported: u32,
    pub secret_variables_imported: u32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportEnvironmentReport {
    pub file_path: String,
    pub environment_name: String,
    pub variable_count: u32,
    pub omitted_secret_count: u32,
}

async fn read_bounded_json_file(file_path: &Path) -> AppResult<String> {
    let meta = tokio::fs::metadata(file_path)
        .await
        .map_err(|e| AppError::Io(format!("Failed to read file '{}': {e}", file_path.display())))?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!(
            "Selected path is not a file: '{}'",
            file_path.display()
        )));
    }
    if meta.len() > MAX_IMPORT_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "Import file exceeds maximum size limit of {} MiB",
            MAX_IMPORT_FILE_BYTES / (1024 * 1024)
        )));
    }
    tokio::fs::read_to_string(file_path)
        .await
        .map_err(|e| AppError::Io(format!("Failed to read UTF-8 JSON file: {e}")))
}

fn extract_description(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Object(map)) => map
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        _ => String::new(),
    }
}

/// Reads a Postman v2.1 `[{ "key": "...", "value": "..." }]` array OR v2.0 `{ "key": "..." }` map.
fn extract_postman_auth_param(container: Option<&Value>, target_key: &str) -> String {
    match container {
        Some(Value::Array(arr)) => arr
            .iter()
            .find_map(|entry| {
                let k = entry.get("key")?.as_str()?;
                if k.eq_ignore_ascii_case(target_key) {
                    entry.get("value").map(value_to_string)
                } else {
                    None
                }
            })
            .unwrap_or_default(),
        Some(Value::Object(map)) => map
            .get(target_key)
            .map(value_to_string)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Parses a Postman `auth` block. Returns `None` when auth is missing or `inherit` (so parent auth applies).
fn parse_postman_auth(
    auth_val: Option<&Value>,
    context_label: &str,
    warnings: &mut Vec<String>,
) -> Option<AuthConfig> {
    let obj = auth_val?.as_object()?;
    let auth_type = obj.get("type").and_then(Value::as_str)?.trim();
    match auth_type.to_ascii_lowercase().as_str() {
        "" | "inherit" => None,
        "noauth" => Some(AuthConfig::None),
        "bearer" => Some(AuthConfig::Bearer {
            token: extract_postman_auth_param(obj.get("bearer"), "token"),
        }),
        "basic" => Some(AuthConfig::Basic {
            username: extract_postman_auth_param(obj.get("basic"), "username"),
            password: extract_postman_auth_param(obj.get("basic"), "password"),
        }),
        "apikey" => {
            let key = extract_postman_auth_param(obj.get("apikey"), "key");
            let value = extract_postman_auth_param(obj.get("apikey"), "value");
            let loc_str = extract_postman_auth_param(obj.get("apikey"), "in");
            let add_to = if loc_str.eq_ignore_ascii_case("query") {
                ApiKeyLocation::Query
            } else {
                ApiKeyLocation::Header
            };
            Some(AuthConfig::ApiKey { key, value, add_to })
        }
        unsupported => {
            warnings.push(format!(
                "{context_label}: unsupported auth type '{unsupported}' imported as No Auth"
            ));
            Some(AuthConfig::None)
        }
    }
}

fn parse_postman_kv_array(val: Option<&Value>) -> Vec<KeyValueItem> {
    let Some(arr) = val.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|entry| {
            let obj = entry.as_object()?;
            let key = obj.get("key").map(value_to_string).unwrap_or_default();
            if key.trim().is_empty() {
                return None;
            }
            let value = obj.get("value").map(value_to_string).unwrap_or_default();
            let disabled = obj.get("disabled").and_then(Value::as_bool).unwrap_or(false);
            Some(KeyValueItem {
                key,
                value,
                enabled: !disabled,
            })
        })
        .collect()
}

fn strip_query_keep_hash(raw: &str) -> String {
    let (without_hash, hash) = match raw.find('#') {
        Some(idx) => (&raw[..idx], &raw[idx..]),
        None => (raw, ""),
    };
    let base = match without_hash.find('?') {
        Some(idx) => &without_hash[..idx],
        None => without_hash,
    };
    format!("{base}{hash}")
}

fn parse_postman_url(url_val: Option<&Value>) -> (String, Vec<KeyValueItem>) {
    match url_val {
        Some(Value::String(raw)) => {
            let mut params = Vec::new();
            if let Some(q_idx) = raw.find('?') {
                let tail = &raw[q_idx + 1..];
                let q_str = tail.split('#').next().unwrap_or(tail);
                for (k, v) in url::form_urlencoded::parse(q_str.as_bytes()) {
                    if !k.trim().is_empty() {
                        params.push(KeyValueItem {
                            key: k.into_owned(),
                            value: v.into_owned(),
                            enabled: true,
                        });
                    }
                }
            }
            (strip_query_keep_hash(raw.trim()), params)
        }
        Some(Value::Object(obj)) => {
            let query_params = parse_postman_kv_array(obj.get("query"));
            let raw = obj
                .get("raw")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            if let Some(raw_str) = raw {
                if !query_params.is_empty() {
                    return (strip_query_keep_hash(raw_str), query_params);
                }
                // Fallback: extract query params from `raw` if `query` array was omitted
                return parse_postman_url(Some(&Value::String(raw_str.to_string())));
            }

            // Reconstruct from protocol + host + port + path
            let protocol = obj
                .get("protocol")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let host = match obj.get("host") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("."),
                _ => String::new(),
            };
            let port = obj
                .get("port")
                .map(value_to_string)
                .filter(|s| !s.trim().is_empty());
            let path = match obj.get("path") {
                Some(Value::String(s)) => s.trim_start_matches('/').to_string(),
                Some(Value::Array(parts)) => parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("/"),
                _ => String::new(),
            };

            let mut built = String::new();
            if let Some(proto) = protocol {
                built.push_str(proto);
                built.push_str("://");
            }
            built.push_str(&host);
            if let Some(p) = port {
                built.push(':');
                built.push_str(&p);
            }
            if !path.is_empty() {
                if !built.is_empty() && !built.ends_with('/') {
                    built.push('/');
                }
                built.push_str(&path);
            }
            (built, query_params)
        }
        _ => (String::new(), Vec::new()),
    }
}

fn parse_postman_body(
    body_val: Option<&Value>,
    headers: &[KeyValueItem],
    context_label: &str,
    warnings: &mut Vec<String>,
) -> RequestBody {
    let Some(obj) = body_val.and_then(Value::as_object) else {
        return RequestBody::None;
    };
    if obj.get("disabled").and_then(Value::as_bool).unwrap_or(false) {
        return RequestBody::None;
    }

    let mode = obj
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("none")
        .trim()
        .to_ascii_lowercase();

    match mode.as_str() {
        "" | "none" => RequestBody::None,
        "raw" => {
            let content = obj
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let lang = obj
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            let header_ct = headers
                .iter()
                .find(|h| h.enabled && h.key.eq_ignore_ascii_case("content-type"))
                .map(|h| h.value.clone());

            if lang == "json"
                || (lang.is_empty()
                    && header_ct
                        .as_deref()
                        .is_some_and(|ct| ct.to_ascii_lowercase().contains("json")))
            {
                RequestBody::Json { content }
            } else {
                let content_type = match lang.as_str() {
                    "xml" => Some("application/xml".to_string()),
                    "html" => Some("text/html".to_string()),
                    "javascript" => Some("application/javascript".to_string()),
                    _ => header_ct.or_else(|| Some("text/plain; charset=utf-8".to_string())),
                };
                RequestBody::Text {
                    content,
                    content_type,
                }
            }
        }
        "urlencoded" => RequestBody::UrlEncoded {
            items: parse_postman_kv_array(obj.get("urlencoded")),
        },
        "formdata" => {
            let items = obj
                .get("formdata")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|entry| {
                            let row = entry.as_object()?;
                            let key = row.get("key").map(value_to_string).unwrap_or_default();
                            if key.trim().is_empty() {
                                return None;
                            }
                            let enabled = !row
                                .get("disabled")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let kind = row
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("text");
                            if kind.eq_ignore_ascii_case("file") {
                                let file_path = match row.get("src") {
                                    Some(Value::String(s)) => s.clone(),
                                    Some(Value::Array(arr)) => arr
                                        .first()
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    _ => String::new(),
                                };
                                Some(FormDataItem::File {
                                    key,
                                    file_path,
                                    enabled,
                                })
                            } else {
                                let value = row
                                    .get("value")
                                    .map(value_to_string)
                                    .unwrap_or_default();
                                Some(FormDataItem::Text {
                                    key,
                                    value,
                                    enabled,
                                })
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            RequestBody::FormData { items }
        }
        "file" => {
            let file_path = obj
                .get("file")
                .and_then(|f| f.get("src"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            RequestBody::Binary {
                file_path,
                content_type: None,
            }
        }
        other => {
            warnings.push(format!(
                "{context_label}: unsupported body mode '{other}' imported as None"
            ));
            RequestBody::None
        }
    }
}

struct ImportStats {
    folders: u32,
    requests: u32,
    warnings: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
async fn import_items_recursive(
    tx: &mut Transaction<'_, Sqlite>,
    collection_id: &str,
    parent_folder_id: Option<&str>,
    items: &[Value],
    inherited_auth: &AuthConfig,
    now: &str,
    stats: &mut ImportStats,
) -> AppResult<()> {
    let mut folder_order: i64 = 0;
    let mut request_order: i64 = 0;

    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let item_name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled");

        // Folder node: has child `item` array and no `request` object
        if let Some(child_items) = obj.get("item").and_then(Value::as_array)
            && obj.get("request").is_none()
        {
            let folder_id = Uuid::now_v7().to_string();
            sqlx::query(
                "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&folder_id)
            .bind(collection_id)
            .bind(parent_folder_id)
            .bind(item_name)
            .bind(folder_order)
            .bind(now)
            .bind(now)
            .execute(&mut **tx)
            .await?;

            folder_order += 1;
            stats.folders += 1;

            let folder_auth = parse_postman_auth(
                obj.get("auth"),
                &format!("Folder '{item_name}'"),
                &mut stats.warnings,
            )
            .unwrap_or_else(|| inherited_auth.clone());

            Box::pin(import_items_recursive(
                tx,
                collection_id,
                Some(&folder_id),
                child_items,
                &folder_auth,
                now,
                stats,
            ))
            .await?;
            continue;
        }

        // Request node
        let Some(req_val) = obj.get("request") else {
            continue;
        };

        let (method, url, query_params, headers, auth, body) = match req_val {
            Value::String(url_str) => {
                let (base_url, qparams) =
                    parse_postman_url(Some(&Value::String(url_str.clone())));
                (
                    HttpMethod::Get,
                    base_url,
                    qparams,
                    Vec::new(),
                    inherited_auth.clone(),
                    RequestBody::None,
                )
            }
            Value::Object(req_obj) => {
                let raw_method = req_obj
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("GET");
                let method = match HttpMethod::parse_method(raw_method) {
                    Some(m) => m,
                    None => {
                        stats.warnings.push(format!(
                            "Request '{item_name}': unsupported HTTP method '{raw_method}' imported as GET"
                        ));
                        HttpMethod::Get
                    }
                };
                let (base_url, qparams) = parse_postman_url(req_obj.get("url"));
                let headers = parse_postman_kv_array(req_obj.get("header"));
                let auth = parse_postman_auth(
                    req_obj.get("auth").or_else(|| obj.get("auth")),
                    &format!("Request '{item_name}'"),
                    &mut stats.warnings,
                )
                .unwrap_or_else(|| inherited_auth.clone());
                let body = parse_postman_body(
                    req_obj.get("body"),
                    &headers,
                    &format!("Request '{item_name}'"),
                    &mut stats.warnings,
                );
                (method, base_url, qparams, headers, auth, body)
            }
            _ => continue,
        };

        let req_id = Uuid::now_v7().to_string();
        let headers_json = serde_json::to_string(&headers)
            .map_err(|e| AppError::Internal(format!("Serialize headers: {e}")))?;
        let query_params_json = serde_json::to_string(&query_params)
            .map_err(|e| AppError::Internal(format!("Serialize query params: {e}")))?;
        let (auth_type, auth_config_json) = collection_repo::serialize_auth(&auth)?;
        let (body_type, body_content) = collection_repo::serialize_body(&body)?;
        let settings_json = serde_json::to_string(&RequestSettings::default())
            .map_err(|e| AppError::Internal(format!("Serialize settings: {e}")))?;

        sqlx::query(
            "INSERT INTO requests (
                id, collection_id, folder_id, name, method, url,
                headers_json, query_params_json, auth_type, auth_config_json,
                body_type, body_content, settings_json, sort_order, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&req_id)
        .bind(collection_id)
        .bind(parent_folder_id)
        .bind(item_name)
        .bind(method.as_str())
        .bind(&url)
        .bind(&headers_json)
        .bind(&query_params_json)
        .bind(auth_type)
        .bind(&auth_config_json)
        .bind(body_type)
        .bind(&body_content)
        .bind(&settings_json)
        .bind(request_order)
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        request_order += 1;
        stats.requests += 1;
    }

    Ok(())
}

/// Imports a Postman Collection v2.1 JSON document inside a single atomic SQLite transaction.
pub async fn import_postman_collection_json(
    pool: &SqlitePool,
    raw_json: &str,
) -> AppResult<ImportCollectionReport> {
    let root: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Validation(format!("Invalid JSON syntax: {e}")))?;
    let root_obj = root.as_object().ok_or_else(|| {
        AppError::Validation("Postman collection JSON must be a top-level object".to_string())
    })?;

    let info = root_obj.get("info").and_then(Value::as_object).ok_or_else(|| {
        AppError::Validation(
            "Missing 'info' object — file does not look like a Postman Collection v2.1".to_string(),
        )
    })?;

    let items = root_obj
        .get("item")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::Validation(
                "Missing 'item' array — file does not look like a Postman Collection v2.1"
                    .to_string(),
            )
        })?;

    let collection_name = info
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported Collection")
        .to_string();
    let description = extract_description(info.get("description"));

    let mut stats = ImportStats {
        folders: 0,
        requests: 0,
        warnings: Vec::new(),
    };

    let root_auth = parse_postman_auth(
        root_obj.get("auth"),
        &format!("Collection '{collection_name}'"),
        &mut stats.warnings,
    )
    .unwrap_or(AuthConfig::None);

    let collection_id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    let next_order: i64 =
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
    .bind(next_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    import_items_recursive(
        &mut tx,
        &collection_id,
        None,
        items,
        &root_auth,
        &now,
        &mut stats,
    )
    .await?;

    tx.commit().await?;

    Ok(ImportCollectionReport {
        collection_id,
        collection_name,
        folders_imported: stats.folders,
        requests_imported: stats.requests,
        warnings: stats.warnings,
    })
}

pub async fn import_postman_collection_from_file(
    pool: &SqlitePool,
    file_path: &Path,
) -> AppResult<ImportCollectionReport> {
    let raw = read_bounded_json_file(file_path).await?;
    import_postman_collection_json(pool, &raw).await
}

fn export_auth_to_postman(auth: &AuthConfig) -> Option<Value> {
    match auth {
        AuthConfig::None | AuthConfig::Inherit => None,
        AuthConfig::Bearer { token } => Some(json!({
            "type": "bearer",
            "bearer": [{ "key": "token", "value": token, "type": "string" }]
        })),
        AuthConfig::Basic { username, password } => Some(json!({
            "type": "basic",
            "basic": [
                { "key": "username", "value": username, "type": "string" },
                { "key": "password", "value": password, "type": "string" }
            ]
        })),
        AuthConfig::ApiKey { key, value, add_to } => Some(json!({
            "type": "apikey",
            "apikey": [
                { "key": "key", "value": key, "type": "string" },
                { "key": "value", "value": value, "type": "string" },
                {
                    "key": "in",
                    "value": match add_to {
                        ApiKeyLocation::Header => "header",
                        ApiKeyLocation::Query => "query",
                    },
                    "type": "string"
                }
            ]
        })),
        AuthConfig::CustomHeaders { .. } => None,
    }
}

fn export_body_to_postman(body: &RequestBody) -> Option<Value> {
    match body {
        RequestBody::None => None,
        RequestBody::Json { content } => Some(json!({
            "mode": "raw",
            "raw": content,
            "options": { "raw": { "language": "json" } }
        })),
        RequestBody::Graphql { query, variables } => Some(json!({
            "mode": "graphql",
            "graphql": {
                "query": query,
                "variables": variables
            }
        })),
        RequestBody::Text {
            content,
            content_type,
        } => {
            let lang = match content_type.as_deref().unwrap_or("").to_ascii_lowercase() {
                ct if ct.contains("xml") => "xml",
                ct if ct.contains("html") => "html",
                ct if ct.contains("javascript") => "javascript",
                _ => "text",
            };
            Some(json!({
                "mode": "raw",
                "raw": content,
                "options": { "raw": { "language": lang } }
            }))
        }
        RequestBody::UrlEncoded { items } => Some(json!({
            "mode": "urlencoded",
            "urlencoded": items.iter().map(|i| json!({
                "key": i.key,
                "value": i.value,
                "type": "text",
                "disabled": !i.enabled
            })).collect::<Vec<_>>()
        })),
        RequestBody::FormData { items } => Some(json!({
            "mode": "formdata",
            "formdata": items.iter().map(|i| match i {
                FormDataItem::Text { key, value, enabled } => json!({
                    "key": key,
                    "value": value,
                    "type": "text",
                    "disabled": !enabled
                }),
                FormDataItem::File { key, file_path, enabled } => json!({
                    "key": key,
                    "src": file_path,
                    "type": "file",
                    "disabled": !enabled
                }),
            }).collect::<Vec<_>>()
        })),
        RequestBody::Binary { file_path, .. } => Some(json!({
            "mode": "file",
            "file": { "src": file_path }
        })),
    }
}

fn export_request_to_postman(req: &SavedRequest) -> Value {
    let mut headers: Vec<Value> = req
        .headers
        .iter()
        .map(|h| {
            json!({
                "key": h.key,
                "value": h.value,
                "disabled": !h.enabled
            })
        })
        .collect();

    // Represent CustomHeaders auth cleanly as standard Postman headers on export
    if let AuthConfig::CustomHeaders {
        headers: auth_headers,
    } = &req.auth
    {
        for ah in auth_headers {
            headers.push(json!({
                "key": ah.key,
                "value": ah.value,
                "disabled": !ah.enabled
            }));
        }
    }

    let enabled_query: Vec<String> = req
        .query_params
        .iter()
        .filter(|q| q.enabled && !q.key.trim().is_empty())
        .map(|q| format!("{}={}", q.key, q.value))
        .collect();
    let raw_url = if enabled_query.is_empty() {
        req.url.clone()
    } else if req.url.contains('?') {
        format!("{}&{}", req.url, enabled_query.join("&"))
    } else {
        format!("{}?{}", req.url, enabled_query.join("&"))
    };

    let mut url_obj = Map::new();
    url_obj.insert("raw".to_string(), Value::String(raw_url));
    if !req.query_params.is_empty() {
        url_obj.insert(
            "query".to_string(),
            Value::Array(
                req.query_params
                    .iter()
                    .map(|q| {
                        json!({
                            "key": q.key,
                            "value": q.value,
                            "disabled": !q.enabled
                        })
                    })
                    .collect(),
            ),
        );
    }

    let mut req_obj = Map::new();
    req_obj.insert("method".to_string(), Value::String(req.method.as_str().to_string()));
    req_obj.insert("header".to_string(), Value::Array(headers));
    req_obj.insert("url".to_string(), Value::Object(url_obj));
    if let Some(auth_json) = export_auth_to_postman(&req.auth) {
        req_obj.insert("auth".to_string(), auth_json);
    }
    if let Some(body_json) = export_body_to_postman(&req.body) {
        req_obj.insert("body".to_string(), body_json);
    }

    json!({
        "name": req.name,
        "request": Value::Object(req_obj),
        "response": []
    })
}

/// Builds a Postman Collection v2.1 JSON Value for a collection and its nested folder hierarchy.
pub async fn build_postman_collection_v21(
    pool: &SqlitePool,
    collection_id: &str,
) -> AppResult<(Value, String, u32, u32)> {
    let collection = collection_repo::get_collection_by_id(pool, collection_id).await?;
    let (_, all_folders, _) = collection_repo::list_tree_rows(pool).await?;
    let all_requests = collection_repo::list_requests_in_collection(pool, collection_id).await?;

    let col_folders: Vec<Folder> = all_folders
        .into_iter()
        .filter(|f| f.collection_id == collection_id)
        .collect();
    let folder_count = col_folders.len() as u32;
    let request_count = all_requests.len() as u32;

    let mut folders_by_parent: HashMap<Option<String>, Vec<Folder>> = HashMap::new();
    for f in col_folders {
        folders_by_parent
            .entry(f.parent_folder_id.clone())
            .or_default()
            .push(f);
    }

    let mut reqs_by_folder: HashMap<Option<String>, Vec<SavedRequest>> = HashMap::new();
    for r in all_requests {
        reqs_by_folder
            .entry(r.folder_id.clone())
            .or_default()
            .push(r);
    }

    fn build_items(
        parent_id: Option<String>,
        folders_by_parent: &mut HashMap<Option<String>, Vec<Folder>>,
        reqs_by_folder: &mut HashMap<Option<String>, Vec<SavedRequest>>,
    ) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(child_folders) = folders_by_parent.remove(&parent_id) {
            for f in child_folders {
                let fid = f.id.clone();
                let children = build_items(Some(fid), folders_by_parent, reqs_by_folder);
                out.push(json!({
                    "name": f.name,
                    "item": children
                }));
            }
        }
        if let Some(child_reqs) = reqs_by_folder.remove(&parent_id) {
            for r in child_reqs {
                out.push(export_request_to_postman(&r));
            }
        }
        out
    }

    let root_items = build_items(None, &mut folders_by_parent, &mut reqs_by_folder);
    let doc = json!({
        "info": {
            "_postman_id": collection.id,
            "name": collection.name,
            "description": collection.description,
            "schema": POSTMAN_COLLECTION_V21_SCHEMA
        },
        "item": root_items
    });

    Ok((doc, collection.name, folder_count, request_count))
}

pub async fn export_postman_collection_to_file(
    pool: &SqlitePool,
    collection_id: &str,
    file_path: &Path,
) -> AppResult<ExportCollectionReport> {
    let (doc, collection_name, folder_count, request_count) =
        build_postman_collection_v21(pool, collection_id).await?;
    let serialized = serde_json::to_string_pretty(&doc)
        .map_err(|e| AppError::Internal(format!("Failed to serialize collection JSON: {e}")))?;

    tokio::fs::write(file_path, serialized.as_bytes())
        .await
        .map_err(|e| {
            AppError::Io(format!(
                "Failed to write collection export '{}': {e}",
                file_path.display()
            ))
        })?;

    Ok(ExportCollectionReport {
        file_path: file_path.to_string_lossy().to_string(),
        collection_name,
        folder_count,
        request_count,
    })
}

async fn resolve_unique_env_name(pool: &SqlitePool, base_name: &str) -> AppResult<String> {
    let existing: HashSet<String> = environment_repo::list_environments(pool)
        .await?
        .into_iter()
        .map(|e| e.name)
        .collect();

    if !existing.contains(base_name) {
        return Ok(base_name.to_string());
    }

    let first_candidate = format!("{base_name} (Imported)");
    if !existing.contains(&first_candidate) {
        return Ok(first_candidate);
    }

    for idx in 2..=999 {
        let candidate = format!("{base_name} (Imported {idx})");
        if !existing.contains(&candidate) {
            return Ok(candidate);
        }
    }

    Ok(format!("{base_name} ({})", Uuid::now_v7()))
}

/// Imports a Postman Environment JSON file, routing any `"type": "secret"` variables
/// directly into OS Credential Manager (`SecretStore`) instead of SQLite plaintext.
pub async fn import_postman_environment_json(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    raw_json: &str,
) -> AppResult<ImportEnvironmentReport> {
    let root: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Validation(format!("Invalid JSON syntax: {e}")))?;
    let obj = root.as_object().ok_or_else(|| {
        AppError::Validation("Postman environment JSON must be a top-level object".to_string())
    })?;

    let values_arr = obj
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::Validation(
                "Missing 'values' array — file does not look like a Postman Environment JSON"
                    .to_string(),
            )
        })?;

    let raw_name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported Environment");
    let unique_name = resolve_unique_env_name(pool, raw_name).await?;

    let mut warnings = Vec::new();
    let mut deduped_order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, UpsertVariableInput> = HashMap::new();

    for entry in values_arr {
        let Some(row) = entry.as_object() else {
            continue;
        };
        let key = row
            .get("key")
            .map(value_to_string)
            .unwrap_or_default()
            .trim()
            .to_string();
        if key.is_empty() {
            warnings.push("Skipped environment variable with empty key".to_string());
            continue;
        }
        let value = row.get("value").map(value_to_string).unwrap_or_default();
        let is_secret = row
            .get("type")
            .and_then(Value::as_str)
            .is_some_and(|t| t.eq_ignore_ascii_case("secret"));
        let enabled = row.get("enabled").and_then(Value::as_bool).unwrap_or(true);

        if by_key.contains_key(&key) {
            warnings.push(format!("Duplicate variable key '{key}' overwritten by later entry"));
        } else {
            deduped_order.push(key.clone());
        }

        by_key.insert(
            key.clone(),
            UpsertVariableInput {
                id: None,
                key,
                value: Some(value),
                is_secret,
                enabled,
            },
        );
    }

    let ordered_vars: Vec<UpsertVariableInput> = deduped_order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();
    let secret_count = ordered_vars.iter().filter(|v| v.is_secret).count() as u32;
    let var_count = ordered_vars.len() as u32;

    let created = environment_repo::create_environment(pool, &unique_name).await?;
    environment_repo::save_environment_variables(pool, secrets, &created.id, &ordered_vars).await?;

    Ok(ImportEnvironmentReport {
        environment_id: created.id,
        environment_name: unique_name,
        variables_imported: var_count,
        secret_variables_imported: secret_count,
        warnings,
    })
}

pub async fn import_postman_environment_from_file(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    file_path: &Path,
) -> AppResult<ImportEnvironmentReport> {
    let raw = read_bounded_json_file(file_path).await?;
    import_postman_environment_json(pool, secrets, &raw).await
}

/// Exports an environment as Postman Environment JSON.
/// Security invariant: secret variable values (`is_secret == true`) are ALWAYS omitted (`value: ""`).
pub async fn export_postman_environment_to_file(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    environment_id: &str,
    file_path: &Path,
) -> AppResult<ExportEnvironmentReport> {
    let detail = environment_repo::get_environment_detail(pool, secrets, environment_id).await?;
    let mut omitted_secret_count: u32 = 0;

    let values: Vec<Value> = detail
        .variables
        .iter()
        .map(|v| {
            if v.is_secret {
                omitted_secret_count += 1;
            }
            json!({
                "key": v.key,
                "value": if v.is_secret { "" } else { &v.value },
                "type": if v.is_secret { "secret" } else { "default" },
                "enabled": v.enabled
            })
        })
        .collect();

    let doc = json!({
        "id": detail.id,
        "name": detail.name,
        "values": values,
        "_postman_variable_scope": "environment",
        "_postman_exported_at": Utc::now().to_rfc3339(),
        "_postman_exported_using": concat!("RustAPI/", env!("CARGO_PKG_VERSION"))
    });

    let serialized = serde_json::to_string_pretty(&doc)
        .map_err(|e| AppError::Internal(format!("Failed to serialize environment JSON: {e}")))?;
    tokio::fs::write(file_path, serialized.as_bytes())
        .await
        .map_err(|e| {
            AppError::Io(format!(
                "Failed to write environment export '{}': {e}",
                file_path.display()
            ))
        })?;

    Ok(ExportEnvironmentReport {
        file_path: file_path.to_string_lossy().to_string(),
        environment_name: detail.name,
        variable_count: detail.variables.len() as u32,
        omitted_secret_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::security::secret_store::MemorySecretStore;
    use crate::services::collection_service;

    #[tokio::test]
    async fn roundtrips_postman_v21_collection_with_nested_folders_auth_and_bodies() {
        let pool = init_in_memory_pool().await.expect("pool");

        let sample_postman = json!({
            "info": {
                "name": "Demo Service API",
                "description": { "content": "Production endpoints" },
                "schema": POSTMAN_COLLECTION_V21_SCHEMA
            },
            "auth": {
                "type": "bearer",
                "bearer": [{ "key": "token", "value": "{{api_token}}", "type": "string" }]
            },
            "item": [
                {
                    "name": "Users",
                    "item": [
                        {
                            "name": "Admin",
                            "item": [
                                {
                                    "name": "Create User",
                                    "request": {
                                        "method": "POST",
                                        "header": [
                                            { "key": "X-Tenant", "value": "acme" }
                                        ],
                                        "url": {
                                            "raw": "{{base_url}}/v1/users?dryRun=true",
                                            "query": [
                                                { "key": "dryRun", "value": "true" },
                                                { "key": "debug", "value": "1", "disabled": true }
                                            ]
                                        },
                                        "body": {
                                            "mode": "raw",
                                            "raw": "{\"name\":\"Alice\"}",
                                            "options": { "raw": { "language": "json" } }
                                        }
                                    }
                                }
                            ]
                        }
                    ]
                },
                {
                    "name": "Public Health",
                    "request": {
                        "method": "GET",
                        "auth": { "type": "noauth" },
                        "url": "{{base_url}}/health"
                    }
                },
                {
                    "name": "Legacy OAuth2",
                    "request": {
                        "method": "GET",
                        "auth": { "type": "oauth2" },
                        "url": "https://example.com/legacy"
                    }
                }
            ]
        });

        let report = import_postman_collection_json(&pool, &sample_postman.to_string())
            .await
            .expect("import succeeds");
        assert_eq!(report.collection_name, "Demo Service API");
        assert_eq!(report.folders_imported, 2);
        assert_eq!(report.requests_imported, 3);
        assert_eq!(report.warnings.len(), 1); // OAuth2 warning

        // Verify inherited auth on nested Create User request & NoAuth override on Public Health
        let tree = collection_service::get_collections_tree(&pool)
            .await
            .expect("tree");
        assert_eq!(tree.len(), 1);
        let create_summary = &tree[0].folders[0].folders[0].requests[0];
        let create_req = collection_service::get_saved_request(&pool, &create_summary.id)
            .await
            .expect("create req");
        assert_eq!(create_req.url, "{{base_url}}/v1/users");
        assert_eq!(create_req.query_params.len(), 2);
        assert_eq!(
            create_req.auth,
            AuthConfig::Bearer {
                token: "{{api_token}}".to_string()
            }
        );
        assert_eq!(
            create_req.body,
            RequestBody::Json {
                content: r#"{"name":"Alice"}"#.to_string()
            }
        );

        let health_summary = &tree[0].requests[0];
        let health_req = collection_service::get_saved_request(&pool, &health_summary.id)
            .await
            .expect("health req");
        assert_eq!(health_req.auth, AuthConfig::None);

        // Export back to Postman v2.1 JSON and re-import to verify lossless round-trip
        let (exported_doc, exp_name, f_cnt, r_cnt) =
            build_postman_collection_v21(&pool, &report.collection_id)
                .await
                .expect("export");
        assert_eq!(exp_name, "Demo Service API");
        assert_eq!(f_cnt, 2);
        assert_eq!(r_cnt, 3);
        assert_eq!(exported_doc["info"]["schema"], POSTMAN_COLLECTION_V21_SCHEMA);

        let reimported = import_postman_collection_json(&pool, &exported_doc.to_string())
            .await
            .expect("reimport");
        assert_eq!(reimported.folders_imported, 2);
        assert_eq!(reimported.requests_imported, 3);
        assert!(reimported.warnings.is_empty());
    }

    #[tokio::test]
    async fn imports_environment_secrets_to_secret_store_and_omits_secrets_on_export() {
        let pool = init_in_memory_pool().await.expect("pool");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());

        let env_json = json!({
            "name": "Staging",
            "values": [
                { "key": "base_url", "value": "https://staging.example.com", "type": "default", "enabled": true },
                { "key": "api_secret", "value": "never-write-to-sqlite-or-export", "type": "secret", "enabled": true }
            ]
        });

        let imported = import_postman_environment_json(&pool, &secrets, &env_json.to_string())
            .await
            .expect("import env");
        assert_eq!(imported.environment_name, "Staging");
        assert_eq!(imported.variables_imported, 2);
        assert_eq!(imported.secret_variables_imported, 1);

        // Confirm SQLite contains zero secret plaintext
        let db_secret_val: String = sqlx::query_scalar(
            "SELECT value FROM environment_variables WHERE environment_id = ? AND key = 'api_secret'",
        )
        .bind(&imported.environment_id)
        .fetch_one(&pool)
        .await
        .expect("query secret row");
        assert_eq!(db_secret_val, "");

        // Confirm SecretStore holds the real secret
        let resolved = environment_repo::load_active_resolved_variables(&pool, &secrets)
            .await
            .expect("active none");
        assert!(resolved.is_empty());
        environment_repo::set_active_environment(&pool, Some(&imported.environment_id))
            .await
            .expect("activate");
        let resolved = environment_repo::load_active_resolved_variables(&pool, &secrets)
            .await
            .expect("active resolved");
        assert_eq!(resolved[1].value, "never-write-to-sqlite-or-export");

        // Export to disk and ensure secret value is NEVER written
        let export_path = std::env::temp_dir().join(format!(
            "rustapi-env-export-{}.postman_environment.json",
            Uuid::now_v7()
        ));
        let report = export_postman_environment_to_file(
            &pool,
            &secrets,
            &imported.environment_id,
            &export_path,
        )
        .await
        .expect("export env");
        assert_eq!(report.variable_count, 2);
        assert_eq!(report.omitted_secret_count, 1);

        let exported_text = tokio::fs::read_to_string(&export_path).await.expect("read");
        assert!(exported_text.contains("https://staging.example.com"));
        assert!(!exported_text.contains("never-write-to-sqlite-or-export"));

        // Importing duplicate name auto-suffixes cleanly
        let second = import_postman_environment_json(&pool, &secrets, &env_json.to_string())
            .await
            .expect("second import");
        assert_eq!(second.environment_name, "Staging (Imported)");

        let _ = tokio::fs::remove_file(&export_path).await;
    }
}
