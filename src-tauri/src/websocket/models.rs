use serde::{Deserialize, Serialize};

use crate::models::http::{AuthConfig, KeyValueItem, ResponseHeader};

pub const MAX_WS_SESSIONS: usize = 16;
pub const MAX_WS_FRAME_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
pub const MAX_WS_PREVIEW_BYTES: usize = 256 * 1024; // 256 KiB IPC preview cap
pub const OUTBOUND_CHANNEL_CAPACITY: usize = 128;
pub const DEFAULT_WS_CONNECT_TIMEOUT_MS: u64 = 15_000;
pub const MIN_WS_CONNECT_TIMEOUT_MS: u64 = 1_000;
pub const MAX_WS_CONNECT_TIMEOUT_MS: u64 = 120_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsConnectInput {
    pub session_id: String,
    pub url: String,
    #[serde(default)]
    pub query_params: Vec<KeyValueItem>,
    #[serde(default)]
    pub headers: Vec<KeyValueItem>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub subprotocols: Vec<String>,
    /// Defaults to `true` (TLS verification ON unless explicitly disabled).
    #[serde(default)]
    pub verify_tls: Option<bool>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WsPayloadKind {
    #[default]
    Text,
    BinaryBase64,
    Ping,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsSendInput {
    pub session_id: String,
    #[serde(default)]
    pub kind: WsPayloadKind,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsMessageAck {
    pub id: String,
    pub size_bytes: u64,
    pub timestamp: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WsDirection {
    Incoming,
    Outgoing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WsFrameKind {
    Text,
    Binary,
    Ping,
    Pong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WsCloseInitiator {
    Client,
    Server,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsSessionSummary {
    pub session_id: String,
    pub url: String,
    pub connected_at: String,
}

/// Real-time WebSocket lifecycle and message events streamed over `tauri::ipc::Channel<WsEvent>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WsEvent {
    Connecting {
        session_id: String,
        url: String,
        timestamp: String,
    },
    Connected {
        session_id: String,
        final_url: String,
        protocol: Option<String>,
        response_headers: Vec<ResponseHeader>,
        is_insecure_ws: bool,
        security_warning: Option<String>,
        unresolved_variables: Vec<String>,
        timestamp: String,
    },
    Message {
        id: String,
        session_id: String,
        direction: WsDirection,
        kind: WsFrameKind,
        text_preview: String,
        size_bytes: u64,
        is_truncated: bool,
        timestamp: String,
    },
    Closed {
        session_id: String,
        code: Option<u16>,
        reason: String,
        initiated_by: WsCloseInitiator,
        timestamp: String,
    },
    Error {
        session_id: String,
        code: String,
        message: String,
        timestamp: String,
    },
}
