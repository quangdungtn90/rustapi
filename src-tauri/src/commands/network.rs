use std::path::Path;

use tauri::State;

use crate::database::repositories::network_repo;
use crate::error::AppResult;
use crate::models::network::{
    CaCertificateSummary, ProxyProfile, SaveProxyProfileInput, SaveWsPresetInput, WsPreset,
};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Proxy Profiles
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_proxy_profiles(state: State<'_, AppState>) -> AppResult<Vec<ProxyProfile>> {
    let db = state.db_pool().await;
    network_repo::list_proxy_profiles(&db).await
}

#[tauri::command]
pub async fn save_proxy_profile(
    state: State<'_, AppState>,
    input: SaveProxyProfileInput,
) -> AppResult<ProxyProfile> {
    let db = state.db_pool().await;
    let saved = network_repo::save_proxy_profile(&db, &state.secrets, &input).await?;
    state.http.invalidate_client_cache();
    Ok(saved)
}

#[tauri::command]
pub async fn set_default_proxy_profile(
    state: State<'_, AppState>,
    id: Option<String>,
) -> AppResult<()> {
    let db = state.db_pool().await;
    network_repo::set_default_proxy_profile(&db, id.as_deref()).await?;
    state.http.invalidate_client_cache();
    Ok(())
}

#[tauri::command]
pub async fn delete_proxy_profile(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    let deleted = network_repo::delete_proxy_profile(&db, &state.secrets, &id).await?;
    if deleted {
        state.http.invalidate_client_cache();
    }
    Ok(deleted)
}

// ---------------------------------------------------------------------------
// Custom CA Certificates
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_ca_certificates(
    state: State<'_, AppState>,
) -> AppResult<Vec<CaCertificateSummary>> {
    let db = state.db_pool().await;
    network_repo::list_ca_certificates(&db).await
}

#[tauri::command]
pub async fn import_ca_certificate(
    state: State<'_, AppState>,
    file_path: String,
    name: Option<String>,
) -> AppResult<CaCertificateSummary> {
    let db = state.db_pool().await;
    let imported =
        network_repo::import_ca_certificate_from_file(&db, Path::new(&file_path), name.as_deref())
            .await?;
    state.http.invalidate_client_cache();
    Ok(imported)
}

#[tauri::command]
pub async fn toggle_ca_certificate(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<CaCertificateSummary> {
    let db = state.db_pool().await;
    let updated = network_repo::toggle_ca_certificate(&db, &id, enabled).await?;
    state.http.invalidate_client_cache();
    Ok(updated)
}

#[tauri::command]
pub async fn delete_ca_certificate(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    let deleted = network_repo::delete_ca_certificate(&db, &id).await?;
    if deleted {
        state.http.invalidate_client_cache();
    }
    Ok(deleted)
}

// ---------------------------------------------------------------------------
// Saved WebSocket Presets
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_ws_presets(state: State<'_, AppState>) -> AppResult<Vec<WsPreset>> {
    let db = state.db_pool().await;
    network_repo::list_ws_presets(&db).await
}

#[tauri::command]
pub async fn save_ws_preset(
    state: State<'_, AppState>,
    input: SaveWsPresetInput,
) -> AppResult<WsPreset> {
    let db = state.db_pool().await;
    network_repo::save_ws_preset(&db, &input).await
}

#[tauri::command]
pub async fn delete_ws_preset(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let db = state.db_pool().await;
    network_repo::delete_ws_preset(&db, &id).await
}
