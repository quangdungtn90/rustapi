use std::path::Path;
use std::sync::Arc;

use chrono::Utc;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::http::{AuthConfig, KeyValueItem};
use crate::models::network::{
    CaCertificateSummary, ProxyProfile, ProxyScheme, ResolvedProxyConfig, SaveProxyProfileInput,
    SaveWsPresetInput, WsPreset,
};
use crate::security::secret_store::{
    SecretStore, build_proxy_secret_ref, delete_secret_async, get_secret_async, set_secret_async,
};
use crate::security::tls_config::{MAX_CA_CERT_FILE_BYTES, parse_and_validate_pem_bundle};

#[derive(Debug, FromRow)]
struct ProxyProfileRow {
    id: String,
    name: String,
    scheme: String,
    host: String,
    port: i64,
    username: String,
    has_password: i64,
    secret_ref: Option<String>,
    no_proxy: String,
    is_default: i64,
    enabled: i64,
    created_at: String,
    updated_at: String,
}

impl ProxyProfileRow {
    fn into_dto(self) -> ProxyProfile {
        ProxyProfile {
            id: self.id,
            name: self.name,
            scheme: ProxyScheme::parse_scheme(&self.scheme).unwrap_or(ProxyScheme::Http),
            host: self.host,
            port: u16::try_from(self.port).unwrap_or(8080),
            username: self.username,
            has_password: self.has_password != 0,
            no_proxy: self.no_proxy,
            is_default: self.is_default != 0,
            enabled: self.enabled != 0,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct CaCertRow {
    id: String,
    name: String,
    fingerprint_sha256: String,
    cert_count: i64,
    enabled: i64,
    created_at: String,
    updated_at: String,
}

impl CaCertRow {
    fn into_summary(self) -> CaCertificateSummary {
        CaCertificateSummary {
            id: self.id,
            name: self.name,
            fingerprint_sha256: self.fingerprint_sha256,
            cert_count: u32::try_from(self.cert_count).unwrap_or(1),
            enabled: self.enabled != 0,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct WsPresetRow {
    id: String,
    name: String,
    url: String,
    headers_json: String,
    query_params_json: String,
    auth_config_json: String,
    subprotocols_json: String,
    verify_tls: i64,
    created_at: String,
    updated_at: String,
}

impl WsPresetRow {
    fn into_dto(self) -> WsPreset {
        let headers: Vec<KeyValueItem> =
            serde_json::from_str(&self.headers_json).unwrap_or_default();
        let query_params: Vec<KeyValueItem> =
            serde_json::from_str(&self.query_params_json).unwrap_or_default();
        let auth: AuthConfig =
            serde_json::from_str(&self.auth_config_json).unwrap_or(AuthConfig::None);
        let subprotocols: Vec<String> =
            serde_json::from_str(&self.subprotocols_json).unwrap_or_default();

        WsPreset {
            id: self.id,
            name: self.name,
            url: self.url,
            query_params,
            headers,
            auth,
            subprotocols,
            verify_tls: self.verify_tls != 0,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

// ---------------------------------------------------------------------------
// Proxy Profiles CRUD & Secret Resolution
// ---------------------------------------------------------------------------

pub async fn list_proxy_profiles(pool: &SqlitePool) -> AppResult<Vec<ProxyProfile>> {
    let rows: Vec<ProxyProfileRow> = sqlx::query_as(
        "SELECT id, name, scheme, host, port, username, has_password, secret_ref, no_proxy,
                is_default, enabled, created_at, updated_at
         FROM proxy_profiles
         ORDER BY is_default DESC, name COLLATE NOCASE ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(ProxyProfileRow::into_dto).collect())
}

pub async fn save_proxy_profile(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    input: &SaveProxyProfileInput,
) -> AppResult<ProxyProfile> {
    input.validate()?;

    let name = input.name.trim().to_string();
    let host = input.host.trim().to_string();
    let username = input.username.trim().to_string();
    let no_proxy = input.no_proxy.trim().to_string();
    let now = Utc::now().to_rfc3339();

    let existing: Option<ProxyProfileRow> = if let Some(ref id) = input.id
        && !id.trim().is_empty()
    {
        sqlx::query_as(
            "SELECT id, name, scheme, host, port, username, has_password, secret_ref, no_proxy,
                    is_default, enabled, created_at, updated_at
             FROM proxy_profiles
             WHERE id = ?",
        )
        .bind(id.trim())
        .fetch_optional(pool)
        .await?
    } else {
        None
    };

    let id = existing
        .as_ref()
        .map(|row| row.id.clone())
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let created_at = existing
        .as_ref()
        .map(|row| row.created_at.clone())
        .unwrap_or_else(|| now.clone());

    let candidate_secret_ref = build_proxy_secret_ref(&id);
    let (has_password, secret_ref) = if input.clear_password {
        delete_secret_async(Arc::clone(secrets), candidate_secret_ref).await?;
        (false, None)
    } else if let Some(ref pw) = input.password {
        if pw.is_empty() {
            // Preserve existing secret when password field is left untouched on edit
            let had = existing.as_ref().is_some_and(|e| e.has_password != 0);
            let existing_ref = existing.as_ref().and_then(|e| e.secret_ref.clone());
            (had, existing_ref)
        } else {
            set_secret_async(
                Arc::clone(secrets),
                candidate_secret_ref.clone(),
                pw.clone(),
            )
            .await?;
            (true, Some(candidate_secret_ref))
        }
    } else {
        let had = existing.as_ref().is_some_and(|e| e.has_password != 0);
        let existing_ref = existing.as_ref().and_then(|e| e.secret_ref.clone());
        (had, existing_ref)
    };

    let is_default_flag = input.is_default && input.enabled;

    let mut tx = begin_write_tx(pool).await?;

    if is_default_flag {
        sqlx::query("UPDATE proxy_profiles SET is_default = 0 WHERE is_default = 1 AND id != ?")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }

    let write_res = if existing.is_some() {
        sqlx::query(
            "UPDATE proxy_profiles
             SET name = ?, scheme = ?, host = ?, port = ?, username = ?,
                 has_password = ?, secret_ref = ?, no_proxy = ?,
                 is_default = ?, enabled = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(&name)
        .bind(input.scheme.as_str())
        .bind(&host)
        .bind(i64::from(input.port))
        .bind(&username)
        .bind(i64::from(has_password))
        .bind(&secret_ref)
        .bind(&no_proxy)
        .bind(i64::from(is_default_flag))
        .bind(i64::from(input.enabled))
        .bind(&now)
        .bind(&id)
        .execute(&mut *tx)
        .await
    } else {
        sqlx::query(
            "INSERT INTO proxy_profiles
                (id, name, scheme, host, port, username, has_password, secret_ref, no_proxy,
                 is_default, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(input.scheme.as_str())
        .bind(&host)
        .bind(i64::from(input.port))
        .bind(&username)
        .bind(i64::from(has_password))
        .bind(&secret_ref)
        .bind(&no_proxy)
        .bind(i64::from(is_default_flag))
        .bind(i64::from(input.enabled))
        .bind(&created_at)
        .bind(&now)
        .execute(&mut *tx)
        .await
    };

    if let Err(err) = write_res {
        let msg = err.to_string();
        if msg.contains("UNIQUE constraint failed") {
            return Err(AppError::Validation(format!(
                "A proxy profile named '{name}' already exists"
            )));
        }
        return Err(err.into());
    }

    tx.commit().await?;

    Ok(ProxyProfile {
        id,
        name,
        scheme: input.scheme,
        host,
        port: input.port,
        username,
        has_password,
        no_proxy,
        is_default: is_default_flag,
        enabled: input.enabled,
        created_at,
        updated_at: now,
    })
}

pub async fn set_default_proxy_profile(pool: &SqlitePool, id: Option<&str>) -> AppResult<()> {
    let mut tx = begin_write_tx(pool).await?;
    sqlx::query("UPDATE proxy_profiles SET is_default = 0 WHERE is_default = 1")
        .execute(&mut *tx)
        .await?;

    if let Some(target_id) = id.map(str::trim).filter(|s| !s.is_empty()) {
        let res = sqlx::query(
            "UPDATE proxy_profiles SET is_default = 1, enabled = 1, updated_at = ? WHERE id = ?",
        )
        .bind(Utc::now().to_rfc3339())
        .bind(target_id)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "Proxy profile '{target_id}' not found"
            )));
        }
    }

    tx.commit().await?;
    Ok(())
}

pub async fn delete_proxy_profile(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    id: &str,
) -> AppResult<bool> {
    let trimmed = id.trim();
    let existing: Option<(Option<String>,)> =
        sqlx::query_as("SELECT secret_ref FROM proxy_profiles WHERE id = ?")
            .bind(trimmed)
            .fetch_optional(pool)
            .await?;

    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query("DELETE FROM proxy_profiles WHERE id = ?")
        .bind(trimmed)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    if let Some((Some(secret_ref),)) = existing {
        let _ = delete_secret_async(Arc::clone(secrets), secret_ref).await;
    }

    Ok(res.rows_affected() > 0)
}

async fn resolve_row_to_proxy(
    row: ProxyProfileRow,
    secrets: &Arc<dyn SecretStore>,
) -> AppResult<ResolvedProxyConfig> {
    let scheme = ProxyScheme::parse_scheme(&row.scheme).unwrap_or(ProxyScheme::Http);
    let url = format!("{}://{}:{}", scheme.as_str(), row.host, row.port);

    let username = if row.username.trim().is_empty() {
        None
    } else {
        Some(row.username)
    };

    let password = if row.has_password != 0
        && let Some(secret_ref) = row.secret_ref
    {
        get_secret_async(Arc::clone(secrets), secret_ref).await?
    } else {
        None
    };

    let no_proxy = if row.no_proxy.trim().is_empty() {
        None
    } else {
        Some(row.no_proxy)
    };

    Ok(ResolvedProxyConfig {
        url,
        username,
        password,
        no_proxy,
    })
}

pub async fn resolve_proxy_profile(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    id: &str,
) -> AppResult<Option<ResolvedProxyConfig>> {
    let row: Option<ProxyProfileRow> = sqlx::query_as(
        "SELECT id, name, scheme, host, port, username, has_password, secret_ref, no_proxy,
                is_default, enabled, created_at, updated_at
         FROM proxy_profiles
         WHERE id = ? AND enabled = 1",
    )
    .bind(id.trim())
    .fetch_optional(pool)
    .await?;

    match row {
        Some(r) => Ok(Some(resolve_row_to_proxy(r, secrets).await?)),
        None => Ok(None),
    }
}

pub async fn resolve_default_proxy_profile(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
) -> AppResult<Option<ResolvedProxyConfig>> {
    let row: Option<ProxyProfileRow> = sqlx::query_as(
        "SELECT id, name, scheme, host, port, username, has_password, secret_ref, no_proxy,
                is_default, enabled, created_at, updated_at
         FROM proxy_profiles
         WHERE is_default = 1 AND enabled = 1
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    match row {
        Some(r) => Ok(Some(resolve_row_to_proxy(r, secrets).await?)),
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Custom CA Certificates CRUD
// ---------------------------------------------------------------------------

pub async fn list_ca_certificates(pool: &SqlitePool) -> AppResult<Vec<CaCertificateSummary>> {
    let rows: Vec<CaCertRow> = sqlx::query_as(
        "SELECT id, name, fingerprint_sha256, cert_count, enabled, created_at, updated_at
         FROM ca_certificates
         ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(CaCertRow::into_summary).collect())
}

pub async fn import_ca_certificate_from_file(
    pool: &SqlitePool,
    file_path: &Path,
    custom_name: Option<&str>,
) -> AppResult<CaCertificateSummary> {
    let meta = tokio::fs::metadata(file_path).await.map_err(|e| {
        AppError::Io(format!(
            "Failed to access CA certificate file '{}': {e}",
            file_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(AppError::Validation(format!(
            "Selected path is not a file: '{}'",
            file_path.display()
        )));
    }
    if meta.len() > MAX_CA_CERT_FILE_BYTES {
        return Err(AppError::Validation(format!(
            "CA certificate file exceeds maximum size limit of {} KiB",
            MAX_CA_CERT_FILE_BYTES / 1024
        )));
    }

    let raw_pem = tokio::fs::read_to_string(file_path).await.map_err(|e| {
        AppError::Validation(format!(
            "CA certificate file must be UTF-8 PEM text (.pem, .crt, .cer): {e}"
        ))
    })?;

    let default_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Custom CA");
    let display_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name);

    import_ca_certificate_pem(pool, display_name, &raw_pem).await
}

pub async fn import_ca_certificate_pem(
    pool: &SqlitePool,
    name: &str,
    raw_pem: &str,
) -> AppResult<CaCertificateSummary> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(AppError::Validation(
            "CA certificate name cannot be empty".to_string(),
        ));
    }

    let parsed = parse_and_validate_pem_bundle(raw_pem)?;
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query(
        "INSERT INTO ca_certificates
            (id, name, pem_content, fingerprint_sha256, cert_count, enabled, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
    )
    .bind(&id)
    .bind(trimmed_name)
    .bind(&parsed.canonical_pem)
    .bind(&parsed.fingerprint_sha256)
    .bind(i64::from(parsed.cert_count))
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await;

    if let Err(err) = res {
        if err.to_string().contains("UNIQUE constraint failed") {
            return Err(AppError::Validation(
                "This CA certificate (matching SHA-256 fingerprint) is already imported"
                    .to_string(),
            ));
        }
        return Err(err.into());
    }
    tx.commit().await?;

    Ok(CaCertificateSummary {
        id,
        name: trimmed_name.to_string(),
        fingerprint_sha256: parsed.fingerprint_sha256,
        cert_count: parsed.cert_count,
        enabled: true,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub async fn toggle_ca_certificate(
    pool: &SqlitePool,
    id: &str,
    enabled: bool,
) -> AppResult<CaCertificateSummary> {
    let trimmed = id.trim();
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query(
        "UPDATE ca_certificates SET enabled = ?, updated_at = ? WHERE id = ?",
    )
    .bind(i64::from(enabled))
    .bind(&now)
    .bind(trimmed)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "CA certificate '{trimmed}' not found"
        )));
    }
    tx.commit().await?;

    let row: CaCertRow = sqlx::query_as(
        "SELECT id, name, fingerprint_sha256, cert_count, enabled, created_at, updated_at
         FROM ca_certificates
         WHERE id = ?",
    )
    .bind(trimmed)
    .fetch_one(pool)
    .await?;

    Ok(row.into_summary())
}

pub async fn delete_ca_certificate(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query("DELETE FROM ca_certificates WHERE id = ?")
        .bind(id.trim())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}

/// Loads all enabled Custom CA PEM bundles and computes a deterministic composite fingerprint
/// for `HttpClientManager` pool keying.
pub async fn load_enabled_ca_bundles(pool: &SqlitePool) -> AppResult<(Vec<String>, String)> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT pem_content, fingerprint_sha256
         FROM ca_certificates
         WHERE enabled = 1
         ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    if rows.is_empty() {
        return Ok((Vec::new(), String::new()));
    }

    let mut pems = Vec::with_capacity(rows.len());
    let mut fps = Vec::with_capacity(rows.len());
    for (pem, fp) in rows {
        pems.push(pem);
        fps.push(fp);
    }

    Ok((pems, fps.join("|")))
}

// ---------------------------------------------------------------------------
// Saved WebSocket Presets CRUD
// ---------------------------------------------------------------------------

pub async fn list_ws_presets(pool: &SqlitePool) -> AppResult<Vec<WsPreset>> {
    let rows: Vec<WsPresetRow> = sqlx::query_as(
        "SELECT id, name, url, headers_json, query_params_json, auth_config_json,
                subprotocols_json, verify_tls, created_at, updated_at
         FROM ws_presets
         ORDER BY updated_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(WsPresetRow::into_dto).collect())
}

pub async fn save_ws_preset(pool: &SqlitePool, input: &SaveWsPresetInput) -> AppResult<WsPreset> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation(
            "WebSocket preset name cannot be empty".to_string(),
        ));
    }
    let url = input.url.trim();
    if url.is_empty() {
        return Err(AppError::Validation(
            "WebSocket preset URL cannot be empty".to_string(),
        ));
    }

    let headers_json = serde_json::to_string(&input.headers).unwrap_or_else(|_| "[]".to_string());
    let query_params_json =
        serde_json::to_string(&input.query_params).unwrap_or_else(|_| "[]".to_string());
    let auth_type = input.auth.auth_type_str().to_string();
    let auth_config_json = serde_json::to_string(&input.auth).unwrap_or_else(|_| "{}".to_string());
    let subprotocols_json =
        serde_json::to_string(&input.subprotocols).unwrap_or_else(|_| "[]".to_string());
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;

    let existing_created: Option<String> = if let Some(ref id) = input.id
        && !id.trim().is_empty()
    {
        sqlx::query_scalar("SELECT created_at FROM ws_presets WHERE id = ?")
            .bind(id.trim())
            .fetch_optional(&mut *tx)
            .await?
    } else {
        None
    };

    let (id, created_at) = if let Some(created) = existing_created {
        let existing_id = input.id.as_deref().unwrap_or("").trim().to_string();
        sqlx::query(
            "UPDATE ws_presets
             SET name = ?, url = ?, headers_json = ?, query_params_json = ?,
                 auth_type = ?, auth_config_json = ?, subprotocols_json = ?,
                 verify_tls = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(name)
        .bind(url)
        .bind(&headers_json)
        .bind(&query_params_json)
        .bind(&auth_type)
        .bind(&auth_config_json)
        .bind(&subprotocols_json)
        .bind(i64::from(input.verify_tls))
        .bind(&now)
        .bind(&existing_id)
        .execute(&mut *tx)
        .await?;
        (existing_id, created)
    } else {
        let new_id = Uuid::now_v7().to_string();
        sqlx::query(
            "INSERT INTO ws_presets
                (id, name, url, headers_json, query_params_json, auth_type, auth_config_json,
                 subprotocols_json, verify_tls, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&new_id)
        .bind(name)
        .bind(url)
        .bind(&headers_json)
        .bind(&query_params_json)
        .bind(&auth_type)
        .bind(&auth_config_json)
        .bind(&subprotocols_json)
        .bind(i64::from(input.verify_tls))
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        (new_id, now.clone())
    };

    tx.commit().await?;

    Ok(WsPreset {
        id,
        name: name.to_string(),
        url: url.to_string(),
        query_params: input.query_params.clone(),
        headers: input.headers.clone(),
        auth: input.auth.clone(),
        subprotocols: input.subprotocols.clone(),
        verify_tls: input.verify_tls,
        created_at,
        updated_at: now,
    })
}

pub async fn delete_ws_preset(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    let mut tx = begin_write_tx(pool).await?;
    let res = sqlx::query("DELETE FROM ws_presets WHERE id = ?")
        .bind(id.trim())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::security::secret_store::MemorySecretStore;
    use crate::security::tls_config::tests::SAMPLE_TEST_CA_PEM;

    #[tokio::test]
    async fn manages_proxy_profiles_with_credentials_only_in_secret_store() {
        let pool = init_in_memory_pool().await.expect("pool");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());

        let saved = save_proxy_profile(
            &pool,
            &secrets,
            &SaveProxyProfileInput {
                id: None,
                name: "Corp Proxy".to_string(),
                scheme: ProxyScheme::Http,
                host: "proxy.corp.local".to_string(),
                port: 8080,
                username: "alice".to_string(),
                password: Some("ultra-proxy-pass".to_string()),
                clear_password: false,
                no_proxy: "localhost,127.0.0.1".to_string(),
                is_default: true,
                enabled: true,
            },
        )
        .await
        .expect("save proxy");

        assert!(saved.has_password);
        assert!(saved.is_default);

        // Verify password NEVER entered SQLite
        let dump: String = sqlx::query_scalar(
            "SELECT name || host || username || COALESCE(secret_ref, '') FROM proxy_profiles WHERE id = ?",
        )
        .bind(&saved.id)
        .fetch_one(&pool)
        .await
        .expect("query row");
        assert!(!dump.contains("ultra-proxy-pass"));

        // Verify resolved proxy pulls secret from Credential Manager and masks Debug
        let resolved = resolve_default_proxy_profile(&pool, &secrets)
            .await
            .expect("resolve")
            .expect("some default");
        assert_eq!(resolved.url, "http://proxy.corp.local:8080");
        assert_eq!(resolved.username.as_deref(), Some("alice"));
        assert_eq!(resolved.password.as_deref(), Some("ultra-proxy-pass"));
        assert!(!format!("{resolved:?}").contains("ultra-proxy-pass"));
        assert!(format!("{resolved:?}").contains("[REDACTED]"));

        // Editing without supplying password keeps existing secret intact
        let edited = save_proxy_profile(
            &pool,
            &secrets,
            &SaveProxyProfileInput {
                id: Some(saved.id.clone()),
                name: "Corp Proxy".to_string(),
                scheme: ProxyScheme::Socks5h,
                host: "proxy.corp.local".to_string(),
                port: 1080,
                username: "alice".to_string(),
                password: None,
                clear_password: false,
                no_proxy: "localhost".to_string(),
                is_default: true,
                enabled: true,
            },
        )
        .await
        .expect("edit proxy");
        assert!(edited.has_password);
        let resolved2 = resolve_proxy_profile(&pool, &secrets, &saved.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved2.url, "socks5h://proxy.corp.local:1080");
        assert_eq!(resolved2.password.as_deref(), Some("ultra-proxy-pass"));

        // Deleting proxy removes secret from Credential Manager too
        let secret_key = build_proxy_secret_ref(&saved.id);
        assert!(delete_proxy_profile(&pool, &secrets, &saved.id).await.unwrap());
        assert_eq!(secrets.get_secret(&secret_key).unwrap(), None);
    }

    #[tokio::test]
    async fn imports_toggles_and_deletes_ca_certificates_preventing_duplicates() {
        let pool = init_in_memory_pool().await.expect("pool");
        let imported = import_ca_certificate_pem(&pool, "Internal Root CA", SAMPLE_TEST_CA_PEM)
            .await
            .expect("import ca");
        assert!(imported.enabled);
        assert_eq!(imported.cert_count, 1);

        // Duplicate fingerprint is rejected cleanly
        let dup_err = import_ca_certificate_pem(&pool, "Dup CA", SAMPLE_TEST_CA_PEM)
            .await
            .unwrap_err();
        assert_eq!(dup_err.code(), "VALIDATION_ERROR");

        let (pems, fp) = load_enabled_ca_bundles(&pool).await.expect("load enabled");
        assert_eq!(pems.len(), 1);
        assert!(!fp.is_empty());

        let disabled = toggle_ca_certificate(&pool, &imported.id, false)
            .await
            .expect("disable");
        assert!(!disabled.enabled);

        let (pems_after, fp_after) = load_enabled_ca_bundles(&pool).await.expect("load empty");
        assert!(pems_after.is_empty());
        assert!(fp_after.is_empty());

        assert!(delete_ca_certificate(&pool, &imported.id).await.unwrap());
        assert!(list_ca_certificates(&pool).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn saves_lists_and_deletes_ws_presets() {
        let pool = init_in_memory_pool().await.expect("pool");
        let preset = save_ws_preset(
            &pool,
            &SaveWsPresetInput {
                id: None,
                name: "Local Echo".to_string(),
                url: "ws://127.0.0.1:9001/ws".to_string(),
                query_params: vec![],
                headers: vec![],
                auth: AuthConfig::None,
                subprotocols: vec!["json".to_string()],
                verify_tls: true,
            },
        )
        .await
        .expect("save preset");

        let all = list_ws_presets(&pool).await.expect("list");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "Local Echo");
        assert_eq!(all[0].subprotocols, vec!["json".to_string()]);

        assert!(delete_ws_preset(&pool, &preset.id).await.unwrap());
        assert!(list_ws_presets(&pool).await.unwrap().is_empty());
    }
}
