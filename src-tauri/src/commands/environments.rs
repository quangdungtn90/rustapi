use tauri::State;

use crate::database::repositories::environment_repo;
use crate::error::AppResult;
use crate::models::environment::{
    CreateEnvironmentInput, EnvironmentDetail, EnvironmentSummary, RenameEnvironmentInput,
    SaveEnvironmentVariablesInput,
};
use crate::state::AppState;

#[tauri::command]
pub async fn list_environments(state: State<'_, AppState>) -> AppResult<Vec<EnvironmentSummary>> {
    let db = state.db_pool().await;
    environment_repo::list_environments(&db).await
}

#[tauri::command]
pub async fn get_environment(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<EnvironmentDetail> {
    let db = state.db_pool().await;
    environment_repo::get_environment_detail(&db, &state.secrets, &id).await
}

#[tauri::command]
pub async fn create_environment(
    state: State<'_, AppState>,
    input: CreateEnvironmentInput,
) -> AppResult<EnvironmentDetail> {
    let db = state.db_pool().await;
    environment_repo::create_environment(&db, &input.name).await
}

#[tauri::command]
pub async fn rename_environment(
    state: State<'_, AppState>,
    input: RenameEnvironmentInput,
) -> AppResult<EnvironmentDetail> {
    let db = state.db_pool().await;
    environment_repo::rename_environment(&db, &state.secrets, &input.id, &input.name).await
}

#[tauri::command]
pub async fn delete_environment(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    environment_repo::delete_environment(&db, &state.secrets, &id).await
}

#[tauri::command]
pub async fn set_active_environment(
    state: State<'_, AppState>,
    id: Option<String>,
) -> AppResult<Option<String>> {
    let db = state.db_pool().await;
    environment_repo::set_active_environment(&db, id.as_deref()).await
}

#[tauri::command]
pub async fn save_environment_variables(
    state: State<'_, AppState>,
    input: SaveEnvironmentVariablesInput,
) -> AppResult<EnvironmentDetail> {
    let db = state.db_pool().await;
    environment_repo::save_environment_variables(
        &db,
        &state.secrets,
        &input.environment_id,
        &input.variables,
    )
    .await
}

#[tauri::command]
pub async fn reveal_environment_secret(
    state: State<'_, AppState>,
    variable_id: String,
) -> AppResult<String> {
    let db = state.db_pool().await;
    environment_repo::reveal_secret_value(&db, &state.secrets, &variable_id).await
}
