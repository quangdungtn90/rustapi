use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use sqlx::{Sqlite, SqlitePool, Transaction};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use tokio::sync::{RwLock, RwLockWriteGuard};

use crate::error::{AppError, AppResult};

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Begins a SQLite write transaction using `BEGIN IMMEDIATE` so the writer lock is acquired
/// upfront (honoring `busy_timeout`) instead of taking a deferred read snapshot that could fail
/// with `SQLITE_BUSY_SNAPSHOT (517)` on lock upgrade under WAL concurrency.
pub async fn begin_write_tx(pool: &SqlitePool) -> AppResult<Transaction<'_, Sqlite>> {
    let tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    Ok(tx)
}

/// Thread-safe holder around `SqlitePool` + its on-disk path so live WAL-safe database restore
/// can cleanly close existing file handles on Windows, swap the file, and re-open the pool
/// without restarting the application.
#[derive(Debug, Clone)]
pub struct DbManager {
    db_path: Option<PathBuf>,
    pool: Arc<RwLock<SqlitePool>>,
}

impl DbManager {
    pub fn new(db_path: Option<PathBuf>, pool: SqlitePool) -> Self {
        Self {
            db_path,
            pool: Arc::new(RwLock::new(pool)),
        }
    }

    pub async fn pool(&self) -> SqlitePool {
        self.pool.read().await.clone()
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    pub(crate) async fn write_guard(&self) -> RwLockWriteGuard<'_, SqlitePool> {
        self.pool.write().await
    }
}

/// Initializes a persistent SQLite connection pool configured for desktop WAL concurrency
/// and runs all embedded SQL migrations.
pub async fn init_sqlite_pool(db_path: &Path) -> AppResult<SqlitePool> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Io(format!("Failed to create database directory: {e}")))?;
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10))
        .pragma("temp_store", "MEMORY")
        .pragma("cache_size", "-4000")
        .pragma("wal_autocheckpoint", "1000");

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .min_connections(1)
        .idle_timeout(Duration::from_secs(60))
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await?;

    MIGRATOR.run(&pool).await?;

    tracing::info!(
        path = %db_path.display(),
        "SQLite database initialized (WAL mode, 4 MiB cache cap) and migrations applied"
    );

    Ok(pool)
}

/// Runs lightweight SQLite planner statistics maintenance on graceful shutdown.
pub async fn run_shutdown_optimize(pool: &SqlitePool) {
    if let Err(err) = sqlx::query("PRAGMA optimize").execute(pool).await {
        tracing::debug!(error = %err, "Skipped SQLite shutdown PRAGMA optimize");
    }
}

/// Initializes an isolated in-memory SQLite pool with embedded migrations for unit & integration tests.
pub async fn init_in_memory_pool() -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")?
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_migrations_and_creates_all_seven_tables() {
        let pool = init_in_memory_pool().await.expect("in-memory pool init");

        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%' ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .expect("list tables");

        assert_eq!(
            tables,
            vec![
                "app_settings",
                "ca_certificates",
                "collections",
                "cookies",
                "environment_variables",
                "environments",
                "folders",
                "proxy_profiles",
                "request_history",
                "requests",
                "ws_presets",
            ]
        );
    }

    #[tokio::test]
    async fn enforces_foreign_keys_and_cascades_deletes() {
        let pool = init_in_memory_pool().await.expect("in-memory pool init");

        let fk_enabled: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&pool)
            .await
            .expect("pragma foreign_keys");
        assert_eq!(fk_enabled, 1);

        let now = "2026-12-01T00:00:00Z";
        sqlx::query(
            "INSERT INTO collections (id, name, description, sort_order, created_at, updated_at) VALUES (?, ?, '', 0, ?, ?)",
        )
        .bind("col-1")
        .bind("Core API")
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .expect("insert collection");

        sqlx::query(
            "INSERT INTO folders (id, collection_id, parent_folder_id, name, sort_order, created_at, updated_at) VALUES (?, ?, NULL, ?, 0, ?, ?)",
        )
        .bind("fld-1")
        .bind("col-1")
        .bind("Users")
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .expect("insert folder");

        sqlx::query(
            "INSERT INTO requests (id, collection_id, folder_id, name, method, url, created_at, updated_at) VALUES (?, ?, ?, ?, 'GET', 'https://example.com', ?, ?)",
        )
        .bind("req-1")
        .bind("col-1")
        .bind("fld-1")
        .bind("List Users")
        .bind(now)
        .bind(now)
        .execute(&pool)
        .await
        .expect("insert request");

        // Deleting collection must cascade to folders and requests
        sqlx::query("DELETE FROM collections WHERE id = ?")
            .bind("col-1")
            .execute(&pool)
            .await
            .expect("delete collection");

        let folder_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM folders")
            .fetch_one(&pool)
            .await
            .expect("count folders");
        let req_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests")
            .fetch_one(&pool)
            .await
            .expect("count requests");

        assert_eq!(folder_count, 0);
        assert_eq!(req_count, 0);
    }

    #[tokio::test]
    async fn initializes_persistent_wal_database_on_disk() {
        let temp_dir = std::env::temp_dir().join(format!("rustapi-db-test-{}", uuid::Uuid::now_v7()));
        let db_path = temp_dir.join("rustapi.db");

        let pool = init_sqlite_pool(&db_path).await.expect("persistent pool init");
        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&pool)
            .await
            .expect("pragma journal_mode");
        assert_eq!(journal_mode.to_lowercase(), "wal");

        let cache_size: i64 = sqlx::query_scalar("PRAGMA cache_size")
            .fetch_one(&pool)
            .await
            .expect("pragma cache_size");
        assert_eq!(cache_size, -4000);

        let wal_checkpoint: i64 = sqlx::query_scalar("PRAGMA wal_autocheckpoint")
            .fetch_one(&pool)
            .await
            .expect("pragma wal_autocheckpoint");
        assert_eq!(wal_checkpoint, 1000);

        run_shutdown_optimize(&pool).await;

        pool.close().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn handles_concurrent_write_transactions_without_busy_snapshot() {
        let temp_dir = std::env::temp_dir().join(format!(
            "rustapi-wal-concurrency-test-{}",
            uuid::Uuid::now_v7()
        ));
        let db_path = temp_dir.join("rustapi.db");

        let pool = init_sqlite_pool(&db_path).await.expect("persistent pool init");

        let mut handles = Vec::new();
        for i in 0..20 {
            let pool_clone = pool.clone();
            handles.push(tokio::spawn(async move {
                crate::database::repositories::collection_repo::create_collection(
                    &pool_clone,
                    &format!("Collection {i}"),
                    "",
                )
                .await
            }));
        }

        for handle in handles {
            handle
                .await
                .expect("task join")
                .expect("concurrent write transaction must not fail with SQLITE_BUSY_SNAPSHOT (517)");
        }

        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM collections")
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!(total, 20);

        pool.close().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
