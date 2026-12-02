use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::Utc;
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::error::{AppError, AppResult};
use crate::models::environment::{
    EnvironmentDetail, EnvironmentSummary, EnvironmentVariableDto, ResolvedEnvVar,
    UpsertVariableInput,
};
use crate::security::secret_store::{
    SecretStore, build_secret_ref, delete_secret_async, get_secret_async, set_secret_async,
};

const MAX_ENV_NAME_LEN: usize = 120;
const MAX_VAR_KEY_LEN: usize = 128;

#[derive(Debug, FromRow)]
struct EnvironmentRow {
    id: String,
    name: String,
    is_active: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, FromRow)]
struct EnvironmentSummaryRow {
    id: String,
    name: String,
    is_active: i64,
    variable_count: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, FromRow)]
struct EnvironmentVariableRow {
    id: String,
    environment_id: String,
    key: String,
    value: String,
    is_secret: i64,
    secret_ref: Option<String>,
    enabled: i64,
    created_at: String,
}

fn validate_env_name(raw: &str) -> AppResult<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Environment name cannot be empty".to_string(),
        ));
    }
    if trimmed.chars().count() > MAX_ENV_NAME_LEN {
        return Err(AppError::Validation(format!(
            "Environment name cannot exceed {MAX_ENV_NAME_LEN} characters"
        )));
    }
    Ok(trimmed)
}

fn map_unique_env_error(err: sqlx::Error, name: &str) -> AppError {
    if let sqlx::Error::Database(ref db_err) = err
        && db_err.message().contains("UNIQUE")
    {
        return AppError::Validation(format!("An environment named '{name}' already exists"));
    }
    AppError::from(err)
}

pub async fn list_environments(pool: &SqlitePool) -> AppResult<Vec<EnvironmentSummary>> {
    let rows = sqlx::query_as::<_, EnvironmentSummaryRow>(
        "SELECT e.id, e.name, e.is_active, e.created_at, e.updated_at,
                COUNT(v.id) AS variable_count
         FROM environments e
         LEFT JOIN environment_variables v ON v.environment_id = e.id
         GROUP BY e.id
         ORDER BY e.created_at ASC, e.id ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| EnvironmentSummary {
            id: r.id,
            name: r.name,
            is_active: r.is_active != 0,
            variable_count: r.variable_count,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn get_environment_detail(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    id: &str,
) -> AppResult<EnvironmentDetail> {
    let env = sqlx::query_as::<_, EnvironmentRow>(
        "SELECT id, name, is_active, created_at, updated_at FROM environments WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Environment '{id}' not found")))?;

    let rows = sqlx::query_as::<_, EnvironmentVariableRow>(
        "SELECT id, environment_id, key, value, is_secret, secret_ref, enabled, created_at
         FROM environment_variables
         WHERE environment_id = ?
         ORDER BY created_at ASC, id ASC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let mut variables = Vec::with_capacity(rows.len());
    for row in rows {
        let is_secret = row.is_secret != 0;
        let has_secret = if is_secret {
            match row.secret_ref {
                Some(ref sref) => get_secret_async(Arc::clone(secrets), sref.clone())
                    .await
                    .ok()
                    .flatten()
                    .is_some_and(|v| !v.is_empty()),
                None => false,
            }
        } else {
            false
        };

        variables.push(EnvironmentVariableDto {
            id: row.id,
            environment_id: row.environment_id,
            key: row.key,
            // Never return secret plaintext in list/detail responses
            value: if is_secret { String::new() } else { row.value },
            is_secret,
            has_secret,
            enabled: row.enabled != 0,
        });
    }

    Ok(EnvironmentDetail {
        id: env.id,
        name: env.name,
        is_active: env.is_active != 0,
        variables,
        created_at: env.created_at,
        updated_at: env.updated_at,
    })
}

pub async fn create_environment(pool: &SqlitePool, name: &str) -> AppResult<EnvironmentDetail> {
    let trimmed = validate_env_name(name)?;
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO environments (id, name, is_active, created_at, updated_at)
         VALUES (?, ?, 0, ?, ?)",
    )
    .bind(&id)
    .bind(trimmed)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await
    .map_err(|e| map_unique_env_error(e, trimmed))?;

    Ok(EnvironmentDetail {
        id,
        name: trimmed.to_string(),
        is_active: false,
        variables: Vec::new(),
        created_at: now.clone(),
        updated_at: now,
    })
}

pub async fn rename_environment(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    id: &str,
    new_name: &str,
) -> AppResult<EnvironmentDetail> {
    let trimmed = validate_env_name(new_name)?;
    let now = Utc::now().to_rfc3339();

    let res = sqlx::query("UPDATE environments SET name = ?, updated_at = ? WHERE id = ?")
        .bind(trimmed)
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| map_unique_env_error(e, trimmed))?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Environment '{id}' not found")));
    }

    get_environment_detail(pool, secrets, id).await
}

pub async fn set_active_environment(
    pool: &SqlitePool,
    environment_id: Option<&str>,
) -> AppResult<Option<String>> {
    let now = Utc::now().to_rfc3339();
    let mut tx = begin_write_tx(pool).await?;

    sqlx::query("UPDATE environments SET is_active = 0 WHERE is_active = 1")
        .execute(&mut *tx)
        .await?;

    let active_id = if let Some(target_id) = environment_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let res = sqlx::query("UPDATE environments SET is_active = 1, updated_at = ? WHERE id = ?")
            .bind(&now)
            .bind(target_id)
            .execute(&mut *tx)
            .await?;

        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "Environment '{target_id}' not found"
            )));
        }
        Some(target_id.to_string())
    } else {
        None
    };

    tx.commit().await?;
    Ok(active_id)
}

pub async fn delete_environment(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    id: &str,
) -> AppResult<bool> {
    let secret_refs: Vec<String> = sqlx::query_scalar(
        "SELECT secret_ref FROM environment_variables
         WHERE environment_id = ? AND secret_ref IS NOT NULL",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    let res = sqlx::query("DELETE FROM environments WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;

    if res.rows_affected() == 0 {
        return Ok(false);
    }

    for sref in secret_refs {
        if let Err(err) = delete_secret_async(Arc::clone(secrets), sref.clone()).await {
            tracing::warn!(secret_ref = %sref, error = %err, "Failed to remove deleted environment secret from OS store");
        }
    }

    Ok(true)
}

/// Atomically replaces all variables for an environment while routing secret values strictly
/// through `SecretStore` (never writing secret plaintext to SQLite) and cleaning up orphaned credentials.
pub async fn save_environment_variables(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    environment_id: &str,
    incoming: &[UpsertVariableInput],
) -> AppResult<EnvironmentDetail> {
    // 1. Verify environment exists
    let exists: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM environments WHERE id = ?)")
        .bind(environment_id)
        .fetch_one(pool)
        .await?;
    if exists == 0 {
        return Err(AppError::NotFound(format!(
            "Environment '{environment_id}' not found"
        )));
    }

    // 2. Validate variable keys & deduplicate check
    let mut seen_keys: HashSet<String> = HashSet::new();
    for item in incoming {
        let key = item.key.trim();
        if key.is_empty() {
            return Err(AppError::Validation(
                "Variable key cannot be empty".to_string(),
            ));
        }
        if key.chars().count() > MAX_VAR_KEY_LEN {
            return Err(AppError::Validation(format!(
                "Variable key '{key}' exceeds {MAX_VAR_KEY_LEN} characters"
            )));
        }
        if !seen_keys.insert(key.to_string()) {
            return Err(AppError::Validation(format!(
                "Duplicate variable key '{key}' in environment"
            )));
        }
    }

    // 3. Load existing rows to preserve IDs/timestamps and track secret cleanup
    let existing_rows = sqlx::query_as::<_, EnvironmentVariableRow>(
        "SELECT id, environment_id, key, value, is_secret, secret_ref, enabled, created_at
         FROM environment_variables
         WHERE environment_id = ?",
    )
    .bind(environment_id)
    .fetch_all(pool)
    .await?;

    let existing_by_id: HashMap<String, EnvironmentVariableRow> = existing_rows
        .into_iter()
        .map(|row| (row.id.clone(), row))
        .collect();

    let now = Utc::now().to_rfc3339();
    let mut kept_ids: HashSet<String> = HashSet::new();
    let mut secrets_to_write: Vec<(String, String)> = Vec::new();
    let mut secrets_to_delete: Vec<String> = Vec::new();

    struct PreparedVarRow {
        id: String,
        key: String,
        db_value: String,
        is_secret: i64,
        secret_ref: Option<String>,
        enabled: i64,
        created_at: String,
    }

    let mut prepared_rows: Vec<PreparedVarRow> = Vec::with_capacity(incoming.len());

    for item in incoming {
        let matched_existing = item
            .id
            .as_deref()
            .and_then(|id| existing_by_id.get(id));

        let (var_id, created_at) = match matched_existing {
            Some(prev) => {
                kept_ids.insert(prev.id.clone());
                (prev.id.clone(), prev.created_at.clone())
            }
            None => (Uuid::now_v7().to_string(), now.clone()),
        };

        if item.is_secret {
            let sref = matched_existing
                .and_then(|p| p.secret_ref.clone())
                .unwrap_or_else(|| build_secret_ref(environment_id, &var_id));

            if let Some(ref next_val) = item.value {
                if next_val.is_empty() {
                    secrets_to_delete.push(sref.clone());
                } else {
                    secrets_to_write.push((sref.clone(), next_val.clone()));
                }
            } else if let Some(prev) = matched_existing
                && prev.is_secret == 0
                && !prev.value.is_empty()
            {
                // Variable toggled from public -> secret without explicitly retyping value:
                // migrate existing plaintext value into OS Credential Manager!
                secrets_to_write.push((sref.clone(), prev.value.clone()));
            }

            prepared_rows.push(PreparedVarRow {
                id: var_id,
                key: item.key.trim().to_string(),
                db_value: String::new(), // NEVER store secret plaintext in SQLite
                is_secret: 1,
                secret_ref: Some(sref),
                enabled: i64::from(item.enabled),
                created_at,
            });
        } else {
            // If previously secret, clean up old credential from OS store
            if let Some(prev) = matched_existing
                && let Some(ref old_ref) = prev.secret_ref
            {
                secrets_to_delete.push(old_ref.clone());
            }

            prepared_rows.push(PreparedVarRow {
                id: var_id,
                key: item.key.trim().to_string(),
                db_value: item.value.clone().unwrap_or_default(),
                is_secret: 0,
                secret_ref: None,
                enabled: i64::from(item.enabled),
                created_at,
            });
        }
    }

    // Any existing variable removed from the list must also delete its OS secret
    for (id, prev) in &existing_by_id {
        if !kept_ids.contains(id)
            && let Some(ref old_ref) = prev.secret_ref
        {
            secrets_to_delete.push(old_ref.clone());
        }
    }

    // 4. Write updated secrets to OS Credential Manager BEFORE committing SQLite rows
    for (sref, secret_val) in secrets_to_write {
        set_secret_async(Arc::clone(secrets), sref, secret_val).await?;
    }

    // 5. Atomically replace rows in SQLite (avoids UNIQUE(environment_id, key) swap collisions)
    let mut tx = begin_write_tx(pool).await?;
    sqlx::query("DELETE FROM environment_variables WHERE environment_id = ?")
        .bind(environment_id)
        .execute(&mut *tx)
        .await?;

    for row in &prepared_rows {
        sqlx::query(
            "INSERT INTO environment_variables (
                id, environment_id, key, value, is_secret, secret_ref, enabled, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&row.id)
        .bind(environment_id)
        .bind(&row.key)
        .bind(&row.db_value)
        .bind(row.is_secret)
        .bind(&row.secret_ref)
        .bind(row.enabled)
        .bind(&row.created_at)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE environments SET updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(environment_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    // 6. Best-effort cleanup of deleted secrets in OS store
    for sref in secrets_to_delete {
        if let Err(err) = delete_secret_async(Arc::clone(secrets), sref.clone()).await {
            tracing::warn!(secret_ref = %sref, error = %err, "Failed to delete stale secret from OS store");
        }
    }

    get_environment_detail(pool, secrets, environment_id).await
}

/// On-demand reveal of a single secret variable value from OS Credential Manager.
pub async fn reveal_secret_value(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    variable_id: &str,
) -> AppResult<String> {
    let row = sqlx::query_as::<_, EnvironmentVariableRow>(
        "SELECT id, environment_id, key, value, is_secret, secret_ref, enabled, created_at
         FROM environment_variables
         WHERE id = ?",
    )
    .bind(variable_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Environment variable '{variable_id}' not found")))?;

    if row.is_secret == 0 {
        return Ok(row.value);
    }

    let Some(secret_ref) = row.secret_ref else {
        return Ok(String::new());
    };

    Ok(get_secret_async(Arc::clone(secrets), secret_ref)
        .await?
        .unwrap_or_default())
}

/// Loads all enabled variables for the currently active environment (if any), resolving
/// secret entries directly from OS Credential Manager in RAM.
pub async fn load_active_resolved_variables(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
) -> AppResult<Vec<ResolvedEnvVar>> {
    let active_env_id: Option<String> =
        sqlx::query_scalar("SELECT id FROM environments WHERE is_active = 1 LIMIT 1")
            .fetch_optional(pool)
            .await?;

    let Some(env_id) = active_env_id else {
        return Ok(Vec::new());
    };

    let rows = sqlx::query_as::<_, EnvironmentVariableRow>(
        "SELECT id, environment_id, key, value, is_secret, secret_ref, enabled, created_at
         FROM environment_variables
         WHERE environment_id = ? AND enabled = 1
         ORDER BY created_at ASC, id ASC",
    )
    .bind(&env_id)
    .fetch_all(pool)
    .await?;

    let mut resolved = Vec::with_capacity(rows.len());
    for row in rows {
        let is_secret = row.is_secret != 0;
        let value = if is_secret {
            match row.secret_ref {
                Some(sref) => get_secret_async(Arc::clone(secrets), sref)
                    .await?
                    .unwrap_or_default(),
                None => String::new(),
            }
        } else {
            row.value
        };
        resolved.push(ResolvedEnvVar {
            key: row.key,
            value,
            is_secret,
        });
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::security::secret_store::MemorySecretStore;

    #[tokio::test]
    async fn stores_secrets_only_in_secret_store_never_in_sqlite() {
        let pool = init_in_memory_pool().await.expect("pool");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());

        let env = create_environment(&pool, "Production")
            .await
            .expect("create env");
        set_active_environment(&pool, Some(&env.id))
            .await
            .expect("set active");

        let saved = save_environment_variables(
            &pool,
            &secrets,
            &env.id,
            &[
                UpsertVariableInput {
                    id: None,
                    key: "base_url".to_string(),
                    value: Some("https://api.prod.example.com".to_string()),
                    is_secret: false,
                    enabled: true,
                },
                UpsertVariableInput {
                    id: None,
                    key: "api_token".to_string(),
                    value: Some("super-secret-prod-token".to_string()),
                    is_secret: true,
                    enabled: true,
                },
            ],
        )
        .await
        .expect("save vars");

        assert_eq!(saved.variables.len(), 2);
        let pub_var = &saved.variables[0];
        let sec_var = &saved.variables[1];
        assert_eq!(pub_var.value, "https://api.prod.example.com");
        assert!(!pub_var.is_secret);
        assert_eq!(sec_var.value, ""); // NEVER returned in DTO
        assert!(sec_var.is_secret);
        assert!(sec_var.has_secret);

        // Verify raw SQLite column has empty value and non-null secret_ref
        let (raw_val, raw_ref): (String, Option<String>) = sqlx::query_as(
            "SELECT value, secret_ref FROM environment_variables WHERE id = ?",
        )
        .bind(&sec_var.id)
        .fetch_one(&pool)
        .await
        .expect("raw row");
        assert_eq!(raw_val, "");
        let secret_ref = raw_ref.expect("secret_ref present");

        // On-demand reveal returns true secret
        let revealed = reveal_secret_value(&pool, &secrets, &sec_var.id)
            .await
            .expect("reveal");
        assert_eq!(revealed, "super-secret-prod-token");

        // Updating without passing value preserves existing secret
        let updated = save_environment_variables(
            &pool,
            &secrets,
            &env.id,
            &[UpsertVariableInput {
                id: Some(sec_var.id.clone()),
                key: "api_token_renamed".to_string(),
                value: None,
                is_secret: true,
                enabled: true,
            }],
        )
        .await
        .expect("update preserving secret");
        assert_eq!(updated.variables.len(), 1);
        assert!(updated.variables[0].has_secret);
        assert_eq!(
            reveal_secret_value(&pool, &secrets, &sec_var.id)
                .await
                .expect("still preserved"),
            "super-secret-prod-token"
        );

        // Deleting environment cleans up OS secret store too
        assert!(delete_environment(&pool, &secrets, &env.id).await.expect("delete env"));
        assert_eq!(
            secrets.get_secret(&secret_ref).expect("check cleaned"),
            None
        );
    }

    #[tokio::test]
    async fn enforces_single_active_environment_and_unique_names() {
        let pool = init_in_memory_pool().await.expect("pool");

        let e1 = create_environment(&pool, "Local").await.expect("e1");
        let e2 = create_environment(&pool, "Staging").await.expect("e2");

        let dup_err = create_environment(&pool, "Local").await.unwrap_err();
        assert_eq!(dup_err.code(), "VALIDATION_ERROR");

        set_active_environment(&pool, Some(&e1.id))
            .await
            .expect("activate e1");
        set_active_environment(&pool, Some(&e2.id))
            .await
            .expect("activate e2");

        let list = list_environments(&pool).await.expect("list");
        assert_eq!(list.len(), 2);
        assert!(!list.iter().find(|e| e.id == e1.id).unwrap().is_active);
        assert!(list.iter().find(|e| e.id == e2.id).unwrap().is_active);

        set_active_environment(&pool, None)
            .await
            .expect("deactivate all");
        let list_none = list_environments(&pool).await.expect("list none");
        assert!(list_none.iter().all(|e| !e.is_active));
    }
}
