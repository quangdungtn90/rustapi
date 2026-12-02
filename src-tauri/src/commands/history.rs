use tauri::State;

use crate::error::AppResult;
use crate::models::history::{HistoryDetail, HistoryQuery, HistorySummary};
use crate::services::history_service;
use crate::state::AppState;

#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    query: Option<HistoryQuery>,
) -> AppResult<Vec<HistorySummary>> {
    let db = state.db_pool().await;
    history_service::list_history(&db, query.unwrap_or_default()).await
}

#[tauri::command]
pub async fn get_history_detail(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<HistoryDetail> {
    let db = state.db_pool().await;
    history_service::get_history_detail(&db, &id).await
}

#[tauri::command]
pub async fn delete_history_item(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    history_service::delete_history_item(&db, &id).await
}

#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> AppResult<u64> {
    let db = state.db_pool().await;
    history_service::clear_history(&db).await
}
