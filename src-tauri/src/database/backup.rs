use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use uuid::Uuid;

use crate::database::pool::{DbManager, init_sqlite_pool};
use crate::error::{AppError, AppResult};

const REQUIRED_TABLES: &[&str] = &[
    "app_settings",
    "collections",
    "environment_variables",
    "environments",
    "folders",
    "request_history",
    "requests",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub file_path: String,
    pub bytes_written: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub restored_from: String,
    pub safety_backup_path: String,
    pub restored_at: String,
}

fn same_canonical_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

fn remove_sqlite_sidecars(db_path: &Path) {
    let base = db_path.as_os_str();
    for suffix in ["-wal", "-shm"] {
        let mut os = base.to_os_string();
        os.push(suffix);
        let sidecar = PathBuf::from(os);
        if sidecar.exists() {
            let _ = std::fs::remove_file(&sidecar);
        }
    }
}

/// Validates a candidate SQLite backup file in read-only mode using `PRAGMA integrity_check`
/// and checks that all required RustAPI schema tables exist.
pub async fn validate_backup_file(src_path: &Path) -> AppResult<()> {
    if !src_path.exists() || !src_path.is_file() {
        return Err(AppError::Validation(format!(
            "Backup file does not exist: '{}'",
            src_path.display()
        )));
    }

    let options = SqliteConnectOptions::new()
        .filename(src_path)
        .read_only(true)
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(3));

    let temp_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(options)
        .await
        .map_err(|e| {
            AppError::Validation(format!(
                "Selected file is not a valid SQLite database: {e}"
            ))
        })?;

    let integrity_result: Result<Vec<String>, sqlx::Error> =
        sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_all(&temp_pool)
            .await;

    let tables_result: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&temp_pool)
    .await;

    // Always close read-only pool before returning so Windows never keeps the file locked
    temp_pool.close().await;

    let integrity_rows = integrity_result.map_err(|e| {
        AppError::Validation(format!(
            "Database integrity check could not run (corrupt or invalid file): {e}"
        ))
    })?;
    if integrity_rows.len() != 1 || !integrity_rows[0].eq_ignore_ascii_case("ok") {
        return Err(AppError::Validation(format!(
            "Database integrity check failed: {}",
            integrity_rows.join("; ")
        )));
    }

    let tables = tables_result.map_err(|e| {
        AppError::Validation(format!("Failed to inspect backup database schema: {e}"))
    })?;
    let missing: Vec<&str> = REQUIRED_TABLES
        .iter()
        .copied()
        .filter(|req| !tables.iter().any(|t| t == req))
        .collect();
    if !missing.is_empty() {
        return Err(AppError::Validation(format!(
            "Backup file is missing required RustAPI tables: {}",
            missing.join(", ")
        )));
    }

    Ok(())
}

/// Performs an online, WAL-consistent single-file SQLite backup via `VACUUM INTO ?`.
pub async fn backup_database(db_manager: &DbManager, dest_path: &Path) -> AppResult<BackupResult> {
    let raw_str = dest_path.to_string_lossy();
    if raw_str.trim().is_empty() {
        return Err(AppError::Validation(
            "Backup destination path cannot be empty".to_string(),
        ));
    }

    if let Some(active_path) = db_manager.db_path()
        && same_canonical_path(active_path, dest_path)
    {
        return Err(AppError::Validation(
            "Cannot back up directly over the active database file".to_string(),
        ));
    }

    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Io(format!("Failed to create backup directory: {e}")))?;
    }

    // Write to a unique temporary sibling file because SQLite `VACUUM INTO` refuses existing targets
    let parent_dir = dest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp_path = parent_dir.join(format!(".rustapi-backup-{}.tmp.db", Uuid::now_v7()));
    let temp_str = temp_path.to_string_lossy().to_string();

    let pool = db_manager.pool().await;
    let vacuum_res = sqlx::query("VACUUM INTO ?")
        .bind(&temp_str)
        .execute(&pool)
        .await;

    if let Err(err) = vacuum_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(AppError::Database(format!("SQLite VACUUM INTO failed: {err}")));
    }

    // Atomically move temp backup into destination path (handling Windows existing-file replace)
    if dest_path.exists()
        && let Err(err) = std::fs::remove_file(dest_path)
    {
        let _ = std::fs::remove_file(&temp_path);
        return Err(AppError::Io(format!(
            "Failed to replace existing backup file '{}': {err}",
            dest_path.display()
        )));
    }

    if let Err(rename_err) = std::fs::rename(&temp_path, dest_path) {
        if let Err(copy_err) = std::fs::copy(&temp_path, dest_path) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(AppError::Io(format!(
                "Failed to finalize backup file '{}' (rename: {rename_err}; copy: {copy_err})",
                dest_path.display()
            )));
        }
        let _ = std::fs::remove_file(&temp_path);
    }

    let bytes_written = std::fs::metadata(dest_path)
        .map(|m| m.len())
        .unwrap_or(0);

    tracing::info!(
        path = %dest_path.display(),
        bytes_written,
        "Created consistent SQLite backup via VACUUM INTO"
    );

    Ok(BackupResult {
        file_path: dest_path.to_string_lossy().to_string(),
        bytes_written,
        created_at: Utc::now().to_rfc3339(),
    })
}

/// Validates a backup file, creates an automatic `.bak.db` safety backup of the current database,
/// closes live SQLite handles cleanly on Windows, restores the file, and re-opens the WAL pool
/// (automatically rolling back to `.bak.db` if re-opening fails).
pub async fn restore_database(
    db_manager: &DbManager,
    src_path: &Path,
) -> AppResult<RestoreResult> {
    let active_path = db_manager
        .db_path()
        .ok_or_else(|| {
            AppError::Validation("Database restore is not supported for in-memory databases".to_string())
        })?
        .to_path_buf();

    if same_canonical_path(&active_path, src_path) {
        return Err(AppError::Validation(
            "Cannot restore from the currently active database file".to_string(),
        ));
    }

    // 1. Strictly validate integrity & schema before touching live DB
    validate_backup_file(src_path).await?;

    // 2. Create automatic safety backup of the live database before overwriting
    let db_dir = active_path
        .parent()
        .ok_or_else(|| AppError::Internal("Could not determine database directory".to_string()))?;
    let safety_backup_path = db_dir.join(format!(
        "rustapi.pre-restore-{}.bak.db",
        Utc::now().format("%Y%m%d-%H%M%S")
    ));
    let _ = backup_database(db_manager, &safety_backup_path).await?;

    // 3. Acquire exclusive pool write lock, close handles, replace file, and reopen WAL pool
    let mut pool_guard = db_manager.write_guard().await;
    pool_guard.close().await;
    remove_sqlite_sidecars(&active_path);

    if let Err(copy_err) = std::fs::copy(src_path, &active_path) {
        // Attempt rollback to safety backup so app stays operational
        let _ = std::fs::copy(&safety_backup_path, &active_path);
        if let Ok(recovered) = init_sqlite_pool(&active_path).await {
            *pool_guard = recovered;
        }
        return Err(AppError::Io(format!(
            "Failed to copy backup file into active database location: {copy_err}"
        )));
    }

    match init_sqlite_pool(&active_path).await {
        Ok(new_pool) => {
            *pool_guard = new_pool;
            tracing::info!(
                restored_from = %src_path.display(),
                safety_backup = %safety_backup_path.display(),
                "Database restored cleanly and WAL pool reopened"
            );
            Ok(RestoreResult {
                restored_from: src_path.to_string_lossy().to_string(),
                safety_backup_path: safety_backup_path.to_string_lossy().to_string(),
                restored_at: Utc::now().to_rfc3339(),
            })
        }
        Err(reopen_err) => {
            tracing::error!(
                error = %reopen_err,
                "Failed to reopen restored database; rolling back to safety backup"
            );
            remove_sqlite_sidecars(&active_path);
            let _ = std::fs::copy(&safety_backup_path, &active_path);
            if let Ok(recovered) = init_sqlite_pool(&active_path).await {
                *pool_guard = recovered;
            }
            Err(AppError::Database(format!(
                "Restored database failed validation on reopen (rolled back safely): {reopen_err}"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::repositories::collection_repo;

    #[tokio::test]
    async fn backups_validates_restores_and_rejects_corrupt_database() {
        let temp_dir =
            std::env::temp_dir().join(format!("rustapi-backup-test-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&temp_dir).expect("mkdir");

        let db_path = temp_dir.join("rustapi.db");
        let backup_path = temp_dir.join("snapshot.db");
        let corrupt_path = temp_dir.join("corrupt.db");

        let initial_pool = init_sqlite_pool(&db_path).await.expect("init db");
        let manager = DbManager::new(Some(db_path.clone()), initial_pool);

        // Seed collection before backup
        let pool = manager.pool().await;
        let col = collection_repo::create_collection(&pool, "Original API", "Before backup")
            .await
            .expect("seed collection");

        // 1. Online WAL backup via VACUUM INTO
        let backup = backup_database(&manager, &backup_path)
            .await
            .expect("backup succeeds");
        assert!(backup.bytes_written > 0);
        assert!(backup_path.exists());

        // 2. Delete original collection & insert a different one
        assert!(collection_repo::delete_collection(&pool, &col.id).await.unwrap());
        collection_repo::create_collection(&pool, "Temporary API", "After backup")
            .await
            .expect("temp collection");
        drop(pool);

        // 3. Reject corrupt non-SQLite file without harming live DB
        std::fs::write(&corrupt_path, b"not-a-valid-sqlite-file").expect("write corrupt");
        let corrupt_err = restore_database(&manager, &corrupt_path).await.unwrap_err();
        assert_eq!(corrupt_err.code(), "VALIDATION_ERROR");

        // 4. Reject valid SQLite file missing RustAPI schema tables
        let empty_sqlite_path = temp_dir.join("empty.db");
        let empty_opts = SqliteConnectOptions::new()
            .filename(&empty_sqlite_path)
            .create_if_missing(true);
        let empty_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(empty_opts)
            .await
            .expect("create empty sqlite");
        sqlx::query("CREATE TABLE unrelated (id INTEGER PRIMARY KEY)")
            .execute(&empty_pool)
            .await
            .expect("create unrelated");
        empty_pool.close().await;

        let schema_err = restore_database(&manager, &empty_sqlite_path)
            .await
            .unwrap_err();
        assert_eq!(schema_err.code(), "VALIDATION_ERROR");

        // 5. Live restore from valid backup succeeds and restores original collection
        let restored = restore_database(&manager, &backup_path)
            .await
            .expect("restore succeeds");
        assert!(Path::new(&restored.safety_backup_path).exists());

        let restored_pool = manager.pool().await;
        let (cols, _, _) = collection_repo::list_tree_rows(&restored_pool)
            .await
            .expect("list restored");
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].name, "Original API");

        restored_pool.close().await;
        let guard = manager.write_guard().await;
        guard.close().await;
        drop(guard);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn restores_legacy_phase2_seven_table_backup_and_migrates_forward() {
        let temp_dir =
            std::env::temp_dir().join(format!("rustapi-legacy-restore-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&temp_dir).expect("mkdir");

        let active_path = temp_dir.join("rustapi.db");
        let legacy_path = temp_dir.join("phase2-backup.db");

        // Create a live Phase 3 database
        let live_pool = init_sqlite_pool(&active_path).await.expect("live db");
        let manager = DbManager::new(Some(active_path.clone()), live_pool);

        // Create a simulated Phase 2 backup containing ONLY migration 0001 (7 tables)
        let legacy_opts = SqliteConnectOptions::new()
            .filename(&legacy_path)
            .create_if_missing(true);
        let legacy_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(legacy_opts)
            .await
            .expect("legacy pool");
        let sql_0001 = include_str!("../../migrations/0001_initial_schema.sql");
        sqlx::raw_sql(sql_0001)
            .execute(&legacy_pool)
            .await
            .expect("apply 0001");
        sqlx::query(
            "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at)
             VALUES ('legacy-col', 'Legacy Phase 2 Collection', '', 0, '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z')",
        )
        .execute(&legacy_pool)
        .await
        .expect("seed legacy col");
        legacy_pool.close().await;

        // Restoring legacy 7-table backup must succeed and auto-apply migration 0002
        restore_database(&manager, &legacy_path)
            .await
            .expect("legacy restore succeeds");

        let reopened = manager.pool().await;
        let (cols, _, _) = collection_repo::list_tree_rows(&reopened)
            .await
            .expect("list");
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].name, "Legacy Phase 2 Collection");

        let phase3_tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name IN ('proxy_profiles', 'ca_certificates', 'ws_presets') ORDER BY name",
        )
        .fetch_all(&reopened)
        .await
        .expect("check phase 3 tables");
        assert_eq!(
            phase3_tables,
            vec!["ca_certificates", "proxy_profiles", "ws_presets"]
        );

        reopened.close().await;
        let guard = manager.write_guard().await;
        guard.close().await;
        drop(guard);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
