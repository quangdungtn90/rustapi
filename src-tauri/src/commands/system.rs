use serde::Serialize;
use tauri::State;

use crate::diagnostics::{RuntimeDiagnostics, sample_process_memory};
use crate::error::AppResult;
use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub platform: &'static str,
    pub arch: &'static str,
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "RustAPI",
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    }
}

#[tauri::command]
pub async fn get_runtime_diagnostics(state: State<'_, AppState>) -> AppResult<RuntimeDiagnostics> {
    let active_ws_sessions = state.ws.active_session_count().await;
    Ok(RuntimeDiagnostics {
        startup: state.startup,
        memory: sample_process_memory(),
        active_ws_sessions,
        cached_http_clients: state.http.custom_client_cache_len(),
        active_http_requests: state.http.active_request_count(),
    })
}
