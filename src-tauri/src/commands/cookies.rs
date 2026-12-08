use tauri::State;

use crate::database::repositories::cookie_repo;
use crate::error::AppResult;
use crate::models::cookie::{StoredCookie, UpsertCookieInput};
use crate::state::AppState;

#[tauri::command]
pub async fn list_cookies(
    state: State<'_, AppState>,
    domain_filter: Option<String>,
) -> AppResult<Vec<StoredCookie>> {
    let db = state.db_pool().await;
    cookie_repo::list_cookies(&db, domain_filter.as_deref()).await
}

#[tauri::command]
pub async fn upsert_cookie(
    state: State<'_, AppState>,
    input: UpsertCookieInput,
) -> AppResult<StoredCookie> {
    let db = state.db_pool().await;
    cookie_repo::upsert_cookie(&db, &input).await
}

#[tauri::command]
pub async fn delete_cookie(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    cookie_repo::delete_cookie(&db, &id).await
}

#[tauri::command]
pub async fn clear_cookies(
    state: State<'_, AppState>,
    domain: Option<String>,
) -> AppResult<u64> {
    let db = state.db_pool().await;
    cookie_repo::clear_cookies(&db, domain.as_deref()).await
}
