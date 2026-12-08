use std::sync::Arc;

use tauri::State;
use tauri::ipc::Channel;

use crate::error::AppResult;
use crate::http::body_builder::TransferProgressSink;
use crate::http::engine::{DownloadProgressSink, SseEventSink};
use crate::models::http::{
    DownloadProgressEvent, DownloadResponseOutput, FileMetadataOutput, HttpRequestInput,
    HttpTransferProgressEvent, SseStreamEvent, SseStreamSummary,
};
use crate::services::request_executor::{
    ExecuteHttpResult, download_response_to_file_with_progress, execute_and_record_with_progress,
    inspect_file_metadata, save_text_to_file, stream_sse_with_events,
};
use crate::state::AppState;

#[tauri::command]
pub async fn execute_http_request(
    state: State<'_, AppState>,
    input: HttpRequestInput,
    on_progress: Channel<HttpTransferProgressEvent>,
) -> AppResult<ExecuteHttpResult> {
    let sink: TransferProgressSink = Arc::new(move |event| {
        let _ = on_progress.send(event);
    });
    execute_and_record_with_progress(&state, input, Some(sink)).await
}

#[tauri::command]
pub fn cancel_http_request(state: State<'_, AppState>, execution_id: String) -> AppResult<bool> {
    Ok(state.http.cancel(&execution_id))
}

#[tauri::command]
pub async fn save_response_body(file_path: String, content: String) -> AppResult<u64> {
    save_text_to_file(&file_path, &content).await
}

#[tauri::command]
pub async fn download_http_response(
    state: State<'_, AppState>,
    input: HttpRequestInput,
    file_path: String,
    on_progress: Channel<DownloadProgressEvent>,
) -> AppResult<DownloadResponseOutput> {
    let sink: DownloadProgressSink = Arc::new(move |event| {
        let _ = on_progress.send(event);
    });
    download_response_to_file_with_progress(&state, input, &file_path, Some(sink)).await
}

#[tauri::command]
pub async fn stream_http_sse(
    state: State<'_, AppState>,
    input: HttpRequestInput,
    on_event: Channel<SseStreamEvent>,
) -> AppResult<SseStreamSummary> {
    let sink: SseEventSink = Arc::new(move |event| {
        let _ = on_event.send(event);
    });
    stream_sse_with_events(&state, input, Some(sink)).await
}

#[tauri::command]
pub async fn get_file_metadata(file_path: String) -> AppResult<FileMetadataOutput> {
    inspect_file_metadata(&file_path).await
}
