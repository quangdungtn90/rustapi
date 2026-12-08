use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sqlx::SqlitePool;
use tokio_util::sync::CancellationToken;

use crate::database::pool::DbManager;
use crate::diagnostics::StartupMetrics;
use crate::http::engine::HttpEngine;
use crate::security::secret_store::SecretStore;
use crate::websocket::manager::WebSocketManager;

/// Shared application state managed by Tauri across all IPC commands.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: DbManager,
    pub http: Arc<HttpEngine>,
    pub ws: Arc<WebSocketManager>,
    pub secrets: Arc<dyn SecretStore>,
    pub startup: StartupMetrics,
    pub runner_tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl AppState {
    pub fn new(
        db_path: Option<PathBuf>,
        db_pool: SqlitePool,
        http: HttpEngine,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self::new_with_startup(
            db_path,
            db_pool,
            http,
            secrets,
            StartupMetrics::default(),
        )
    }

    pub fn new_with_startup(
        db_path: Option<PathBuf>,
        db_pool: SqlitePool,
        http: HttpEngine,
        secrets: Arc<dyn SecretStore>,
        startup: StartupMetrics,
    ) -> Self {
        Self {
            db: DbManager::new(db_path, db_pool),
            http: Arc::new(http),
            ws: Arc::new(WebSocketManager::new()),
            secrets,
            startup,
            runner_tokens: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn db_pool(&self) -> SqlitePool {
        self.db.pool().await
    }

    #[cfg(test)]
    pub fn new_for_test(db_pool: SqlitePool, http: HttpEngine) -> Self {
        Self::new(
            None,
            db_pool,
            http,
            Arc::new(crate::security::secret_store::MemorySecretStore::default()),
        )
    }
}
