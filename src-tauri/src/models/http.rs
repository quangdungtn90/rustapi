use serde::{Deserialize, Serialize};

use crate::security::log_redactor::{REDACTED_VALUE, is_sensitive_header};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl HttpMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
        }
    }

    pub fn parse_method(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "HEAD" => Some(Self::Head),
            "OPTIONS" => Some(Self::Options),
            _ => None,
        }
    }

    pub fn to_reqwest(self) -> reqwest::Method {
        match self {
            Self::Get => reqwest::Method::GET,
            Self::Post => reqwest::Method::POST,
            Self::Put => reqwest::Method::PUT,
            Self::Patch => reqwest::Method::PATCH,
            Self::Delete => reqwest::Method::DELETE,
            Self::Head => reqwest::Method::HEAD,
            Self::Options => reqwest::Method::OPTIONS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ApiKeyLocation {
    #[default]
    Header,
    Query,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AuthConfig {
    #[default]
    None,
    Inherit,
    Bearer {
        #[serde(default)]
        token: String,
    },
    Basic {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
    },
    ApiKey {
        #[serde(default)]
        key: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        add_to: ApiKeyLocation,
    },
    CustomHeaders {
        #[serde(default)]
        headers: Vec<KeyValueItem>,
    },
}

impl AuthConfig {
    pub fn auth_type_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Inherit => "inherit",
            Self::Bearer { .. } => "bearer",
            Self::Basic { .. } => "basic",
            Self::ApiKey { .. } => "apiKey",
            Self::CustomHeaders { .. } => "customHeaders",
        }
    }

    /// Returns a copy safe for SQLite history snapshots: preserves safe `{{variable}}` templates
    /// while redacting any hardcoded literal secrets to `[REDACTED]`.
    pub fn redacted(&self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Inherit => Self::Inherit,
            Self::Bearer { token } => Self::Bearer {
                token: redact_preserving_template(token),
            },
            Self::Basic { username, password } => Self::Basic {
                username: username.clone(),
                password: redact_preserving_template(password),
            },
            Self::ApiKey { key, value, add_to } => Self::ApiKey {
                key: key.clone(),
                value: redact_preserving_template(value),
                add_to: *add_to,
            },
            Self::CustomHeaders { headers } => Self::CustomHeaders {
                headers: headers
                    .iter()
                    .map(|h| KeyValueItem {
                        key: h.key.clone(),
                        value: redact_preserving_template(&h.value),
                        enabled: h.enabled,
                    })
                    .collect(),
            },
        }
    }
}

/// Returns `true` when `value` contains at least one `{{var}}` placeholder and no literal secret
/// characters outside whitespace, optional auth scheme prefix (`Bearer` / `Basic`), and `{{...}}`.
fn is_safe_template_expression(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return true;
    }

    let rest = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .or_else(|| trimmed.strip_prefix("Basic "))
        .or_else(|| trimmed.strip_prefix("basic "))
        .unwrap_or(trimmed)
        .trim();

    if !rest.contains("{{") {
        return false;
    }

    let mut cursor = rest;
    let mut found_placeholder = false;
    while !cursor.is_empty() {
        if let Some(after_open) = cursor.strip_prefix("{{") {
            let Some(close_idx) = after_open.find("}}") else {
                return false;
            };
            let var_name = after_open[..close_idx].trim();
            if var_name.is_empty() {
                return false;
            }
            found_placeholder = true;
            cursor = &after_open[close_idx + 2..];
        } else if cursor.starts_with(char::is_whitespace) {
            cursor = cursor.trim_start();
        } else {
            return false;
        }
    }
    found_placeholder
}

fn redact_preserving_template(value: &str) -> String {
    if value.trim().is_empty() || is_safe_template_expression(value) {
        value.to_string()
    } else {
        REDACTED_VALUE.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyValueItem {
    pub key: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FormDataItem {
    Text {
        key: String,
        value: String,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    File {
        key: String,
        file_path: String,
        #[serde(default = "default_true")]
        enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RequestBody {
    #[default]
    None,
    Json {
        content: String,
    },
    Text {
        content: String,
        #[serde(default)]
        content_type: Option<String>,
    },
    UrlEncoded {
        items: Vec<KeyValueItem>,
    },
    FormData {
        items: Vec<FormDataItem>,
    },
    Binary {
        file_path: String,
        #[serde(default)]
        content_type: Option<String>,
    },
    Graphql {
        #[serde(default)]
        query: String,
        #[serde(default)]
        variables: String,
    },
}

impl RequestBody {
    pub fn body_type_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Json { .. } => "json",
            Self::Text { .. } => "text",
            Self::UrlEncoded { .. } => "urlEncoded",
            Self::FormData { .. } => "formData",
            Self::Binary { .. } => "binary",
            Self::Graphql { .. } => "graphql",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    #[default]
    Inherit,
    Direct,
    Profile,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestSettings {
    pub timeout_ms: Option<u64>,
    pub follow_redirects: bool,
    pub max_redirects: Option<u32>,
    /// Defaults to `true` (never disabled unless explicitly overridden by user).
    pub verify_tls: Option<bool>,
    pub max_preview_bytes: Option<u64>,
    pub proxy_mode: ProxyMode,
    pub proxy_profile_id: Option<String>,
    pub proxy_url: Option<String>,
    #[serde(default = "default_true")]
    pub use_cookie_jar: bool,
}

impl Default for RequestSettings {
    fn default() -> Self {
        Self {
            timeout_ms: None,
            follow_redirects: true,
            max_redirects: None,
            verify_tls: None,
            max_preview_bytes: None,
            proxy_mode: ProxyMode::Inherit,
            proxy_profile_id: None,
            proxy_url: None,
            use_cookie_jar: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ExtractorSource {
    #[default]
    JsonPath,
    Header,
    Cookie,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseExtractor {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub source: ExtractorSource,
    /// JSONPath (e.g. `$.data.token`), header name (e.g. `X-Request-Id`), or cookie name.
    pub expression: String,
    /// Environment variable name to write into the active Environment.
    pub target_variable: String,
    /// If true (or if the existing variable is secret), writes directly into the OS Secret Vault.
    #[serde(default)]
    pub is_secret: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AssertionTarget {
    #[default]
    Status,
    LatencyMs,
    JsonPath,
    Header,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AssertionOperator {
    #[default]
    Eq,
    Neq,
    Contains,
    NotContains,
    Lt,
    Lte,
    Gt,
    Gte,
    Exists,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseAssertion {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub target: AssertionTarget,
    /// Optional expression for `jsonPath` or `header` targets.
    #[serde(default)]
    pub expression: String,
    #[serde(default)]
    pub operator: AssertionOperator,
    #[serde(default)]
    pub expected: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PostResponseConfig {
    #[serde(default)]
    pub extractors: Vec<ResponseExtractor>,
    #[serde(default)]
    pub assertions: Vec<ResponseAssertion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedVariableResult {
    pub extractor_id: String,
    pub variable_name: String,
    pub source: ExtractorSource,
    pub expression: String,
    pub is_secret: bool,
    /// Redacted (`[SECRET]`) when `is_secret == true`, otherwise truncated preview.
    pub value_preview: String,
    pub updated_env_name: Option<String>,
    pub success: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssertionResult {
    pub assertion_id: String,
    pub passed: bool,
    pub target: AssertionTarget,
    pub expression: String,
    pub operator: AssertionOperator,
    pub expected: String,
    pub actual: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequestInput {
    /// Optional client-provided ID so Frontend can call `cancel_http_request(executionId)`.
    #[serde(default)]
    pub execution_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub query_params: Vec<KeyValueItem>,
    #[serde(default)]
    pub headers: Vec<KeyValueItem>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub body: RequestBody,
    #[serde(default)]
    pub settings: RequestSettings,
    #[serde(default)]
    pub post_response: PostResponseConfig,
}

impl HttpRequestInput {
    /// Produces a JSON snapshot safe for SQLite history storage (redacts sensitive literal headers & auth).
    pub fn redacted_snapshot_json(&self) -> String {
        let mut safe_copy = self.clone();
        safe_copy.execution_id = None;
        for h in &mut safe_copy.headers {
            if is_sensitive_header(&h.key) {
                h.value = redact_preserving_template(&h.value);
            }
        }
        safe_copy.auth = safe_copy.auth.redacted();
        serde_json::to_string(&safe_copy).unwrap_or_else(|_| "{}".to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseHeader {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseCookie {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub expires: Option<String>,
    pub max_age: Option<i64>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponseBodyKind {
    Json,
    Html,
    Xml,
    Text,
    Binary,
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpResponseOutput {
    pub execution_id: String,
    pub status_code: u16,
    pub status_text: String,
    pub http_version: String,
    pub final_url: String,
    pub redirect_chain: Vec<String>,
    pub headers: Vec<ResponseHeader>,
    pub cookies: Vec<ResponseCookie>,
    /// UTF-8 preview text (or empty string when `is_binary` is true).
    pub body: String,
    /// Optional base64 data URI payload only for small binary image previews (<= 512 KiB).
    pub binary_preview_data_url: Option<String>,
    pub body_kind: ResponseBodyKind,
    pub content_type: Option<String>,
    pub suggested_filename: Option<String>,
    pub size_bytes: u64,
    pub preview_bytes: u64,
    pub is_truncated: bool,
    pub is_binary: bool,
    pub is_insecure_http: bool,
    pub security_warning: Option<String>,
    pub ttfb_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResponseOutput {
    pub file_path: String,
    pub status_code: u16,
    pub bytes_written: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMetadataOutput {
    pub file_path: String,
    pub file_name: String,
    pub size_bytes: u64,
}

/// Real-time transfer lifecycle & progress events for `execute_http_request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HttpTransferProgressEvent {
    Connecting {
        execution_id: String,
    },
    UploadingBody {
        execution_id: String,
        bytes_sent: u64,
        total_bytes: Option<u64>,
    },
    HeadersReceived {
        execution_id: String,
        status_code: u16,
        ttfb_ms: u64,
        content_length: Option<u64>,
    },
    ReceivingBody {
        execution_id: String,
        bytes_received: u64,
        total_bytes: Option<u64>,
        preview_cap_bytes: u64,
    },
}

/// Real-time streaming disk-download progress events for `download_http_response`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DownloadProgressEvent {
    Started {
        execution_id: String,
        status_code: u16,
        total_bytes: Option<u64>,
        content_type: Option<String>,
    },
    Progress {
        execution_id: String,
        bytes_received: u64,
        total_bytes: Option<u64>,
        bytes_per_sec: u64,
        elapsed_ms: u64,
    },
    Completed {
        execution_id: String,
        file_path: String,
        status_code: u16,
        bytes_written: u64,
        total_ms: u64,
    },
    Cancelled {
        execution_id: String,
        bytes_written: u64,
    },
    Failed {
        execution_id: String,
        code: String,
        message: String,
    },
}

/// Real-time Server-Sent Events (`text/event-stream`) streaming events for `stream_http_sse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SseStreamEvent {
    Started {
        execution_id: String,
        status_code: u16,
        content_type: Option<String>,
    },
    Event {
        execution_id: String,
        index: u64,
        event_type: String,
        id: Option<String>,
        data: String,
        elapsed_ms: u64,
    },
    Completed {
        execution_id: String,
        status_code: u16,
        event_count: u64,
        bytes_received: u64,
        total_ms: u64,
    },
    Cancelled {
        execution_id: String,
        event_count: u64,
        bytes_received: u64,
    },
    Failed {
        execution_id: String,
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SseStreamSummary {
    pub execution_id: String,
    pub status_code: u16,
    pub event_count: u64,
    pub bytes_received: u64,
    pub total_ms: u64,
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_request_body_variants_in_camel_case() {
        let text = RequestBody::Text {
            content: "hello".to_string(),
            content_type: Some("text/plain".to_string()),
        };
        let v = serde_json::to_value(&text).expect("serialize text");
        assert_eq!(v["type"], "text");
        assert_eq!(v["contentType"], "text/plain");

        let bin = RequestBody::Binary {
            file_path: "C:/tmp/a.bin".to_string(),
            content_type: Some("application/octet-stream".to_string()),
        };
        let v_bin = serde_json::to_value(&bin).expect("serialize binary");
        assert_eq!(v_bin["type"], "binary");
        assert_eq!(v_bin["filePath"], "C:/tmp/a.bin");
        assert_eq!(v_bin["contentType"], "application/octet-stream");

        let form = RequestBody::FormData {
            items: vec![FormDataItem::File {
                key: "avatar".to_string(),
                file_path: "C:/tmp/pic.png".to_string(),
                enabled: true,
            }],
        };
        let v_form = serde_json::to_value(&form).expect("serialize form");
        assert_eq!(v_form["type"], "formData");
        assert_eq!(v_form["items"][0]["kind"], "file");
        assert_eq!(v_form["items"][0]["filePath"], "C:/tmp/pic.png");
    }

    #[test]
    fn serializes_and_redacts_auth_config_while_preserving_templates() {
        let api_key = AuthConfig::ApiKey {
            key: "X-API-Key".to_string(),
            value: "sk-live-secret".to_string(),
            add_to: ApiKeyLocation::Header,
        };
        let val = serde_json::to_value(&api_key).expect("serialize auth");
        assert_eq!(val["type"], "apiKey");
        assert_eq!(val["addTo"], "header");

        let redacted = api_key.redacted();
        assert_eq!(
            redacted,
            AuthConfig::ApiKey {
                key: "X-API-Key".to_string(),
                value: REDACTED_VALUE.to_string(),
                add_to: ApiKeyLocation::Header,
            }
        );

        let templated = AuthConfig::Bearer {
            token: "{{api_token}}".to_string(),
        };
        assert_eq!(templated.redacted(), templated);
    }
}
