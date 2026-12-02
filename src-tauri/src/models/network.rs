use std::fmt::Debug;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::http::{AuthConfig, KeyValueItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    #[default]
    Http,
    Https,
    Socks5,
    Socks5h,
}

impl ProxyScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
            Self::Socks5h => "socks5h",
        }
    }

    pub fn parse_scheme(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "http" => Some(Self::Http),
            "https" => Some(Self::Https),
            "socks5" => Some(Self::Socks5),
            "socks5h" => Some(Self::Socks5h),
            _ => None,
        }
    }
}

/// Safe Frontend DTO for a saved Proxy Profile.
/// Password is NEVER serialized here — it stays exclusively in Windows Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyProfile {
    pub id: String,
    pub name: String,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub has_password: bool,
    pub no_proxy: String,
    pub is_default: bool,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProxyProfileInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub username: String,
    /// When `Some(val)` with non-empty string, writes/updates password in OS Credential Manager.
    /// When `None`, preserves existing stored password during edits.
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub clear_password: bool,
    #[serde(default)]
    pub no_proxy: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl SaveProxyProfileInput {
    pub fn validate(&self) -> AppResult<()> {
        if self.name.trim().is_empty() {
            return Err(AppError::Validation(
                "Proxy profile name cannot be empty".to_string(),
            ));
        }
        let host = self.host.trim();
        if host.is_empty()
            || host.contains("://")
            || host.contains('/')
            || host.chars().any(char::is_whitespace)
        {
            return Err(AppError::Validation(
                "Proxy host must be a valid hostname or IP address without scheme or path"
                    .to_string(),
            ));
        }
        if self.port == 0 {
            return Err(AppError::Validation(
                "Proxy port must be between 1 and 65535".to_string(),
            ));
        }
        Ok(())
    }
}

/// In-memory resolved proxy configuration used by `HttpClientManager`.
/// Custom `Debug` masks password so secrets are never accidentally logged.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedProxyConfig {
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub no_proxy: Option<String>,
}

impl Debug for ResolvedProxyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedProxyConfig")
            .field("url", &self.url)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[REDACTED]"))
            .field("no_proxy", &self.no_proxy)
            .finish()
    }
}

impl ResolvedProxyConfig {
    pub fn from_custom_url(raw: &str) -> Self {
        Self {
            url: raw.trim().to_string(),
            username: None,
            password: None,
            no_proxy: None,
        }
    }
}

/// Safe Frontend DTO for an imported Custom CA Certificate (omits raw PEM text from list responses).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaCertificateSummary {
    pub id: String,
    pub name: String,
    pub fingerprint_sha256: String,
    pub cert_count: u32,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsPreset {
    pub id: String,
    pub name: String,
    pub url: String,
    pub query_params: Vec<KeyValueItem>,
    pub headers: Vec<KeyValueItem>,
    pub auth: AuthConfig,
    pub subprotocols: Vec<String>,
    pub verify_tls: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveWsPresetInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub query_params: Vec<KeyValueItem>,
    #[serde(default)]
    pub headers: Vec<KeyValueItem>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub subprotocols: Vec<String>,
    #[serde(default = "default_true")]
    pub verify_tls: bool,
}

fn default_true() -> bool {
    true
}
