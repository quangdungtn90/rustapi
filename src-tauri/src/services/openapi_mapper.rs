use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::Utc;
use serde::Serialize;
use serde_json::{Map, Number, Value, json};
use sqlx::{Sqlite, SqlitePool, Transaction};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::http::{
    ApiKeyLocation, AuthConfig, FormDataItem, HttpMethod, KeyValueItem, RequestBody,
    RequestSettings,
};

const MAX_IMPORT_FILE_BYTES: u64 = 25 * 1024 * 1024; // 25 MiB
const MAX_REF_DEPTH: usize = 8;
const MAX_SCHEMA_DEPTH: usize = 6;
const DEFAULT_BASE_URL: &str = "https://api.example.com";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOpenApiReport {
    pub collection_id: String,
    pub collection_name: String,
    pub spec_version: String,
    pub folders_imported: u32,
    pub requests_imported: u32,
    pub environment_id: Option<String>,
    pub environment_name: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpecFlavor {
    OpenApi3,
    Swagger2,
}

#[derive(Debug, Clone)]
struct ParsedOperation {
    tag: Option<String>,
    name: String,
    method: HttpMethod,
    url: String,
    query_params: Vec<KeyValueItem>,
    headers: Vec<KeyValueItem>,
    auth: AuthConfig,
    body: RequestBody,
}

#[derive(Debug, Clone)]
struct EnvVarSeed {
    key: String,
    value: String,
    is_secret: bool,
}

async fn read_bounded_spec_file(file_path: &Path) -> AppResult<String> {
    let meta = tokio::fs::metadata(file_path).await.map_err(|e| {
        AppError::Io(format!(
            "Failed to access OpenAPI file '{}': {e}",
            file_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!(
            "Selected path is not a file: '{}'",
            file_path.display()
        )));
    }
    if meta.len() > MAX_IMPORT_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "OpenAPI spec exceeds maximum size limit of {} MiB",
            MAX_IMPORT_FILE_BYTES / (1024 * 1024)
        )));
    }
    tokio::fs::read_to_string(file_path).await.map_err(|e| {
        AppError::Io(format!(
            "Failed to read UTF-8 OpenAPI file '{}': {e}",
            file_path.display()
        ))
    })
}

/// Converts a `serde_yaml_ng::Value` into `serde_json::Value`, safely stringifying non-string
/// YAML mapping keys (e.g. HTTP status codes `200:`, `404:`) that are standard in OpenAPI YAML.
fn yaml_to_json(val: serde_yaml_ng::Value) -> Value {
    match val {
        serde_yaml_ng::Value::Null => Value::Null,
        serde_yaml_ng::Value::Bool(b) => Value::Bool(b),
        serde_yaml_ng::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(Number::from(i))
            } else if let Some(u) = n.as_u64() {
                Value::Number(Number::from(u))
            } else if let Some(f) = n.as_f64() {
                Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        serde_yaml_ng::Value::String(s) => Value::String(s),
        serde_yaml_ng::Value::Sequence(seq) => {
            Value::Array(seq.into_iter().map(yaml_to_json).collect())
        }
        serde_yaml_ng::Value::Mapping(map) => {
            let mut obj = Map::with_capacity(map.len());
            for (k, v) in map {
                let key_str = yaml_key_to_string(k);
                obj.insert(key_str, yaml_to_json(v));
            }
            Value::Object(obj)
        }
        serde_yaml_ng::Value::Tagged(tagged) => yaml_to_json(tagged.value),
    }
}

fn yaml_key_to_string(k: serde_yaml_ng::Value) -> String {
    match k {
        serde_yaml_ng::Value::String(s) => s,
        serde_yaml_ng::Value::Number(n) => n.to_string(),
        serde_yaml_ng::Value::Bool(b) => b.to_string(),
        serde_yaml_ng::Value::Null => "null".to_string(),
        other => format!("{other:?}"),
    }
}

/// Parses raw JSON or YAML text into a `serde_json::Value`.
fn parse_spec_document(raw: &str) -> AppResult<Value> {
    if let Ok(json_val) = serde_json::from_str::<Value>(raw) {
        return Ok(json_val);
    }
    let yaml_val: serde_yaml_ng::Value = serde_yaml_ng::from_str(raw).map_err(|e| {
        AppError::Validation(format!(
            "Failed to parse OpenAPI/Swagger document as JSON or YAML: {e}"
        ))
    })?;
    Ok(yaml_to_json(yaml_val))
}

fn detect_spec_version(root: &Value) -> AppResult<(SpecFlavor, String)> {
    let Some(obj) = root.as_object() else {
        return Err(AppError::Validation(
            "OpenAPI/Swagger specification must be a JSON/YAML object".to_string(),
        ));
    };

    if let Some(oas) = obj.get("openapi").and_then(Value::as_str) {
        let trimmed = oas.trim();
        if trimmed.starts_with("3.0") || trimmed.starts_with("3.1") {
            return Ok((SpecFlavor::OpenApi3, format!("OpenAPI {trimmed}")));
        }
        return Err(AppError::Validation(format!(
            "Unsupported OpenAPI version '{trimmed}'. Supported versions: OpenAPI 3.0.x, 3.1.x, and Swagger 2.0"
        )));
    }

    if let Some(sw) = obj.get("swagger").and_then(Value::as_str) {
        let trimmed = sw.trim();
        if trimmed == "2.0" {
            return Ok((SpecFlavor::Swagger2, "Swagger 2.0".to_string()));
        }
        return Err(AppError::Validation(format!(
            "Unsupported Swagger version '{trimmed}'. Supported versions: OpenAPI 3.0.x, 3.1.x, and Swagger 2.0"
        )));
    }

    Err(AppError::Validation(
        "Missing 'openapi' (3.0/3.1) or 'swagger' (2.0) version field in specification"
            .to_string(),
    ))
}

/// Resolves a local JSON Pointer (`#/...`) safely against `root`.
/// External `$ref` values (HTTP/HTTPS/file) are NEVER fetched — a warning is logged instead.
fn lookup_local_pointer<'a>(root: &'a Value, ref_str: &str) -> Option<&'a Value> {
    let stripped = ref_str.strip_prefix("#/")?;
    let mut current = root;
    for raw_seg in stripped.split('/') {
        let seg = raw_seg.replace("~1", "/").replace("~0", "~");
        match current {
            Value::Object(map) => {
                current = map.get(&seg)?;
            }
            Value::Array(arr) => {
                let idx = seg.parse::<usize>().ok()?;
                current = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(current)
}

fn resolve_ref<'a>(
    root: &'a Value,
    node: &'a Value,
    depth: usize,
    visited: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) -> &'a Value {
    if depth >= MAX_REF_DEPTH {
        return node;
    }
    let Some(ref_str) = node.get("$ref").and_then(Value::as_str) else {
        return node;
    };

    if !ref_str.starts_with("#/") {
        push_unique_warning(
            warnings,
            format!("Skipped external $ref '{ref_str}' (offline-first policy blocks external refs)"),
        );
        return node;
    }

    if !visited.insert(ref_str.to_string()) {
        // Circular reference detected — stop gracefully
        return node;
    }

    let resolved = match lookup_local_pointer(root, ref_str) {
        Some(target) => resolve_ref(root, target, depth + 1, visited, warnings),
        None => {
            push_unique_warning(warnings, format!("Unresolved local $ref '{ref_str}'"));
            node
        }
    };

    visited.remove(ref_str);
    resolved
}

fn push_unique_warning(warnings: &mut Vec<String>, msg: String) {
    if !warnings.iter().any(|existing| existing == &msg) {
        warnings.push(msg);
    }
}

fn extract_base_url(root: &Value, flavor: SpecFlavor) -> String {
    match flavor {
        SpecFlavor::OpenApi3 => {
            if let Some(server) = root
                .get("servers")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_object)
                && let Some(raw_url) = server.get("url").and_then(Value::as_str)
            {
                let mut url = raw_url.trim().to_string();
                if let Some(vars) = server.get("variables").and_then(Value::as_object) {
                    for (var_name, var_def) in vars {
                        let placeholder = format!("{{{var_name}}}");
                        if let Some(def) = var_def.get("default").and_then(Value::as_str) {
                            url = url.replace(&placeholder, def);
                        } else {
                            url = url.replace(&placeholder, &format!("{{{{{var_name}}}}}"));
                        }
                    }
                }
                if !url.is_empty() {
                    if url.starts_with('/') {
                        return format!("{DEFAULT_BASE_URL}{}", url.trim_end_matches('/'));
                    }
                    return url.trim_end_matches('/').to_string();
                }
            }
            DEFAULT_BASE_URL.to_string()
        }
        SpecFlavor::Swagger2 => {
            let scheme = root
                .get("schemes")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .find(|s| s.eq_ignore_ascii_case("https"))
                        .or_else(|| arr.first().and_then(Value::as_str))
                })
                .unwrap_or("https");
            let host = root
                .get("host")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("api.example.com");
            let base_path = root
                .get("basePath")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let normalized_base = if base_path.is_empty() || base_path == "/" {
                String::new()
            } else if base_path.starts_with('/') {
                base_path.trim_end_matches('/').to_string()
            } else {
                format!("/{}", base_path.trim_end_matches('/'))
            };
            format!("{scheme}://{host}{normalized_base}")
        }
    }
}

/// Converts OpenAPI path parameters `{petId}` into RustAPI `{{petId}}` variable placeholders.
fn convert_path_templates(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    let chars: Vec<char> = path.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                out.push_str("{{");
                i += 2;
                continue;
            }
            if let Some(rel_close) = chars[i + 1..].iter().position(|&c| c == '}') {
                let inner: String = chars[i + 1..i + 1 + rel_close].iter().collect();
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    out.push_str("{{");
                    out.push_str(trimmed);
                    out.push_str("}}");
                    i += rel_close + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    if out.starts_with('/') {
        out
    } else {
        format!("/{out}")
    }
}

fn value_to_scalar_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Synthesizes a clean example JSON value from an OpenAPI / JSON Schema object,
/// guarding against circular `$ref` chains and deep nesting.
fn synthesize_schema_example(
    root: &Value,
    raw_schema: &Value,
    depth: usize,
    visited: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) -> Value {
    if depth >= MAX_SCHEMA_DEPTH {
        return json!({});
    }

    if let Some(ref_str) = raw_schema.get("$ref").and_then(Value::as_str) {
        if !ref_str.starts_with("#/") {
            push_unique_warning(
                warnings,
                format!("Skipped external $ref '{ref_str}' (offline-first policy blocks external refs)"),
            );
            return json!({});
        }
        if !visited.insert(ref_str.to_string()) {
            // Circular schema reference — break cleanly
            return Value::Null;
        }
        let result = match lookup_local_pointer(root, ref_str) {
            Some(target) => synthesize_schema_example(root, target, depth + 1, visited, warnings),
            None => {
                push_unique_warning(warnings, format!("Unresolved local $ref '{ref_str}'"));
                json!({})
            }
        };
        visited.remove(ref_str);
        return result;
    }

    let Some(obj) = raw_schema.as_object() else {
        return Value::Null;
    };

    if let Some(ex) = obj.get("example") {
        return ex.clone();
    }
    if let Some(examples) = obj.get("examples").and_then(Value::as_array)
        && let Some(first) = examples.first()
    {
        return first.clone();
    }
    if let Some(def) = obj.get("default") {
        return def.clone();
    }
    if let Some(enum_vals) = obj.get("enum").and_then(Value::as_array)
        && let Some(first) = enum_vals.first()
    {
        return first.clone();
    }

    // Handle allOf composition by merging object properties
    if let Some(all_of) = obj.get("allOf").and_then(Value::as_array) {
        let mut merged = Map::new();
        for sub in all_of {
            let v = synthesize_schema_example(root, sub, depth + 1, visited, warnings);
            if let Value::Object(sub_map) = v {
                for (k, val) in sub_map {
                    merged.insert(k, val);
                }
            }
        }
        return Value::Object(merged);
    }

    // Handle oneOf / anyOf by taking first branch
    for combinator in ["oneOf", "anyOf"] {
        if let Some(variants) = obj.get(combinator).and_then(Value::as_array)
            && let Some(first) = variants.first()
        {
            return synthesize_schema_example(root, first, depth + 1, visited, warnings);
        }
    }

    // OpenAPI 3.1 allows `type: ["string", "null"]`
    let schema_type = match obj.get("type") {
        Some(Value::String(s)) => s.as_str(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or("string"),
        _ => {
            if obj.contains_key("properties") {
                "object"
            } else if obj.contains_key("items") {
                "array"
            } else {
                "string"
            }
        }
    };

    match schema_type {
        "object" => {
            let mut out = Map::new();
            if let Some(props) = obj.get("properties").and_then(Value::as_object) {
                for (prop_name, prop_schema) in props {
                    let val =
                        synthesize_schema_example(root, prop_schema, depth + 1, visited, warnings);
                    out.insert(prop_name.clone(), val);
                }
            }
            Value::Object(out)
        }
        "array" => {
            if let Some(items) = obj.get("items") {
                let elem = synthesize_schema_example(root, items, depth + 1, visited, warnings);
                Value::Array(vec![elem])
            } else {
                Value::Array(Vec::new())
            }
        }
        "integer" => json!(0),
        "number" => json!(0.0),
        "boolean" => json!(true),
        "null" => Value::Null,
        _ => match obj.get("format").and_then(Value::as_str) {
            Some("email") => json!("user@example.com"),
            Some("uuid") => json!("00000000-0000-0000-0000-000000000000"),
            Some("date") => json!("2026-01-01"),
            Some("date-time") => json!("2026-01-01T00:00:00Z"),
            Some("uri") | Some("url") => json!("https://example.com"),
            _ => json!("string"),
        },
    }
}

fn extract_param_example(root: &Value, param: &Value, warnings: &mut Vec<String>) -> String {
    if let Some(ex) = param.get("example") {
        return value_to_scalar_string(ex);
    }
    if let Some(def) = param.get("default") {
        return value_to_scalar_string(def);
    }
    if let Some(schema) = param.get("schema") {
        let mut visited = HashSet::new();
        let resolved_schema = resolve_ref(root, schema, 0, &mut visited, warnings);
        if let Some(ex) = resolved_schema.get("example") {
            return value_to_scalar_string(ex);
        }
        if let Some(def) = resolved_schema.get("default") {
            return value_to_scalar_string(def);
        }
        if let Some(en) = resolved_schema
            .get("enum")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        {
            return value_to_scalar_string(en);
        }
    }
    String::new()
}

fn resolve_security_auth(
    root: &Value,
    flavor: SpecFlavor,
    operation: &Value,
    env_seeds: &mut Vec<EnvVarSeed>,
    warnings: &mut Vec<String>,
) -> AuthConfig {
    let security_arr = match operation.get("security") {
        Some(Value::Array(arr)) => Some(arr),
        _ => root.get("security").and_then(Value::as_array),
    };

    let Some(requirements) = security_arr else {
        return AuthConfig::None;
    };
    if requirements.is_empty() {
        return AuthConfig::None;
    }

    let schemes_map = match flavor {
        SpecFlavor::OpenApi3 => root
            .get("components")
            .and_then(|c| c.get("securitySchemes"))
            .and_then(Value::as_object),
        SpecFlavor::Swagger2 => root.get("securityDefinitions").and_then(Value::as_object),
    };
    let Some(schemes) = schemes_map else {
        return AuthConfig::None;
    };

    // Inspect the first non-empty security requirement entry
    let first_scheme_name = requirements.iter().find_map(|req| {
        req.as_object()
            .and_then(|obj| obj.keys().next())
            .map(String::as_str)
    });
    let Some(scheme_name) = first_scheme_name else {
        return AuthConfig::None;
    };
    let Some(raw_scheme) = schemes.get(scheme_name) else {
        return AuthConfig::None;
    };
    let mut visited = HashSet::new();
    let scheme = resolve_ref(root, raw_scheme, 0, &mut visited, warnings);

    let scheme_type = scheme
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    match scheme_type.as_str() {
        "http" => {
            let http_scheme = scheme
                .get("scheme")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            match http_scheme.as_str() {
                "bearer" => {
                    record_env_seed(env_seeds, "bearer_token", "", true);
                    AuthConfig::Bearer {
                        token: "{{bearer_token}}".to_string(),
                    }
                }
                "basic" => {
                    record_env_seed(env_seeds, "basic_username", "", false);
                    record_env_seed(env_seeds, "basic_password", "", true);
                    AuthConfig::Basic {
                        username: "{{basic_username}}".to_string(),
                        password: "{{basic_password}}".to_string(),
                    }
                }
                other => {
                    push_unique_warning(
                        warnings,
                        format!(
                            "Security scheme '{scheme_name}' (http/{other}) imported as No Auth"
                        ),
                    );
                    AuthConfig::None
                }
            }
        }
        "basic" => {
            // Swagger 2.0 `type: basic`
            record_env_seed(env_seeds, "basic_username", "", false);
            record_env_seed(env_seeds, "basic_password", "", true);
            AuthConfig::Basic {
                username: "{{basic_username}}".to_string(),
                password: "{{basic_password}}".to_string(),
            }
        }
        "apikey" => {
            let key = scheme
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("X-API-Key")
                .to_string();
            let loc = scheme
                .get("in")
                .and_then(Value::as_str)
                .unwrap_or("header");
            let add_to = if loc.eq_ignore_ascii_case("query") {
                ApiKeyLocation::Query
            } else {
                ApiKeyLocation::Header
            };
            record_env_seed(env_seeds, "api_key", "", true);
            AuthConfig::ApiKey {
                key,
                value: "{{api_key}}".to_string(),
                add_to,
            }
        }
        "oauth2" | "openidconnect" => {
            record_env_seed(env_seeds, "access_token", "", true);
            push_unique_warning(
                warnings,
                format!(
                    "Security scheme '{scheme_name}' ({scheme_type}) mapped to Bearer {{{{access_token}}}}"
                ),
            );
            AuthConfig::Bearer {
                token: "{{access_token}}".to_string(),
            }
        }
        other if !other.is_empty() => {
            push_unique_warning(
                warnings,
                format!("Unsupported security scheme '{scheme_name}' ({other}) imported as No Auth"),
            );
            AuthConfig::None
        }
        _ => AuthConfig::None,
    }
}

fn record_env_seed(seeds: &mut Vec<EnvVarSeed>, key: &str, value: &str, is_secret: bool) {
    if !seeds.iter().any(|s| s.key == key) {
        seeds.push(EnvVarSeed {
            key: key.to_string(),
            value: value.to_string(),
            is_secret,
        });
    }
}

fn extract_oas3_request_body(
    root: &Value,
    operation: &Value,
    warnings: &mut Vec<String>,
) -> RequestBody {
    let Some(raw_rb) = operation.get("requestBody") else {
        return RequestBody::None;
    };
    let mut visited = HashSet::new();
    let rb = resolve_ref(root, raw_rb, 0, &mut visited, warnings);
    let Some(content) = rb.get("content").and_then(Value::as_object) else {
        return RequestBody::None;
    };

    // 1. Prefer JSON media types
    if let Some((_, media)) = content.iter().find(|(ct, _)| {
        let lower = ct.to_ascii_lowercase();
        lower == "application/json" || lower.ends_with("+json") || lower == "*/*"
    }) {
        let sample = extract_media_example(root, media, warnings);
        let formatted = serde_json::to_string_pretty(&sample).unwrap_or_else(|_| "{}".to_string());
        return RequestBody::Json { content: formatted };
    }

    // 2. application/x-www-form-urlencoded
    if let Some(media) = content.get("application/x-www-form-urlencoded") {
        let items = extract_schema_kv_fields(root, media.get("schema"), warnings);
        return RequestBody::UrlEncoded { items };
    }

    // 3. multipart/form-data
    if let Some(media) = content.get("multipart/form-data") {
        let items = extract_schema_form_data_fields(root, media.get("schema"), warnings);
        return RequestBody::FormData { items };
    }

    // 4. application/octet-stream
    if content.contains_key("application/octet-stream") {
        return RequestBody::Binary {
            file_path: String::new(),
            content_type: Some("application/octet-stream".to_string()),
        };
    }

    // 5. Fallback text / XML media types
    if let Some((ct, media)) = content.iter().next() {
        let sample = extract_media_example(root, media, warnings);
        let text = match sample {
            Value::String(s) => s,
            Value::Null => String::new(),
            other => serde_json::to_string_pretty(&other).unwrap_or_default(),
        };
        return RequestBody::Text {
            content: text,
            content_type: Some(ct.clone()),
        };
    }

    RequestBody::None
}

fn extract_media_example(root: &Value, media: &Value, warnings: &mut Vec<String>) -> Value {
    if let Some(ex) = media.get("example") {
        return ex.clone();
    }
    if let Some(examples) = media.get("examples").and_then(Value::as_object)
        && let Some((_, first_ex)) = examples.iter().next()
    {
        let mut visited = HashSet::new();
        let resolved_ex = resolve_ref(root, first_ex, 0, &mut visited, warnings);
        if let Some(val) = resolved_ex.get("value") {
            return val.clone();
        }
    }
    if let Some(schema) = media.get("schema") {
        let mut visited = HashSet::new();
        return synthesize_schema_example(root, schema, 0, &mut visited, warnings);
    }
    json!({})
}

fn extract_schema_kv_fields(
    root: &Value,
    schema_opt: Option<&Value>,
    warnings: &mut Vec<String>,
) -> Vec<KeyValueItem> {
    let Some(raw_schema) = schema_opt else {
        return Vec::new();
    };
    let mut visited = HashSet::new();
    let schema = resolve_ref(root, raw_schema, 0, &mut visited, warnings);
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    props
        .iter()
        .map(|(key, prop_schema)| {
            let mut v_set = HashSet::new();
            let sample = synthesize_schema_example(root, prop_schema, 1, &mut v_set, warnings);
            KeyValueItem {
                key: key.clone(),
                value: value_to_scalar_string(&sample),
                enabled: true,
            }
        })
        .collect()
}

fn extract_schema_form_data_fields(
    root: &Value,
    schema_opt: Option<&Value>,
    warnings: &mut Vec<String>,
) -> Vec<FormDataItem> {
    let Some(raw_schema) = schema_opt else {
        return Vec::new();
    };
    let mut visited = HashSet::new();
    let schema = resolve_ref(root, raw_schema, 0, &mut visited, warnings);
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    props
        .iter()
        .map(|(key, prop_schema)| {
            let mut v_set = HashSet::new();
            let resolved_prop = resolve_ref(root, prop_schema, 1, &mut v_set, warnings);
            let is_file = resolved_prop
                .get("format")
                .and_then(Value::as_str)
                .is_some_and(|f| f.eq_ignore_ascii_case("binary"))
                || resolved_prop.get("contentMediaType").is_some();
            if is_file {
                FormDataItem::File {
                    key: key.clone(),
                    file_path: String::new(),
                    enabled: true,
                }
            } else {
                let mut ex_vis = HashSet::new();
                let sample =
                    synthesize_schema_example(root, resolved_prop, 1, &mut ex_vis, warnings);
                FormDataItem::Text {
                    key: key.clone(),
                    value: value_to_scalar_string(&sample),
                    enabled: true,
                }
            }
        })
        .collect()
}

fn extract_swagger2_body(
    root: &Value,
    operation: &Value,
    merged_params: &[Value],
    warnings: &mut Vec<String>,
) -> RequestBody {
    if let Some(body_param) = merged_params
        .iter()
        .find(|p| p.get("in").and_then(Value::as_str) == Some("body"))
    {
        if let Some(schema) = body_param.get("schema") {
            let mut visited = HashSet::new();
            let sample = synthesize_schema_example(root, schema, 0, &mut visited, warnings);
            let formatted =
                serde_json::to_string_pretty(&sample).unwrap_or_else(|_| "{}".to_string());
            return RequestBody::Json { content: formatted };
        }
        return RequestBody::Json {
            content: "{}".to_string(),
        };
    }

    let form_params: Vec<&Value> = merged_params
        .iter()
        .filter(|p| p.get("in").and_then(Value::as_str) == Some("formData"))
        .collect();
    if form_params.is_empty() {
        return RequestBody::None;
    }

    let consumes = operation
        .get("consumes")
        .or_else(|| root.get("consumes"))
        .and_then(Value::as_array);
    let prefers_multipart = consumes.is_some_and(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .any(|c| c.eq_ignore_ascii_case("multipart/form-data"))
    }) || form_params
        .iter()
        .any(|p| p.get("type").and_then(Value::as_str) == Some("file"));

    if prefers_multipart {
        let items = form_params
            .into_iter()
            .filter_map(|p| {
                let key = p.get("name")?.as_str()?.trim().to_string();
                if key.is_empty() {
                    return None;
                }
                let is_file = p.get("type").and_then(Value::as_str) == Some("file");
                let required = p.get("required").and_then(Value::as_bool).unwrap_or(true);
                if is_file {
                    Some(FormDataItem::File {
                        key,
                        file_path: String::new(),
                        enabled: required,
                    })
                } else {
                    Some(FormDataItem::Text {
                        key,
                        value: extract_param_example(root, p, warnings),
                        enabled: required,
                    })
                }
            })
            .collect();
        RequestBody::FormData { items }
    } else {
        let items = form_params
            .into_iter()
            .filter_map(|p| {
                let key = p.get("name")?.as_str()?.trim().to_string();
                if key.is_empty() {
                    return None;
                }
                let required = p.get("required").and_then(Value::as_bool).unwrap_or(true);
                Some(KeyValueItem {
                    key,
                    value: extract_param_example(root, p, warnings),
                    enabled: required,
                })
            })
            .collect();
        RequestBody::UrlEncoded { items }
    }
}

fn merge_parameters(
    root: &Value,
    path_item: &Value,
    operation: &Value,
    warnings: &mut Vec<String>,
) -> Vec<Value> {
    let mut by_key: Vec<((String, String), Value)> = Vec::new();

    for source in [path_item.get("parameters"), operation.get("parameters")] {
        let Some(arr) = source.and_then(Value::as_array) else {
            continue;
        };
        for raw_param in arr {
            let mut visited = HashSet::new();
            let resolved = resolve_ref(root, raw_param, 0, &mut visited, warnings);
            let name = resolved
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let loc = resolved
                .get("in")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if name.is_empty() || loc.is_empty() {
                continue;
            }
            let dedup_key = (name, loc);
            if let Some(slot) = by_key.iter_mut().find(|(k, _)| *k == dedup_key) {
                slot.1 = resolved.clone();
            } else {
                by_key.push((dedup_key, resolved.clone()));
            }
        }
    }

    by_key.into_iter().map(|(_, v)| v).collect()
}

/// Imports an OpenAPI 3.0 / 3.1 or Swagger 2.0 specification file (JSON or YAML)
/// atomically inside a single `BEGIN IMMEDIATE` SQLite transaction.
pub async fn import_openapi_spec_from_file(
    pool: &SqlitePool,
    file_path: &Path,
    create_environment: bool,
) -> AppResult<ImportOpenApiReport> {
    let raw = read_bounded_spec_file(file_path).await?;
    import_openapi_spec_from_str(pool, &raw, create_environment).await
}

pub async fn import_openapi_spec_from_str(
    pool: &SqlitePool,
    raw: &str,
    create_environment: bool,
) -> AppResult<ImportOpenApiReport> {
    let root = parse_spec_document(raw)?;
    let (flavor, spec_version) = detect_spec_version(&root)?;

    let mut warnings = Vec::new();
    let info = root.get("info").and_then(Value::as_object);
    let collection_name = info
        .and_then(|i| i.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported OpenAPI")
        .to_string();
    let description = info
        .and_then(|i| i.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let base_url = extract_base_url(&root, flavor);
    let mut env_seeds: Vec<EnvVarSeed> = vec![EnvVarSeed {
        key: "base_url".to_string(),
        value: base_url,
        is_secret: false,
    }];

    // Preserve declared tag ordering from top-level `tags`
    let mut ordered_tags: Vec<String> = Vec::new();
    if let Some(tags) = root.get("tags").and_then(Value::as_array) {
        for t in tags {
            if let Some(name) = t.get("name").and_then(Value::as_str).map(str::trim)
                && !name.is_empty()
                && !ordered_tags.iter().any(|existing| existing == name)
            {
                ordered_tags.push(name.to_string());
            }
        }
    }

    let paths = root
        .get("paths")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::Validation("OpenAPI specification is missing a 'paths' object".to_string())
        })?;

    let mut operations: Vec<ParsedOperation> = Vec::new();

    for (raw_path, raw_path_item) in paths {
        let mut path_vis = HashSet::new();
        let path_item = resolve_ref(&root, raw_path_item, 0, &mut path_vis, &mut warnings);
        let Some(path_obj) = path_item.as_object() else {
            continue;
        };

        let converted_path = convert_path_templates(raw_path);
        let request_url = format!("{{{{base_url}}}}{converted_path}");

        for (method_key, op_val) in path_obj {
            let lower_key = method_key.to_ascii_lowercase();
            if lower_key == "trace" {
                push_unique_warning(
                    &mut warnings,
                    format!("Skipped TRACE {raw_path} (TRACE method is not supported)"),
                );
                continue;
            }
            let Some(method) = HttpMethod::parse_method(&lower_key) else {
                continue;
            };
            if !op_val.is_object() {
                continue;
            }

            let tag = op_val
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            if let Some(ref tag_name) = tag
                && !ordered_tags.iter().any(|t| t == tag_name)
            {
                ordered_tags.push(tag_name.clone());
            }

            let op_name = op_val
                .get("summary")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    op_val
                        .get("operationId")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("{} {raw_path}", method.as_str()));

            let merged_params = merge_parameters(&root, path_item, op_val, &mut warnings);
            let auth = resolve_security_auth(&root, flavor, op_val, &mut env_seeds, &mut warnings);

            let mut query_params = Vec::new();
            let mut headers = Vec::new();
            for p in &merged_params {
                let Some(name) = p.get("name").and_then(Value::as_str).map(str::trim) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let loc = p.get("in").and_then(Value::as_str).unwrap_or("");
                let required = p.get("required").and_then(Value::as_bool).unwrap_or(false);
                let sample_val = extract_param_example(&root, p, &mut warnings);

                if loc.eq_ignore_ascii_case("query") {
                    query_params.push(KeyValueItem {
                        key: name.to_string(),
                        value: sample_val,
                        enabled: required,
                    });
                } else if loc.eq_ignore_ascii_case("header") {
                    if name.eq_ignore_ascii_case("authorization") && auth != AuthConfig::None {
                        continue;
                    }
                    headers.push(KeyValueItem {
                        key: name.to_string(),
                        value: sample_val.clone(),
                        enabled: required || !sample_val.is_empty(),
                    });
                }
            }

            let body = match flavor {
                SpecFlavor::OpenApi3 => extract_oas3_request_body(&root, op_val, &mut warnings),
                SpecFlavor::Swagger2 => {
                    extract_swagger2_body(&root, op_val, &merged_params, &mut warnings)
                }
            };

            operations.push(ParsedOperation {
                tag,
                name: op_name,
                method,
                url: request_url.clone(),
                query_params,
                headers,
                auth,
                body,
            });
        }
    }

    if operations.is_empty() {
        return Err(AppError::Validation(
            "No supported HTTP operations were found in the OpenAPI/Swagger specification"
                .to_string(),
        ));
    }

    // Only keep tags that actually own at least one operation
    let used_tags: HashSet<&str> = operations
        .iter()
        .filter_map(|op| op.tag.as_deref())
        .collect();
    let active_tags: Vec<String> = ordered_tags
        .into_iter()
        .filter(|t| used_tags.contains(t.as_str()))
        .collect();

    // Atomic single-transaction SQLite persistence (`BEGIN IMMEDIATE`)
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

    let mut tag_to_folder_id: HashMap<String, String> = HashMap::with_capacity(active_tags.len());
    for (idx, tag_name) in active_tags.iter().enumerate() {
        let folder_id = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at)
             VALUES (?, ?, NULL, ?, ?, ?, ?)",
        )
        .bind(&folder_id)
        .bind(&collection_id)
        .bind(tag_name)
        .bind(idx as i64)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        tag_to_folder_id.insert(tag_name.clone(), folder_id);
    }

    let mut per_parent_order: HashMap<Option<String>, i64> = HashMap::new();
    let default_settings_json =
        serde_json::to_string(&RequestSettings::default()).unwrap_or_else(|_| "{}".to_string());

    for op in &operations {
        let folder_id = op
            .tag
            .as_ref()
            .and_then(|t| tag_to_folder_id.get(t))
            .cloned();
        let sort_order = *per_parent_order.entry(folder_id.clone()).or_insert(0);
        *per_parent_order.entry(folder_id.clone()).or_insert(0) += 1;

        let req_id = Uuid::now_v7().to_string();
        let headers_json = serde_json::to_string(&op.headers).unwrap_or_else(|_| "[]".to_string());
        let params_json =
            serde_json::to_string(&op.query_params).unwrap_or_else(|_| "[]".to_string());
        let auth_type = op.auth.auth_type_str().to_string();
        let auth_config_json =
            serde_json::to_string(&op.auth).unwrap_or_else(|_| "{}".to_string());
        let body_type = op.body.body_type_str().to_string();
        let body_content = serde_json::to_string(&op.body).unwrap_or_else(|_| "{}".to_string());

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
        .bind(&op.name)
        .bind(op.method.as_str())
        .bind(&op.url)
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

    let (environment_id, environment_name) = if create_environment {
        let (env_id, env_name) =
            create_companion_environment_tx(&mut tx, &collection_name, &env_seeds, &now).await?;
        (Some(env_id), Some(env_name))
    } else {
        (None, None)
    };

    tx.commit().await?;

    Ok(ImportOpenApiReport {
        collection_id,
        collection_name,
        spec_version,
        folders_imported: active_tags.len() as u32,
        requests_imported: operations.len() as u32,
        environment_id,
        environment_name,
        warnings,
    })
}

async fn create_companion_environment_tx(
    tx: &mut Transaction<'_, Sqlite>,
    collection_name: &str,
    seeds: &[EnvVarSeed],
    now: &str,
) -> AppResult<(String, String)> {
    let existing_names: Vec<String> = sqlx::query_scalar("SELECT name FROM environments")
        .fetch_all(&mut **tx)
        .await?;

    let base_name = format!("{collection_name} (OpenAPI)");
    let mut candidate = base_name.clone();
    let mut suffix = 2u32;
    while existing_names
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&candidate))
    {
        candidate = format!("{base_name} ({suffix})");
        suffix += 1;
    }

    let env_id = Uuid::now_v7().to_string();
    sqlx::query(
        "INSERT INTO environments (id, name, is_active, created_at, updated_at)
         VALUES (?, ?, 0, ?, ?)",
    )
    .bind(&env_id)
    .bind(&candidate)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;

    for seed in seeds {
        let var_id = Uuid::now_v7().to_string();
        // Placeholder auth secrets start empty (no plaintext secret written to SQLite)
        sqlx::query(
            "INSERT INTO environment_variables
                (id, environment_id, key, value, is_secret, secret_ref, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, NULL, 1, ?, ?)",
        )
        .bind(&var_id)
        .bind(&env_id)
        .bind(&seed.key)
        .bind(if seed.is_secret { "" } else { &seed.value })
        .bind(i64::from(seed.is_secret))
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    Ok((env_id, candidate))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::database::repositories::environment_repo;
    use crate::security::secret_store::{MemorySecretStore, SecretStore};
    use crate::services::collection_service;

    const SAMPLE_OAS3_YAML: &str = r##"
openapi: 3.0.3
info:
  title: Petstore API
  description: Sample OpenAPI 3 YAML specification
servers:
  - url: https://{env}.petstore.example.com/v2
    variables:
      env:
        default: api
tags:
  - name: Pets
  - name: Admin
security:
  - BearerAuth: []
components:
  securitySchemes:
    BearerAuth:
      type: http
      scheme: bearer
    ApiKeyHeader:
      type: apiKey
      in: header
      name: X-Admin-Key
  parameters:
    LimitParam:
      name: limit
      in: query
      required: false
      schema:
        type: integer
        default: 20
  schemas:
    Pet:
      type: object
      properties:
        id:
          type: integer
          example: 42
        name:
          type: string
          example: "Milo"
        parent:
          $ref: "#/components/schemas/Pet"
paths:
  /pets/{petId}:
    parameters:
      - name: petId
        in: path
        required: true
        schema:
          type: string
    get:
      tags: [Pets]
      summary: Get Pet By ID
      parameters:
        - $ref: "#/components/parameters/LimitParam"
      responses:
        200:
          description: OK
        404:
          description: Not found
    post:
      tags: [Pets]
      summary: Update Pet
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: "#/components/schemas/Pet"
      responses:
        200:
          description: Updated
  /admin/upload:
    post:
      tags: [Admin]
      summary: Upload Avatar
      security:
        - ApiKeyHeader: []
      requestBody:
        content:
          multipart/form-data:
            schema:
              type: object
              properties:
                label:
                  type: string
                  example: "front"
                avatar:
                  type: string
                  format: binary
      responses:
        201:
          description: Created
  /health:
    get:
      summary: Health Check
      security: []
      responses:
        200:
          description: Healthy
    trace:
      summary: Unsupported Trace
      responses:
        200:
          description: Ignored
  /external-test:
    get:
      summary: External Ref Test
      parameters:
        - $ref: "https://evil.example.com/param.yaml"
      responses:
        200:
          description: OK
"##;

    const SAMPLE_SWAGGER2_JSON: &str = r##"{
  "swagger": "2.0",
  "info": { "title": "Legacy Orders API", "version": "1.0.0" },
  "schemes": ["http", "https"],
  "host": "orders.example.com",
  "basePath": "/api/v1",
  "securityDefinitions": {
    "BasicAuth": { "type": "basic" }
  },
  "security": [{ "BasicAuth": [] }],
  "definitions": {
    "OrderInput": {
      "type": "object",
      "properties": {
        "sku": { "type": "string", "example": "SKU-001" },
        "qty": { "type": "integer", "default": 2 }
      }
    }
  },
  "paths": {
    "/orders": {
      "post": {
        "tags": ["Orders"],
        "operationId": "createOrder",
        "parameters": [
          {
            "in": "body",
            "name": "body",
            "schema": { "$ref": "#/definitions/OrderInput" }
          }
        ],
        "responses": { "201": { "description": "Created" } }
      }
    },
    "/orders/export": {
      "post": {
        "tags": ["Orders"],
        "summary": "Export Form",
        "consumes": ["application/x-www-form-urlencoded"],
        "parameters": [
          { "in": "formData", "name": "format", "type": "string", "default": "csv", "required": true }
        ],
        "responses": { "200": { "description": "OK" } }
      }
    }
  }
}"##;

    #[tokio::test]
    async fn imports_openapi3_yaml_with_numeric_keys_refs_circular_schemas_and_env() {
        let pool = init_in_memory_pool().await.expect("pool");
        let report = import_openapi_spec_from_str(&pool, SAMPLE_OAS3_YAML, true)
            .await
            .expect("import oas3 yaml");

        assert_eq!(report.collection_name, "Petstore API");
        assert_eq!(report.spec_version, "OpenAPI 3.0.3");
        assert_eq!(report.folders_imported, 2); // Pets, Admin
        assert_eq!(report.requests_imported, 5); // 2 Pets + 1 Admin + 2 root (trace skipped)
        assert!(report.environment_id.is_some());
        assert_eq!(
            report.environment_name.as_deref(),
            Some("Petstore API (OpenAPI)")
        );
        // Should warn about TRACE and external $ref
        assert!(report.warnings.iter().any(|w| w.contains("TRACE")));
        assert!(report.warnings.iter().any(|w| w.contains("external $ref")));

        let trees = collection_service::get_collections_tree(&pool)
            .await
            .expect("tree");
        assert_eq!(trees.len(), 1);
        let col_tree = &trees[0];
        assert_eq!(col_tree.folders.len(), 2);
        assert_eq!(col_tree.folders[0].folder.name, "Pets");
        assert_eq!(col_tree.folders[1].folder.name, "Admin");
        assert_eq!(col_tree.requests.len(), 2); // /health + /external-test at root

        // Verify POST /pets/{petId} converted path param + synthesized circular schema cleanly + Bearer auth
        let post_pet_summary = col_tree.folders[0]
            .requests
            .iter()
            .find(|r| r.method == "POST")
            .expect("POST pet");
        let post_pet = collection_service::get_saved_request(&pool, &post_pet_summary.id)
            .await
            .expect("saved req");
        assert_eq!(post_pet.url, "{{base_url}}/pets/{{petId}}");
        assert_eq!(
            post_pet.auth,
            AuthConfig::Bearer {
                token: "{{bearer_token}}".to_string()
            }
        );
        match post_pet.body {
            RequestBody::Json { content } => {
                let parsed: Value = serde_json::from_str(&content).expect("valid json sample");
                assert_eq!(parsed["id"], 42);
                assert_eq!(parsed["name"], "Milo");
                assert_eq!(parsed["parent"], Value::Null); // circular ref broken cleanly
            }
            other => panic!("expected JSON body, got {other:?}"),
        }

        // Verify Admin upload has ApiKey auth and multipart File + Text items
        let upload_summary = &col_tree.folders[1].requests[0];
        let upload_req = collection_service::get_saved_request(&pool, &upload_summary.id)
            .await
            .expect("upload req");
        assert_eq!(
            upload_req.auth,
            AuthConfig::ApiKey {
                key: "X-Admin-Key".to_string(),
                value: "{{api_key}}".to_string(),
                add_to: ApiKeyLocation::Header,
            }
        );
        match upload_req.body {
            RequestBody::FormData { items } => {
                assert!(items.iter().any(|i| matches!(i, FormDataItem::File { key, .. } if key == "avatar")));
                assert!(items.iter().any(|i| matches!(i, FormDataItem::Text { key, value, .. } if key == "label" && value == "front")));
            }
            other => panic!("expected FormData, got {other:?}"),
        }

        // Verify /health with `security: []` has AuthConfig::None
        let health_summary = col_tree
            .requests
            .iter()
            .find(|r| r.name == "Health Check")
            .expect("health");
        let health_req = collection_service::get_saved_request(&pool, &health_summary.id)
            .await
            .expect("health req");
        assert_eq!(health_req.auth, AuthConfig::None);

        // Verify companion environment has substituted server variable in base_url
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
        let env_detail = environment_repo::get_environment_detail(
            &pool,
            &secrets,
            report.environment_id.as_deref().unwrap(),
        )
        .await
        .expect("env");
        let base_var = env_detail
            .variables
            .iter()
            .find(|v| v.key == "base_url")
            .expect("base_url var");
        assert_eq!(base_var.value, "https://api.petstore.example.com/v2");
        assert!(env_detail.variables.iter().any(|v| v.key == "bearer_token" && v.is_secret));
    }

    #[tokio::test]
    async fn imports_swagger2_json_with_definitions_basic_auth_and_urlencoded() {
        let pool = init_in_memory_pool().await.expect("pool");
        let report = import_openapi_spec_from_str(&pool, SAMPLE_SWAGGER2_JSON, true)
            .await
            .expect("import swagger 2");

        assert_eq!(report.collection_name, "Legacy Orders API");
        assert_eq!(report.spec_version, "Swagger 2.0");
        assert_eq!(report.folders_imported, 1);
        assert_eq!(report.requests_imported, 2);

        let trees = collection_service::get_collections_tree(&pool)
            .await
            .expect("tree");
        let folder = &trees[0].folders[0];
        assert_eq!(folder.folder.name, "Orders");

        let create_summary = folder
            .requests
            .iter()
            .find(|r| r.name == "createOrder")
            .expect("createOrder");
        let create_req = collection_service::get_saved_request(&pool, &create_summary.id)
            .await
            .expect("saved");
        assert_eq!(create_req.url, "{{base_url}}/orders");
        assert_eq!(
            create_req.auth,
            AuthConfig::Basic {
                username: "{{basic_username}}".to_string(),
                password: "{{basic_password}}".to_string(),
            }
        );
        match create_req.body {
            RequestBody::Json { content } => {
                let v: Value = serde_json::from_str(&content).unwrap();
                assert_eq!(v["sku"], "SKU-001");
                assert_eq!(v["qty"], 2);
            }
            other => panic!("expected JSON, got {other:?}"),
        }

        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
        let env = environment_repo::get_environment_detail(
            &pool,
            &secrets,
            report.environment_id.as_deref().unwrap(),
        )
        .await
        .expect("env");
        let base_var = env.variables.iter().find(|v| v.key == "base_url").unwrap();
        assert_eq!(base_var.value, "https://orders.example.com/api/v1");
    }

    #[tokio::test]
    async fn rejects_non_openapi_documents() {
        let pool = init_in_memory_pool().await.expect("pool");
        let err = import_openapi_spec_from_str(&pool, r#"{"hello":"world"}"#, false)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "VALIDATION_ERROR");
    }
}
