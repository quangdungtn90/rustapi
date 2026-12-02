use sqlx::SqlitePool;

use crate::database::repositories::history_repo;
use crate::error::AppResult;
use crate::models::history::{HistoryDetail, HistoryQuery, HistorySummary};

pub async fn list_history(
    pool: &SqlitePool,
    query: HistoryQuery,
) -> AppResult<Vec<HistorySummary>> {
    history_repo::list(pool, &query).await
}

pub async fn get_history_detail(pool: &SqlitePool, id: &str) -> AppResult<HistoryDetail> {
    history_repo::get_by_id(pool, id).await
}

pub async fn delete_history_item(pool: &SqlitePool, id: &str) -> AppResult<bool> {
    history_repo::delete_by_id(pool, id).await
}

pub async fn clear_history(pool: &SqlitePool) -> AppResult<u64> {
    history_repo::clear_all(pool).await
}
