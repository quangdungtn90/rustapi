use chrono::Utc;
use sqlx::SqlitePool;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::settings::AppSettings;

const APP_SETTINGS_KEY: &str = "app_settings";
const WORKSPACE_SESSION_KEY: &str = "workspace_session_v1";
const MAX_WORKSPACE_SESSION_BYTES: usize = 2 * 1024 * 1024; // 2 MiB safety cap

/// Loads `AppSettings` from SQLite, falling back cleanly to defaults for missing keys or fields.
pub async fn get_settings(pool: &SqlitePool) -> AppResult<AppSettings> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value_json FROM app_settings WHERE key = ?")
            .bind(APP_SETTINGS_KEY)
            .fetch_optional(pool)
            .await?;

    match row {
        Some((json,)) => {
            let parsed: AppSettings = serde_json::from_str(&json).map_err(|e| {
                AppError::Database(format!("Failed to deserialize app_settings: {e}"))
            })?;
            Ok(parsed)
        }
        None => Ok(AppSettings::default()),
    }
}

/// Validates and atomically persists `AppSettings` inside a SQLite transaction.
pub async fn save_settings(pool: &SqlitePool, settings: &AppSettings) -> AppResult<AppSettings> {
    settings.validate()?;

    let serialized = serde_json::to_string(settings)
        .map_err(|e| AppError::Internal(format!("Failed to serialize app_settings: {e}")))?;
    let now = Utc::now().to_rfc3339();

    let mut tx = begin_write_tx(pool).await?;
    sqlx::query(
        "INSERT INTO app_settings (key, value_json, updated_at)
         VALUES (?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET
             value_json = excluded.value_json,
             updated_at = excluded.updated_at",
    )
    .bind(APP_SETTINGS_KEY)
    .bind(&serialized)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(settings.clone())
}

/// Reads an arbitrary JSON setting value by key (e.g., auxiliary UI pane ratios).
pub async fn get_raw_setting(pool: &SqlitePool, key: &str) -> AppResult<Option<String>> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value_json FROM app_settings WHERE key = ?")
            .bind(key)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(v,)| v))
}

/// Upserts an arbitrary JSON setting value by key inside a `BEGIN IMMEDIATE` write transaction.
pub async fn set_raw_setting(pool: &SqlitePool, key: &str, value_json: &str) -> AppResult<()> {
    if key.trim().is_empty() {
        return Err(AppError::Validation("Setting key cannot be empty".to_string()));
    }
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;
    sqlx::query(
        "INSERT INTO app_settings (key, value_json, updated_at)
         VALUES (?, ?, ?)
         ON CONFLICT(key) DO UPDATE SET
             value_json = excluded.value_json,
             updated_at = excluded.updated_at",
    )
    .bind(key)
    .bind(value_json)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Loads the last persisted HTTP workspace tab session JSON (if any).
pub async fn get_workspace_session(pool: &SqlitePool) -> AppResult<Option<String>> {
    get_raw_setting(pool, WORKSPACE_SESSION_KEY).await
}

/// Persists the HTTP workspace tab session JSON (bounded to 2 MiB) atomically.
pub async fn save_workspace_session(pool: &SqlitePool, session_json: &str) -> AppResult<()> {
    if session_json.len() > MAX_WORKSPACE_SESSION_BYTES {
        return Err(AppError::Validation(format!(
            "Workspace session payload exceeds maximum size ({MAX_WORKSPACE_SESSION_BYTES} bytes)"
        )));
    }
    serde_json::from_str::<serde_json::Value>(session_json)
        .map_err(|e| AppError::Validation(format!("Invalid workspace session JSON: {e}")))?;
    set_raw_setting(pool, WORKSPACE_SESSION_KEY, session_json).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::models::settings::{SplitOrientation, ThemeMode};

    #[tokio::test]
    async fn returns_defaults_when_table_is_empty() {
        let pool = init_in_memory_pool().await.expect("pool init");
        let settings = get_settings(&pool).await.expect("get_settings");
        assert_eq!(settings, AppSettings::default());
        assert!(settings.verify_tls);
        assert!(settings.warn_insecure_http);
    }

    #[tokio::test]
    async fn saves_and_reloads_settings_roundtrip() {
        let pool = init_in_memory_pool().await.expect("pool init");
        let updated = AppSettings {
            theme: ThemeMode::Light,
            split_orientation: SplitOrientation::Horizontal,
            sidebar_width: 300,
            default_timeout_ms: 15_000,
            max_redirects: 5,
            verify_tls: true,
            max_preview_bytes: 1024 * 1024,
            max_history_items: 250,
            warn_insecure_http: true,
            auto_save_requests: false,
        };

        save_settings(&pool, &updated).await.expect("save_settings");
        let loaded = get_settings(&pool).await.expect("get_settings");
        assert_eq!(loaded, updated);
    }

    #[tokio::test]
    async fn saves_and_reloads_workspace_session_roundtrip() {
        let pool = init_in_memory_pool().await.expect("pool init");
        assert_eq!(
            get_workspace_session(&pool).await.expect("empty session"),
            None
        );

        let payload = r#"{"version":1,"activeTabId":"tab-1","tabs":[{"id":"tab-1","method":"GET","url":"https://example.com"}]}"#;
        save_workspace_session(&pool, payload)
            .await
            .expect("save session");
        let loaded = get_workspace_session(&pool)
            .await
            .expect("reload session");
        assert_eq!(loaded.as_deref(), Some(payload));

        // Reject invalid JSON
        assert!(save_workspace_session(&pool, "{bad json").await.is_err());
    }

    #[tokio::test]
    async fn rejects_invalid_setting_bounds() {
        let pool = init_in_memory_pool().await.expect("pool init");
        let bad = AppSettings {
            default_timeout_ms: 10, // below MIN_TIMEOUT_MS
            ..AppSettings::default()
        };

        let err = save_settings(&pool, &bad).await.unwrap_err();
        assert_eq!(err.code(), "VALIDATION_ERROR");
    }

    #[tokio::test]
    async fn handles_partial_legacy_json_using_serde_defaults() {
        let pool = init_in_memory_pool().await.expect("pool init");
        set_raw_setting(&pool, APP_SETTINGS_KEY, r#"{"theme":"light"}"#)
            .await
            .expect("seed partial json");

        let loaded = get_settings(&pool).await.expect("get_settings");
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.default_timeout_ms, AppSettings::default().default_timeout_ms);
        assert!(loaded.verify_tls);
    }
}
