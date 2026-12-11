use std::path::Path;

use tauri::State;

use crate::database::backup::{self, BackupResult, RestoreResult};
use crate::error::AppResult;
use crate::services::har_mapper::{self, ImportHarReport};
use crate::services::openapi_mapper::{self, ImportOpenApiReport};
use crate::services::postman_mapper::{
    self, ExportCollectionReport, ExportEnvironmentReport, ImportCollectionReport,
    ImportEnvironmentReport,
};
use crate::state::AppState;

#[tauri::command]
pub async fn import_openapi_spec(
    state: State<'_, AppState>,
    file_path: String,
    create_environment: Option<bool>,
) -> AppResult<ImportOpenApiReport> {
    let db = state.db_pool().await;
    openapi_mapper::import_openapi_spec_from_file(
        &db,
        Path::new(&file_path),
        create_environment.unwrap_or(true),
    )
    .await
}

#[tauri::command]
pub async fn import_har_file(
    state: State<'_, AppState>,
    file_path: String,
    api_only: Option<bool>,
) -> AppResult<ImportHarReport> {
    let db = state.db_pool().await;
    har_mapper::import_har_from_file(&db, Path::new(&file_path), api_only.unwrap_or(true)).await
}

#[tauri::command]
pub async fn import_postman_collection(
    state: State<'_, AppState>,
    file_path: String,
) -> AppResult<ImportCollectionReport> {
    let db = state.db_pool().await;
    postman_mapper::import_postman_collection_from_file(&db, Path::new(&file_path)).await
}

#[tauri::command]
pub async fn export_postman_collection(
    state: State<'_, AppState>,
    collection_id: String,
    file_path: String,
) -> AppResult<ExportCollectionReport> {
    let db = state.db_pool().await;
    postman_mapper::export_postman_collection_to_file(&db, &collection_id, Path::new(&file_path))
        .await
}

#[tauri::command]
pub async fn import_postman_environment(
    state: State<'_, AppState>,
    file_path: String,
) -> AppResult<ImportEnvironmentReport> {
    let db = state.db_pool().await;
    postman_mapper::import_postman_environment_from_file(
        &db,
        &state.secrets,
        Path::new(&file_path),
    )
    .await
}

#[tauri::command]
pub async fn export_postman_environment(
    state: State<'_, AppState>,
    environment_id: String,
    file_path: String,
) -> AppResult<ExportEnvironmentReport> {
    let db = state.db_pool().await;
    postman_mapper::export_postman_environment_to_file(
        &db,
        &state.secrets,
        &environment_id,
        Path::new(&file_path),
    )
    .await
}

#[tauri::command]
pub async fn backup_database(
    state: State<'_, AppState>,
    file_path: String,
) -> AppResult<BackupResult> {
    backup::backup_database(&state.db, Path::new(&file_path)).await
}

#[tauri::command]
pub async fn restore_database(
    state: State<'_, AppState>,
    file_path: String,
) -> AppResult<RestoreResult> {
    backup::restore_database(&state.db, Path::new(&file_path)).await
}
