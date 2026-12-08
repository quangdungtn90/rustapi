use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;

use crate::models::http::{ApiKeyLocation, AuthConfig, KeyValueItem};

/// Metadata produced by auth injection so callers can redact and strip
/// custom auth headers/values even when they use non-standard header names.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InjectedAuthMeta {
    pub sensitive_headers: Vec<String>,
    pub sensitive_values: Vec<String>,
}

fn has_enabled_header(headers: &[KeyValueItem], target_name: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.key.trim().eq_ignore_ascii_case(target_name))
}

fn push_unique_ci(list: &mut Vec<String>, value: &str) {
    if !value.is_empty() && !list.iter().any(|existing| existing.eq_ignore_ascii_case(value)) {
        list.push(value.to_string());
    }
}

/// Applies `auth` onto `headers` / `query_params` after variable resolution.
/// Explicit enabled headers already set by the user take precedence so duplicate headers are never emitted.
pub fn apply_auth_to_parts(
    auth: &AuthConfig,
    headers: &mut Vec<KeyValueItem>,
    query_params: &mut Vec<KeyValueItem>,
) -> InjectedAuthMeta {
    let mut meta = InjectedAuthMeta::default();

    match auth {
        AuthConfig::None | AuthConfig::Inherit => {}
        AuthConfig::Bearer { token } => {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                push_unique_ci(&mut meta.sensitive_headers, "authorization");
                if !has_enabled_header(headers, "authorization") {
                    headers.push(KeyValueItem {
                        key: "Authorization".to_string(),
                        value: format!("Bearer {trimmed}"),
                        enabled: true,
                    });
                }
            }
        }
        AuthConfig::Basic { username, password } => {
            if !username.is_empty() || !password.is_empty() {
                push_unique_ci(&mut meta.sensitive_headers, "authorization");
                if !has_enabled_header(headers, "authorization") {
                    let encoded = BASE64_STANDARD.encode(format!("{username}:{password}"));
                    headers.push(KeyValueItem {
                        key: "Authorization".to_string(),
                        value: format!("Basic {encoded}"),
                        enabled: true,
                    });
                }
            }
        }
        AuthConfig::ApiKey { key, value, add_to } => {
            let trimmed_key = key.trim();
            if !trimmed_key.is_empty() {
                match add_to {
                    ApiKeyLocation::Header => {
                        push_unique_ci(&mut meta.sensitive_headers, trimmed_key);
                        if !has_enabled_header(headers, trimmed_key) {
                            headers.push(KeyValueItem {
                                key: trimmed_key.to_string(),
                                value: value.clone(),
                                enabled: true,
                            });
                        }
                    }
                    ApiKeyLocation::Query => {
                        query_params.push(KeyValueItem {
                            key: trimmed_key.to_string(),
                            value: value.clone(),
                            enabled: true,
                        });
                        if !value.is_empty() {
                            meta.sensitive_values.push(value.clone());
                        }
                    }
                }
            }
        }
        AuthConfig::CustomHeaders {
            headers: custom_headers,
        } => {
            let to_inject: Vec<KeyValueItem> = custom_headers
                .iter()
                .filter(|h| h.enabled && !h.key.trim().is_empty())
                .cloned()
                .collect();

            for item in to_inject {
                let trimmed_key = item.key.trim().to_string();
                push_unique_ci(&mut meta.sensitive_headers, &trimmed_key);
                if !has_enabled_header(headers, &trimmed_key) {
                    headers.push(KeyValueItem {
                        key: trimmed_key,
                        value: item.value,
                        enabled: true,
                    });
                }
            }
        }
    }

    meta
}
