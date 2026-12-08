use std::sync::Arc;

use tauri::State;
use tauri::ipc::Channel;

use crate::error::AppResult;
use crate::models::collection::{
    Collection, CollectionTree, CreateCollectionInput, CreateFolderInput, Folder, MoveFolderInput,
    MoveRequestInput, SaveRequestInput, SavedRequest, UpdateCollectionInput, UpdateFolderInput,
};
use crate::services::collection_runner::{
    self, RunCollectionInput, RunnerProgressEvent, RunnerProgressSink, RunnerSummary,
};
use crate::services::collection_service;
use crate::state::AppState;

#[tauri::command]
pub async fn get_collections_tree(state: State<'_, AppState>) -> AppResult<Vec<CollectionTree>> {
    let db = state.db_pool().await;
    collection_service::get_collections_tree(&db).await
}

#[tauri::command]
pub async fn create_collection(
    state: State<'_, AppState>,
    input: CreateCollectionInput,
) -> AppResult<Collection> {
    let db = state.db_pool().await;
    collection_service::create_collection(&db, input).await
}

#[tauri::command]
pub async fn update_collection(
    state: State<'_, AppState>,
    input: UpdateCollectionInput,
) -> AppResult<Collection> {
    let db = state.db_pool().await;
    collection_service::update_collection(&db, input).await
}

#[tauri::command]
pub async fn delete_collection(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    collection_service::delete_collection(&db, &id).await
}

#[tauri::command]
pub async fn create_folder(
    state: State<'_, AppState>,
    input: CreateFolderInput,
) -> AppResult<Folder> {
    let db = state.db_pool().await;
    collection_service::create_folder(&db, input).await
}

#[tauri::command]
pub async fn update_folder(
    state: State<'_, AppState>,
    input: UpdateFolderInput,
) -> AppResult<Folder> {
    let db = state.db_pool().await;
    collection_service::update_folder(&db, input).await
}

#[tauri::command]
pub async fn move_folder(state: State<'_, AppState>, input: MoveFolderInput) -> AppResult<Folder> {
    let db = state.db_pool().await;
    collection_service::move_folder(&db, input).await
}

#[tauri::command]
pub async fn delete_folder(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    collection_service::delete_folder(&db, &id).await
}

#[tauri::command]
pub async fn get_saved_request(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<SavedRequest> {
    let db = state.db_pool().await;
    collection_service::get_saved_request(&db, &id).await
}

#[tauri::command]
pub async fn save_request(
    state: State<'_, AppState>,
    input: SaveRequestInput,
) -> AppResult<SavedRequest> {
    let db = state.db_pool().await;
    collection_service::save_request(&db, input).await
}

#[tauri::command]
pub async fn move_request(
    state: State<'_, AppState>,
    input: MoveRequestInput,
) -> AppResult<SavedRequest> {
    let db = state.db_pool().await;
    collection_service::move_request(&db, input).await
}

#[tauri::command]
pub async fn duplicate_request(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<SavedRequest> {
    let db = state.db_pool().await;
    collection_service::duplicate_request(&db, &id).await
}

#[tauri::command]
pub async fn delete_saved_request(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    collection_service::delete_saved_request(&db, &id).await
}

#[tauri::command]
pub async fn run_collection_batch(
    state: State<'_, AppState>,
    input: RunCollectionInput,
    on_event: Channel<RunnerProgressEvent>,
) -> AppResult<RunnerSummary> {
    let sink: RunnerProgressSink = Arc::new(move |event| {
        let _ = on_event.send(event);
    });
    collection_runner::run_collection_batch(&state, input, Some(sink)).await
}

#[tauri::command]
pub fn cancel_collection_run(state: State<'_, AppState>, run_id: String) -> AppResult<bool> {
    Ok(collection_runner::cancel_run(&state, &run_id))
}
