use std::sync::Arc;

use tauri::State;
use tauri::ipc::Channel;

use crate::database::repositories::{network_repo, settings_repo};
use crate::error::AppResult;
use crate::security::tls_config::build_native_tls_certs;
use crate::services::variable_resolver::resolve_ws_with_active_environment;
use crate::state::AppState;
use crate::websocket::manager::{WsEventSink, WsResolvedMeta};
use crate::websocket::models::{
    WsConnectInput, WsEvent, WsMessageAck, WsSendInput, WsSessionSummary,
};

#[tauri::command]
pub async fn ws_connect(
    state: State<'_, AppState>,
    input: WsConnectInput,
    on_event: Channel<WsEvent>,
) -> AppResult<()> {
    let db = state.db_pool().await;
    let settings = settings_repo::get_settings(&db).await?;
    let resolved = resolve_ws_with_active_environment(&db, &state.secrets, &input).await?;
    let (ca_pems, _) = network_repo::load_enabled_ca_bundles(&db).await?;
    let extra_ca_certs = build_native_tls_certs(&ca_pems)?;

    let sink: WsEventSink = Arc::new(move |event| {
        if let Err(err) = on_event.send(event) {
            tracing::debug!(error = %err, "WebSocket event channel closed on frontend");
        }
    });

    let meta = WsResolvedMeta {
        secret_values: resolved.secret_values,
        unresolved_variables: resolved.unresolved_variables,
    };

    state
        .ws
        .connect_with_sink(resolved.input, meta, settings.verify_tls, &extra_ca_certs, sink)
        .await
}

#[tauri::command]
pub async fn ws_send(
    state: State<'_, AppState>,
    input: WsSendInput,
) -> AppResult<WsMessageAck> {
    state.ws.send(input).await
}

#[tauri::command]
pub async fn ws_disconnect(
    state: State<'_, AppState>,
    session_id: String,
    code: Option<u16>,
    reason: Option<String>,
) -> AppResult<bool> {
    Ok(state.ws.disconnect(&session_id, code, reason).await)
}

#[tauri::command]
pub async fn ws_list_sessions(state: State<'_, AppState>) -> AppResult<Vec<WsSessionSummary>> {
    Ok(state.ws.list_sessions().await)
}
