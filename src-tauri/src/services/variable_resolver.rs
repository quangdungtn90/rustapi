use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::database::repositories::environment_repo;
use crate::error::AppResult;
use crate::models::environment::ResolvedEnvVar;
use crate::models::http::{
    AuthConfig, FormDataItem, HttpRequestInput, KeyValueItem, RequestBody,
};
use crate::security::log_redactor::REDACTED_VALUE;
use crate::security::secret_store::SecretStore;
use crate::websocket::models::WsConnectInput;

#[derive(Debug, Clone)]
pub struct ResolvedRequest {
    pub request: HttpRequestInput,
    /// Concrete secret values substituted during resolution (used to scrub history URLs & logs).
    pub secret_values: Vec<String>,
    /// Names of `{{var}}` placeholders that were not defined in the active environment.
    pub unresolved_variables: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedWsConnect {
    pub input: WsConnectInput,
    pub secret_values: Vec<String>,
    pub unresolved_variables: Vec<String>,
}

struct ResolutionContext {
    vars: HashMap<String, (String, bool)>,
    secret_values: Vec<String>,
    unresolved: Vec<String>,
}

impl ResolutionContext {
    fn new(env_vars: Vec<ResolvedEnvVar>) -> Self {
        let mut vars = HashMap::with_capacity(env_vars.len());
        for v in env_vars {
            vars.insert(v.key, (v.value, v.is_secret));
        }
        Self {
            vars,
            secret_values: Vec::new(),
            unresolved: Vec::new(),
        }
    }

    fn record_secret(&mut self, value: &str) {
        if !value.is_empty() && !self.secret_values.iter().any(|s| s == value) {
            self.secret_values.push(value.to_string());
        }
    }

    fn record_unresolved(&mut self, name: &str) {
        if !self.unresolved.iter().any(|u| u == name) {
            self.unresolved.push(name.to_string());
        }
    }

    /// Performs single-pass, non-recursive `{{variable}}` interpolation.
    /// Built-in dynamic tokens (`{{$uuid}}`, `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`)
    /// are supported alongside active environment variables.
    fn resolve_str(&mut self, input: &str) -> String {
        if !input.contains("{{") {
            return input.to_string();
        }

        let mut output = String::with_capacity(input.len());
        let mut cursor = input;

        while let Some(open_idx) = cursor.find("{{") {
            output.push_str(&cursor[..open_idx]);
            let after_open = &cursor[open_idx + 2..];

            let Some(close_idx) = after_open.find("}}") else {
                // Unclosed `{{` — keep remainder literally
                output.push_str("{{");
                output.push_str(after_open);
                return output;
            };

            let raw_token = &after_open[..close_idx];
            let var_name = raw_token.trim();

            if var_name.is_empty() || var_name.contains('{') || var_name.contains('\n') {
                output.push_str("{{");
                output.push_str(raw_token);
                output.push_str("}}");
            } else if let Some((val, is_secret)) = self.vars.get(var_name).cloned() {
                if is_secret {
                    self.record_secret(&val);
                }
                output.push_str(&val);
            } else if let Some(dynamic_val) = resolve_builtin(var_name) {
                output.push_str(&dynamic_val);
            } else {
                self.record_unresolved(var_name);
                output.push_str("{{");
                output.push_str(raw_token);
                output.push_str("}}");
            }

            cursor = &after_open[close_idx + 2..];
        }

        output.push_str(cursor);
        output
    }

    fn resolve_kv_list(&mut self, items: &[KeyValueItem]) -> Vec<KeyValueItem> {
        items
            .iter()
            .map(|item| {
                if !item.enabled {
                    return item.clone();
                }
                KeyValueItem {
                    key: self.resolve_str(&item.key),
                    value: self.resolve_str(&item.value),
                    enabled: item.enabled,
                }
            })
            .collect()
    }

    fn resolve_auth(&mut self, auth: &AuthConfig) -> AuthConfig {
        match auth {
            AuthConfig::None => AuthConfig::None,
            AuthConfig::Inherit => AuthConfig::Inherit,
            AuthConfig::Bearer { token } => AuthConfig::Bearer {
                token: self.resolve_str(token),
            },
            AuthConfig::Basic { username, password } => AuthConfig::Basic {
                username: self.resolve_str(username),
                password: self.resolve_str(password),
            },
            AuthConfig::ApiKey { key, value, add_to } => AuthConfig::ApiKey {
                key: self.resolve_str(key),
                value: self.resolve_str(value),
                add_to: *add_to,
            },
            AuthConfig::CustomHeaders { headers } => AuthConfig::CustomHeaders {
                headers: self.resolve_kv_list(headers),
            },
        }
    }

    fn resolve_body(&mut self, body: &RequestBody) -> RequestBody {
        match body {
            RequestBody::None => RequestBody::None,
            RequestBody::Json { content } => RequestBody::Json {
                content: self.resolve_str(content),
            },
            RequestBody::Graphql { query, variables } => RequestBody::Graphql {
                query: self.resolve_str(query),
                variables: self.resolve_str(variables),
            },
            RequestBody::Text {
                content,
                content_type,
            } => RequestBody::Text {
                content: self.resolve_str(content),
                content_type: content_type.as_deref().map(|ct| self.resolve_str(ct)),
            },
            RequestBody::UrlEncoded { items } => RequestBody::UrlEncoded {
                items: self.resolve_kv_list(items),
            },
            RequestBody::FormData { items } => RequestBody::FormData {
                items: items
                    .iter()
                    .map(|item| match item {
                        FormDataItem::Text {
                            key,
                            value,
                            enabled,
                        } if *enabled => FormDataItem::Text {
                            key: self.resolve_str(key),
                            value: self.resolve_str(value),
                            enabled: true,
                        },
                        FormDataItem::File {
                            key,
                            file_path,
                            enabled,
                        } if *enabled => FormDataItem::File {
                            key: self.resolve_str(key),
                            file_path: self.resolve_str(file_path),
                            enabled: true,
                        },
                        disabled => disabled.clone(),
                    })
                    .collect(),
            },
            RequestBody::Binary {
                file_path,
                content_type,
            } => RequestBody::Binary {
                file_path: self.resolve_str(file_path),
                content_type: content_type.as_deref().map(|ct| self.resolve_str(ct)),
            },
        }
    }
}

fn resolve_builtin(name: &str) -> Option<String> {
    match name {
        "$uuid" | "$guid" => Some(Uuid::now_v7().to_string()),
        "$timestamp" => Some(Utc::now().timestamp().to_string()),
        "$isoTimestamp" => Some(Utc::now().to_rfc3339()),
        _ => None,
    }
}

/// Resolves `{{variables}}` in-memory on a cloned `HttpRequestInput` without mutating DB or input.
pub fn resolve_request_variables(
    input: &HttpRequestInput,
    env_vars: Vec<ResolvedEnvVar>,
) -> ResolvedRequest {
    let mut ctx = ResolutionContext::new(env_vars);

    let mut resolved_settings = input.settings.clone();
    if let Some(ref raw_proxy) = resolved_settings.proxy_url {
        resolved_settings.proxy_url = Some(ctx.resolve_str(raw_proxy));
    }

    let resolved_input = HttpRequestInput {
        execution_id: input.execution_id.clone(),
        request_id: input.request_id.clone(),
        method: input.method,
        url: ctx.resolve_str(&input.url),
        query_params: ctx.resolve_kv_list(&input.query_params),
        headers: ctx.resolve_kv_list(&input.headers),
        auth: ctx.resolve_auth(&input.auth),
        body: ctx.resolve_body(&input.body),
        settings: resolved_settings,
        post_response: input.post_response.clone(),
    };

    ResolvedRequest {
        request: resolved_input,
        secret_values: ctx.secret_values,
        unresolved_variables: ctx.unresolved,
    }
}

/// Loads the active environment's enabled variables (including OS-backed secrets) and resolves `input`.
pub async fn resolve_with_active_environment(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    input: &HttpRequestInput,
) -> AppResult<ResolvedRequest> {
    let env_vars = environment_repo::load_active_resolved_variables(pool, secrets).await?;
    Ok(resolve_request_variables(input, env_vars))
}

/// Resolves `{{variables}}` in-memory on a `WsConnectInput` (URL, query params, headers, auth, subprotocols).
pub fn resolve_ws_connect_variables(
    input: &WsConnectInput,
    env_vars: Vec<ResolvedEnvVar>,
) -> ResolvedWsConnect {
    let mut ctx = ResolutionContext::new(env_vars);
    let resolved_input = WsConnectInput {
        session_id: input.session_id.clone(),
        url: ctx.resolve_str(&input.url),
        query_params: ctx.resolve_kv_list(&input.query_params),
        headers: ctx.resolve_kv_list(&input.headers),
        auth: ctx.resolve_auth(&input.auth),
        subprotocols: input
            .subprotocols
            .iter()
            .map(|p| ctx.resolve_str(p))
            .collect(),
        verify_tls: input.verify_tls,
        timeout_ms: input.timeout_ms,
    };
    ResolvedWsConnect {
        input: resolved_input,
        secret_values: ctx.secret_values,
        unresolved_variables: ctx.unresolved,
    }
}

/// Loads active environment variables (including OS-backed secrets) and resolves `WsConnectInput`.
pub async fn resolve_ws_with_active_environment(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    input: &WsConnectInput,
) -> AppResult<ResolvedWsConnect> {
    let env_vars = environment_repo::load_active_resolved_variables(pool, secrets).await?;
    Ok(resolve_ws_connect_variables(input, env_vars))
}

/// Scrubs any substituted secret values (both raw and form-urlencoded forms) from text such as
/// history URLs or error messages before persisting to SQLite or emitting logs.
pub fn redact_secrets_in_text(text: &str, secret_values: &[String]) -> String {
    if secret_values.is_empty() || text.is_empty() {
        return text.to_string();
    }

    let mut sorted: Vec<&str> = secret_values
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    // Replace longest secrets first to avoid partial match artifacts
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));

    let mut sanitized = text.to_string();
    for secret in sorted {
        if sanitized.contains(secret) {
            sanitized = sanitized.replace(secret, REDACTED_VALUE);
        }
        let encoded: String = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect();
        if encoded != secret && sanitized.contains(&encoded) {
            sanitized = sanitized.replace(&encoded, REDACTED_VALUE);
        }
    }
    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::http::{ApiKeyLocation, HttpMethod, RequestSettings};

    fn sample_vars() -> Vec<ResolvedEnvVar> {
        vec![
            ResolvedEnvVar {
                key: "base_url".to_string(),
                value: "https://api.dev.local".to_string(),
                is_secret: false,
            },
            ResolvedEnvVar {
                key: "api_token".to_string(),
                value: "tok+secret/123".to_string(),
                is_secret: true,
            },
            ResolvedEnvVar {
                key: "recursive_a".to_string(),
                value: "{{api_token}}".to_string(),
                is_secret: false,
            },
        ]
    }

    #[test]
    fn resolves_variables_across_all_request_sections_without_recursion() {
        let input = HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Post,
            url: "{{ base_url }}/v1/items?ref={{missing_var}}".to_string(),
            query_params: vec![KeyValueItem {
                key: "token".to_string(),
                value: "{{api_token}}".to_string(),
                enabled: true,
            }],
            headers: vec![
                KeyValueItem {
                    key: "X-No-Recurse".to_string(),
                    value: "{{recursive_a}}".to_string(),
                    enabled: true,
                },
                KeyValueItem {
                    key: "X-Disabled".to_string(),
                    value: "{{should_not_resolve}}".to_string(),
                    enabled: false,
                },
            ],
            auth: AuthConfig::ApiKey {
                key: "X-Key".to_string(),
                value: "{{api_token}}".to_string(),
                add_to: ApiKeyLocation::Header,
            },
            body: RequestBody::Json {
                content: r#"{"id":"{{$uuid}}","token":"{{api_token}}"}"#.to_string(),
            },
            settings: RequestSettings::default(),
            post_response: Default::default(),
        };

        let resolved = resolve_request_variables(&input, sample_vars());

        assert_eq!(
            resolved.request.url,
            "https://api.dev.local/v1/items?ref={{missing_var}}"
        );
        assert_eq!(resolved.request.query_params[0].value, "tok+secret/123");
        // Single-pass prevents public `recursive_a` from expanding into secret `api_token`
        assert_eq!(resolved.request.headers[0].value, "{{api_token}}");
        // Disabled rows are untouched
        assert_eq!(resolved.request.headers[1].value, "{{should_not_resolve}}");
        assert_eq!(
            resolved.request.auth,
            AuthConfig::ApiKey {
                key: "X-Key".to_string(),
                value: "tok+secret/123".to_string(),
                add_to: ApiKeyLocation::Header,
            }
        );

        match &resolved.request.body {
            RequestBody::Json { content } => {
                assert!(!content.contains("{{$uuid}}"));
                assert!(content.contains("tok+secret/123"));
            }
            other => panic!("unexpected body: {other:?}"),
        }

        assert_eq!(resolved.secret_values, vec!["tok+secret/123".to_string()]);
        assert_eq!(resolved.unresolved_variables, vec!["missing_var".to_string()]);
    }

    #[test]
    fn redacts_both_raw_and_url_encoded_secrets_in_text() {
        let secrets = vec!["tok+secret/123".to_string()];
        let raw_url = "https://api.example.com/?key=tok%2Bsecret%2F123&plain=tok+secret/123";
        let scrubbed = redact_secrets_in_text(raw_url, &secrets);
        assert!(!scrubbed.contains("tok+secret/123"));
        assert!(!scrubbed.contains("tok%2Bsecret%2F123"));
        assert_eq!(
            scrubbed,
            "https://api.example.com/?key=[REDACTED]&plain=[REDACTED]"
        );
    }
}
