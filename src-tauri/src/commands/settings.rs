use tauri::State;

use crate::database::repositories::settings_repo;
use crate::error::AppResult;
use crate::models::settings::AppSettings;
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    let db = state.db_pool().await;
    settings_repo::get_settings(&db).await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<AppSettings> {
    let db = state.db_pool().await;
    settings_repo::save_settings(&db, &settings).await
}

#[tauri::command]
pub async fn get_workspace_session(state: State<'_, AppState>) -> AppResult<Option<String>> {
    let db = state.db_pool().await;
    settings_repo::get_workspace_session(&db).await
}

#[tauri::command]
pub async fn save_workspace_session(
    state: State<'_, AppState>,
    session_json: String,
) -> AppResult<()> {
    let db = state.db_pool().await;
    settings_repo::save_workspace_session(&db, &session_json).await
}
