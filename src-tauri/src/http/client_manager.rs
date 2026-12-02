use std::sync::RwLock;
use std::time::Duration;

use reqwest::{Client, NoProxy, Proxy, redirect::Policy};

use crate::error::{AppError, AppResult};
use crate::models::network::ResolvedProxyConfig;
use crate::security::tls_config::build_reqwest_certs;

const POOL_MAX_IDLE_PER_HOST: usize = 16;
const POOL_IDLE_TIMEOUT_SECS: u64 = 90;
const TCP_KEEPALIVE_SECS: u64 = 60;
const CONNECT_TIMEOUT_SECS: u64 = 15;
const MAX_CACHED_CUSTOM_CLIENTS: usize = 8;

/// Client configuration dimensions that require distinct `reqwest::Client` pools.
/// Per-request timeout and redirect limits are handled outside the client so they share pools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientProfile {
    pub verify_tls: bool,
    pub proxy: Option<ResolvedProxyConfig>,
    pub ca_fingerprint: String,
}

impl Default for ClientProfile {
    fn default() -> Self {
        Self {
            verify_tls: true,
            proxy: None,
            ca_fingerprint: String::new(),
        }
    }
}

/// Manages a shared pooled default `reqwest::Client` plus a bounded LRU cache of custom clients.
#[derive(Debug)]
pub struct HttpClientManager {
    default_client: Client,
    custom_clients: RwLock<Vec<(ClientProfile, Client)>>,
}

impl HttpClientManager {
    pub fn new() -> AppResult<Self> {
        let default_client = build_client(&ClientProfile::default(), &[])?;
        Ok(Self {
            default_client,
            custom_clients: RwLock::new(Vec::with_capacity(MAX_CACHED_CUSTOM_CLIENTS)),
        })
    }

    /// Clears all cached custom clients (called when Proxy Profiles or Custom CA certs change).
    pub fn invalidate_cache(&self) {
        if let Ok(mut guard) = self.custom_clients.write() {
            guard.clear();
        }
    }

    /// Returns a pooled `reqwest::Client` matching `profile` & `ca_pems`, creating and caching one if needed.
    pub fn get_client(&self, profile: &ClientProfile, ca_pems: &[String]) -> AppResult<Client> {
        if profile == &ClientProfile::default() && ca_pems.is_empty() {
            return Ok(self.default_client.clone());
        }

        // Fast path: check read lock first
        {
            let guard = self
                .custom_clients
                .read()
                .map_err(|_| AppError::Internal("Client cache lock poisoned".to_string()))?;
            if let Some((_, existing)) = guard.iter().find(|(p, _)| p == profile) {
                return Ok(existing.clone());
            }
        }

        let built = build_client(profile, ca_pems)?;

        let mut guard = self
            .custom_clients
            .write()
            .map_err(|_| AppError::Internal("Client cache lock poisoned".to_string()))?;

        if let Some((_, existing)) = guard.iter().find(|(p, _)| p == profile) {
            return Ok(existing.clone());
        }

        if guard.len() >= MAX_CACHED_CUSTOM_CLIENTS {
            guard.remove(0);
        }
        guard.push((profile.clone(), built.clone()));

        Ok(built)
    }

    pub fn custom_cache_len(&self) -> usize {
        self.custom_clients.read().map(|g| g.len()).unwrap_or(0)
    }
}

fn build_client(profile: &ClientProfile, ca_pems: &[String]) -> AppResult<Client> {
    let mut builder = Client::builder()
        .redirect(Policy::none())
        .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
        .pool_idle_timeout(Duration::from_secs(POOL_IDLE_TIMEOUT_SECS))
        .tcp_keepalive(Duration::from_secs(TCP_KEEPALIVE_SECS))
        .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
        .tls_danger_accept_invalid_certs(!profile.verify_tls);

    // Merge user-imported Custom CA certificates with the OS root store (never disables OS roots)
    if !ca_pems.is_empty() {
        let certs = build_reqwest_certs(ca_pems)?;
        builder = builder.tls_certs_merge(certs);
    }

    if let Some(ref proxy_cfg) = profile.proxy {
        let raw = proxy_cfg.url.trim();
        if !raw.is_empty() {
            let mut proxy = Proxy::all(raw).map_err(|e| {
                AppError::Validation(format!("Invalid proxy URL '{raw}': {e}"))
            })?;
            if let Some(ref username) = proxy_cfg.username {
                let password = proxy_cfg.password.as_deref().unwrap_or("");
                proxy = proxy.basic_auth(username, password);
            }
            if let Some(ref bypass) = proxy_cfg.no_proxy
                && !bypass.trim().is_empty()
            {
                proxy = proxy.no_proxy(NoProxy::from_string(bypass));
            }
            builder = builder.proxy(proxy);
        }
    }

    builder
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to build HTTP client: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::tls_config::tests::SAMPLE_TEST_CA_PEM;

    #[test]
    fn reuses_default_bounds_custom_cache_and_merges_custom_ca_and_socks5() {
        let mgr = HttpClientManager::new().expect("manager init");
        let _c1 = mgr.get_client(&ClientProfile::default(), &[]).expect("default");
        assert_eq!(mgr.custom_cache_len(), 0);

        let insecure = ClientProfile {
            verify_tls: false,
            proxy: None,
            ca_fingerprint: String::new(),
        };
        let _c2 = mgr.get_client(&insecure, &[]).expect("insecure profile");
        let _c3 = mgr.get_client(&insecure, &[]).expect("cached insecure profile");
        assert_eq!(mgr.custom_cache_len(), 1);

        // Custom CA + SOCKS5h proxy with basic auth and no_proxy builds cleanly
        let corp = ClientProfile {
            verify_tls: true,
            proxy: Some(ResolvedProxyConfig {
                url: "socks5h://127.0.0.1:1080".to_string(),
                username: Some("corp".to_string()),
                password: Some("secret".to_string()),
                no_proxy: Some("localhost,127.0.0.1".to_string()),
            }),
            ca_fingerprint: "TEST_FP".to_string(),
        };
        let _c4 = mgr
            .get_client(&corp, &[SAMPLE_TEST_CA_PEM.to_string()])
            .expect("custom ca + socks5 client");
        assert_eq!(mgr.custom_cache_len(), 2);

        mgr.invalidate_cache();
        assert_eq!(mgr.custom_cache_len(), 0);

        // Exceeding MAX_CACHED_CUSTOM_CLIENTS must evict oldest entries
        for port in 8000..8012 {
            let prof = ClientProfile {
                verify_tls: true,
                proxy: Some(ResolvedProxyConfig::from_custom_url(&format!(
                    "http://127.0.0.1:{port}"
                ))),
                ca_fingerprint: String::new(),
            };
            let _ = mgr.get_client(&prof, &[]).expect("proxy profile");
        }
        assert_eq!(mgr.custom_cache_len(), MAX_CACHED_CUSTOM_CLIENTS);
    }
}
