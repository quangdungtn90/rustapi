use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::{HeaderName, HeaderValue, USER_AGENT};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message, WebSocketConfig};
use tokio_tungstenite::{Connector, connect_async_tls_with_config};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::http::ResponseHeader;
use crate::security::auth_helper::apply_auth_to_parts;
use crate::security::log_redactor::redact_headers_with_extra;
use crate::security::url_validator::validate_ws_url;
use crate::services::variable_resolver::redact_secrets_in_text;
use crate::websocket::models::{
    DEFAULT_WS_CONNECT_TIMEOUT_MS, MAX_WS_CONNECT_TIMEOUT_MS, MAX_WS_FRAME_BYTES,
    MAX_WS_PREVIEW_BYTES, MAX_WS_SESSIONS, MIN_WS_CONNECT_TIMEOUT_MS, OUTBOUND_CHANNEL_CAPACITY,
    WsCloseInitiator, WsConnectInput, WsDirection, WsEvent, WsFrameKind, WsMessageAck,
    WsPayloadKind, WsSendInput, WsSessionSummary,
};

const DEFAULT_WS_USER_AGENT: &str = concat!("RustAPI/", env!("CARGO_PKG_VERSION"));
const WS_READ_WRITE_BUF_BYTES: usize = 64 * 1024; // 64 KiB for low per-socket RAM footprint
const MAX_CONTROL_FRAME_BYTES: usize = 125;

pub type WsEventSink = Arc<dyn Fn(WsEvent) + Send + Sync>;

/// Resolved connection context passed into `WebSocketManager::connect_with_sink`.
#[derive(Debug, Default, Clone)]
pub struct WsResolvedMeta {
    pub secret_values: Vec<String>,
    pub unresolved_variables: Vec<String>,
}

enum WsControlCmd {
    Send {
        id: String,
        kind: WsFrameKind,
        message: Message,
        text_preview: String,
        size_bytes: u64,
        is_truncated: bool,
        timestamp: String,
    },
    AutoPong(Vec<u8>),
    Close(Option<CloseFrame>),
}

struct WsSessionHandle {
    tx: mpsc::Sender<WsControlCmd>,
    cancel: CancellationToken,
    url_redacted: String,
    connected_at: String,
}

/// Independent asynchronous WebSocket connection manager built on `tokio-tungstenite` + Windows Schannel.
/// Completely decoupled from `crate::http`.
#[derive(Default)]
pub struct WebSocketManager {
    sessions: Arc<RwLock<HashMap<String, WsSessionHandle>>>,
}

impl Debug for WebSocketManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebSocketManager").finish()
    }
}

impl WebSocketManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Connects a WebSocket session, streams all lifecycle & frame events through `sink`,
    /// and maintains independent Tokio reader/writer tasks until disconnected or closed.
    pub async fn connect_with_sink(
        &self,
        mut input: WsConnectInput,
        mut meta: WsResolvedMeta,
        default_verify_tls: bool,
        extra_ca_certs: &[native_tls::Certificate],
        sink: WsEventSink,
    ) -> AppResult<()> {
        let session_id = input.session_id.trim().to_string();
        if session_id.is_empty() {
            return Err(AppError::Validation(
                "WebSocket sessionId cannot be empty".to_string(),
            ));
        }

        // If reconnecting the same tab session, gracefully drop the previous connection first
        let _ = self
            .disconnect(&session_id, Some(1000), Some("Reconnecting".to_string()))
            .await;

        {
            let map = self.sessions.read().await;
            if map.len() >= MAX_WS_SESSIONS {
                return Err(AppError::Validation(format!(
                    "Maximum concurrent WebSocket sessions ({MAX_WS_SESSIONS}) reached. Close an existing session first."
                )));
            }
        }

        // Apply AuthConfig onto handshake headers / query params (respecting explicit header overrides)
        let auth_meta = apply_auth_to_parts(&input.auth, &mut input.headers, &mut input.query_params);
        for val in auth_meta.sensitive_values {
            if !val.is_empty() && !meta.secret_values.iter().any(|s| s == &val) {
                meta.secret_values.push(val);
            }
        }

        // Validate ws:// or wss:// URL and append enabled query parameters
        let validated = validate_ws_url(&input.url)?;
        let mut final_url = validated.url;
        let enabled_params: Vec<(&str, &str)> = input
            .query_params
            .iter()
            .filter(|qp| qp.enabled && !qp.key.trim().is_empty())
            .map(|qp| (qp.key.as_str(), qp.value.as_str()))
            .collect();
        if !enabled_params.is_empty() {
            let mut pairs = final_url.query_pairs_mut();
            for (k, v) in enabled_params {
                pairs.append_pair(k, v);
            }
        }

        let safe_url = redact_secrets_in_text(final_url.as_str(), &meta.secret_values);
        let verify_tls = input.verify_tls.unwrap_or(default_verify_tls);
        let timeout_ms = input
            .timeout_ms
            .unwrap_or(DEFAULT_WS_CONNECT_TIMEOUT_MS)
            .clamp(MIN_WS_CONNECT_TIMEOUT_MS, MAX_WS_CONNECT_TIMEOUT_MS);

        // Build Upgrade HTTP request with custom headers and optional subprotocols
        let mut request = final_url
            .as_str()
            .into_client_request()
            .map_err(|e| AppError::Validation(format!("Invalid WebSocket handshake request: {e}")))?;

        let mut has_user_agent = false;
        for item in &input.headers {
            if !item.enabled {
                continue;
            }
            let key = item.key.trim();
            if key.is_empty() {
                continue;
            }
            let name = HeaderName::from_bytes(key.as_bytes()).map_err(|e| {
                AppError::Validation(format!("Invalid WebSocket header name '{key}': {e}"))
            })?;
            let value = HeaderValue::from_str(&item.value).map_err(|e| {
                AppError::Validation(format!("Invalid WebSocket header value for '{key}': {e}"))
            })?;
            if name == USER_AGENT {
                has_user_agent = true;
            }
            request.headers_mut().append(name, value);
        }

        if !has_user_agent {
            request
                .headers_mut()
                .insert(USER_AGENT, HeaderValue::from_static(DEFAULT_WS_USER_AGENT));
        }

        let clean_subprotocols: Vec<String> = input
            .subprotocols
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !clean_subprotocols.is_empty() {
            let joined = clean_subprotocols.join(", ");
            let val = HeaderValue::from_str(&joined).map_err(|e| {
                AppError::Validation(format!("Invalid Sec-WebSocket-Protocol header: {e}"))
            })?;
            request
                .headers_mut()
                .insert(HeaderName::from_static("sec-websocket-protocol"), val);
        }

        let redacted_log_headers = redact_headers_with_extra(
            input
                .headers
                .iter()
                .filter(|h| h.enabled && !h.key.trim().is_empty())
                .map(|h| (h.key.as_str(), h.value.as_str())),
            &auth_meta.sensitive_headers,
        );
        tracing::info!(
            session_id = %session_id,
            host = final_url.host_str().unwrap_or(""),
            path = final_url.path(),
            verify_tls,
            timeout_ms,
            header_count = redacted_log_headers.len(),
            "Connecting WebSocket session"
        );
        tracing::debug!(
            session_id = %session_id,
            headers = ?redacted_log_headers,
            "Redacted WebSocket handshake headers"
        );

        let connector = build_tls_connector(verify_tls, extra_ca_certs)?;
        let ws_config = WebSocketConfig::default()
            .read_buffer_size(WS_READ_WRITE_BUF_BYTES)
            .write_buffer_size(WS_READ_WRITE_BUF_BYTES)
            .max_message_size(Some(MAX_WS_FRAME_BYTES))
            .max_frame_size(Some(MAX_WS_FRAME_BYTES));

        (sink)(WsEvent::Connecting {
            session_id: session_id.clone(),
            url: safe_url.clone(),
            timestamp: Utc::now().to_rfc3339(),
        });

        let connect_result = timeout(
            Duration::from_millis(timeout_ms),
            connect_async_tls_with_config(request, Some(ws_config), false, Some(connector)),
        )
        .await;

        let (ws_stream, handshake_response) = match connect_result {
            Ok(Ok(pair)) => pair,
            Ok(Err(err)) => {
                let safe_msg =
                    redact_secrets_in_text(&format!("WebSocket handshake failed: {err}"), &meta.secret_values);
                (sink)(WsEvent::Error {
                    session_id: session_id.clone(),
                    code: "WS_CONNECT_ERROR".to_string(),
                    message: safe_msg.clone(),
                    timestamp: Utc::now().to_rfc3339(),
                });
                return Err(AppError::Network(safe_msg));
            }
            Err(_) => {
                let msg = format!("WebSocket connection timed out after {timeout_ms} ms");
                (sink)(WsEvent::Error {
                    session_id: session_id.clone(),
                    code: "TIMEOUT".to_string(),
                    message: msg,
                    timestamp: Utc::now().to_rfc3339(),
                });
                return Err(AppError::Timeout(timeout_ms));
            }
        };

        let negotiated_protocol = handshake_response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let response_headers: Vec<ResponseHeader> = handshake_response
            .headers()
            .iter()
            .map(|(k, v)| ResponseHeader {
                key: k.as_str().to_string(),
                value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
            })
            .collect();

        let connected_at = Utc::now().to_rfc3339();
        let (cmd_tx, mut cmd_rx) = mpsc::channel::<WsControlCmd>(OUTBOUND_CHANNEL_CAPACITY);
        let cancel = CancellationToken::new();

        {
            let mut map = self.sessions.write().await;
            map.insert(
                session_id.clone(),
                WsSessionHandle {
                    tx: cmd_tx.clone(),
                    cancel: cancel.clone(),
                    url_redacted: safe_url.clone(),
                    connected_at: connected_at.clone(),
                },
            );
        }

        (sink)(WsEvent::Connected {
            session_id: session_id.clone(),
            final_url: safe_url,
            protocol: negotiated_protocol,
            response_headers,
            is_insecure_ws: validated.is_insecure_ws,
            security_warning: validated.security_warning,
            unresolved_variables: meta.unresolved_variables,
            timestamp: connected_at,
        });

        let (mut ws_write, mut ws_read) = ws_stream.split();
        let closed_emitted = Arc::new(AtomicBool::new(false));
        let sessions_ref = Arc::clone(&self.sessions);
        let secret_values = Arc::new(meta.secret_values);

        // Writer task: drains outbound commands and sends frames cleanly
        let writer_session_id = session_id.clone();
        let writer_sink = Arc::clone(&sink);
        let writer_cancel = cancel.clone();
        let writer_closed_flag = Arc::clone(&closed_emitted);
        let writer_secrets = Arc::clone(&secret_values);

        let writer_handle = tokio::spawn(async move {
            loop {
                let next_cmd = tokio::select! {
                    biased;
                    () = writer_cancel.cancelled() => {
                        break;
                    }
                    cmd = cmd_rx.recv() => cmd,
                };

                let Some(cmd) = next_cmd else {
                    break;
                };

                match cmd {
                    WsControlCmd::Send {
                        id,
                        kind,
                        message,
                        text_preview,
                        size_bytes,
                        is_truncated,
                        timestamp,
                    } => {
                        if let Err(err) = ws_write.send(message).await {
                            let safe_err = redact_secrets_in_text(
                                &format!("Failed to send WebSocket frame: {err}"),
                                &writer_secrets,
                            );
                            (writer_sink)(WsEvent::Error {
                                session_id: writer_session_id.clone(),
                                code: "WS_SEND_ERROR".to_string(),
                                message: safe_err,
                                timestamp: Utc::now().to_rfc3339(),
                            });
                            writer_cancel.cancel();
                            break;
                        }
                        (writer_sink)(WsEvent::Message {
                            id,
                            session_id: writer_session_id.clone(),
                            direction: WsDirection::Outgoing,
                            kind,
                            text_preview,
                            size_bytes,
                            is_truncated,
                            timestamp,
                        });
                    }
                    WsControlCmd::AutoPong(payload) => {
                        let size_bytes = payload.len() as u64;
                        let (preview, truncated) = preview_binary_or_utf8(&payload);
                        if ws_write.send(Message::Pong(payload.into())).await.is_ok() {
                            (writer_sink)(WsEvent::Message {
                                id: Uuid::now_v7().to_string(),
                                session_id: writer_session_id.clone(),
                                direction: WsDirection::Outgoing,
                                kind: WsFrameKind::Pong,
                                text_preview: preview,
                                size_bytes,
                                is_truncated: truncated,
                                timestamp: Utc::now().to_rfc3339(),
                            });
                        }
                    }
                    WsControlCmd::Close(close_frame) => {
                        let (code, reason) = match &close_frame {
                            Some(cf) => (Some(u16::from(cf.code)), cf.reason.to_string()),
                            None => (Some(1000), String::new()),
                        };
                        let _ = timeout(
                            Duration::from_millis(1_200),
                            ws_write.send(Message::Close(close_frame)),
                        )
                        .await;
                        let _ = timeout(Duration::from_millis(500), ws_write.close()).await;
                        emit_closed_once(
                            &writer_closed_flag,
                            &writer_sink,
                            &writer_session_id,
                            code,
                            reason,
                            WsCloseInitiator::Client,
                        );
                        writer_cancel.cancel();
                        break;
                    }
                }
            }
        });

        // Reader task: receives incoming frames and performs RAII session cleanup on exit
        let reader_session_id = session_id;
        let reader_sink = sink;
        let reader_cancel = cancel;
        let reader_closed_flag = closed_emitted;
        let reader_secrets = secret_values;
        let reader_tx = cmd_tx;

        tokio::spawn(async move {
            loop {
                let next_msg = tokio::select! {
                    biased;
                    () = reader_cancel.cancelled() => {
                        break;
                    }
                    item = ws_read.next() => item,
                };

                let Some(frame_result) = next_msg else {
                    emit_closed_once(
                        &reader_closed_flag,
                        &reader_sink,
                        &reader_session_id,
                        None,
                        "Connection closed by remote server".to_string(),
                        WsCloseInitiator::Server,
                    );
                    break;
                };

                match frame_result {
                    Ok(Message::Text(text)) => {
                        let raw = text.as_str();
                        let size_bytes = raw.len() as u64;
                        let (preview, is_truncated) = truncate_utf8_preview(raw, MAX_WS_PREVIEW_BYTES);
                        (reader_sink)(WsEvent::Message {
                            id: Uuid::now_v7().to_string(),
                            session_id: reader_session_id.clone(),
                            direction: WsDirection::Incoming,
                            kind: WsFrameKind::Text,
                            text_preview: preview,
                            size_bytes,
                            is_truncated,
                            timestamp: Utc::now().to_rfc3339(),
                        });
                    }
                    Ok(Message::Binary(bytes)) => {
                        let size_bytes = bytes.len() as u64;
                        let (preview, is_truncated) = encode_binary_preview(&bytes);
                        (reader_sink)(WsEvent::Message {
                            id: Uuid::now_v7().to_string(),
                            session_id: reader_session_id.clone(),
                            direction: WsDirection::Incoming,
                            kind: WsFrameKind::Binary,
                            text_preview: preview,
                            size_bytes,
                            is_truncated,
                            timestamp: Utc::now().to_rfc3339(),
                        });
                    }
                    Ok(Message::Ping(payload)) => {
                        let size_bytes = payload.len() as u64;
                        let (preview, is_truncated) = preview_binary_or_utf8(&payload);
                        (reader_sink)(WsEvent::Message {
                            id: Uuid::now_v7().to_string(),
                            session_id: reader_session_id.clone(),
                            direction: WsDirection::Incoming,
                            kind: WsFrameKind::Ping,
                            text_preview: preview,
                            size_bytes,
                            is_truncated,
                            timestamp: Utc::now().to_rfc3339(),
                        });
                        // Explicitly respond with Pong so split writer flushes promptly
                        let _ = reader_tx.try_send(WsControlCmd::AutoPong(payload.to_vec()));
                    }
                    Ok(Message::Pong(payload)) => {
                        let size_bytes = payload.len() as u64;
                        let (preview, is_truncated) = preview_binary_or_utf8(&payload);
                        (reader_sink)(WsEvent::Message {
                            id: Uuid::now_v7().to_string(),
                            session_id: reader_session_id.clone(),
                            direction: WsDirection::Incoming,
                            kind: WsFrameKind::Pong,
                            text_preview: preview,
                            size_bytes,
                            is_truncated,
                            timestamp: Utc::now().to_rfc3339(),
                        });
                    }
                    Ok(Message::Close(close_frame)) => {
                        let (code, reason) = match close_frame {
                            Some(cf) => (Some(u16::from(cf.code)), cf.reason.to_string()),
                            None => (Some(1000), String::new()),
                        };
                        emit_closed_once(
                            &reader_closed_flag,
                            &reader_sink,
                            &reader_session_id,
                            code,
                            reason,
                            WsCloseInitiator::Server,
                        );
                        break;
                    }
                    Ok(Message::Frame(_)) => {}
                    Err(err) => {
                        let safe_err = redact_secrets_in_text(
                            &format!("WebSocket read error: {err}"),
                            &reader_secrets,
                        );
                        (reader_sink)(WsEvent::Error {
                            session_id: reader_session_id.clone(),
                            code: "WS_READ_ERROR".to_string(),
                            message: safe_err.clone(),
                            timestamp: Utc::now().to_rfc3339(),
                        });
                        emit_closed_once(
                            &reader_closed_flag,
                            &reader_sink,
                            &reader_session_id,
                            None,
                            safe_err,
                            WsCloseInitiator::Error,
                        );
                        break;
                    }
                }
            }

            // Cleanup: stop writer task and remove session handle
            reader_cancel.cancel();
            let _ = writer_handle.await;
            {
                let mut map = sessions_ref.write().await;
                map.remove(&reader_session_id);
            }
            emit_closed_once(
                &reader_closed_flag,
                &reader_sink,
                &reader_session_id,
                Some(1000),
                String::new(),
                WsCloseInitiator::Client,
            );
        });

        Ok(())
    }

    /// Sends a Text, Base64-encoded Binary, or Ping frame over an active WebSocket session.
    pub async fn send(&self, input: WsSendInput) -> AppResult<WsMessageAck> {
        let session_id = input.session_id.trim();
        let tx = {
            let map = self.sessions.read().await;
            map.get(session_id).map(|h| h.tx.clone())
        }
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "WebSocket session '{session_id}' is not connected"
            ))
        })?;

        let id = Uuid::now_v7().to_string();
        let timestamp = Utc::now().to_rfc3339();

        let (kind, message, text_preview, size_bytes, is_truncated) = match input.kind {
            WsPayloadKind::Text => {
                if input.payload.len() > MAX_WS_FRAME_BYTES {
                    return Err(AppError::Validation(format!(
                        "Message exceeds maximum frame limit of {} MiB",
                        MAX_WS_FRAME_BYTES / (1024 * 1024)
                    )));
                }
                let size_bytes = input.payload.len() as u64;
                let (preview, truncated) = truncate_utf8_preview(&input.payload, MAX_WS_PREVIEW_BYTES);
                (
                    WsFrameKind::Text,
                    Message::Text(input.payload.into()),
                    preview,
                    size_bytes,
                    truncated,
                )
            }
            WsPayloadKind::BinaryBase64 => {
                let cleaned: String = input.payload.chars().filter(|c| !c.is_whitespace()).collect();
                let decoded = BASE64_STANDARD.decode(&cleaned).map_err(|e| {
                    AppError::Validation(format!("Invalid Base64 binary payload: {e}"))
                })?;
                if decoded.len() > MAX_WS_FRAME_BYTES {
                    return Err(AppError::Validation(format!(
                        "Binary payload exceeds maximum frame limit of {} MiB",
                        MAX_WS_FRAME_BYTES / (1024 * 1024)
                    )));
                }
                let size_bytes = decoded.len() as u64;
                let (preview, truncated) = encode_binary_preview(&decoded);
                (
                    WsFrameKind::Binary,
                    Message::Binary(decoded.into()),
                    preview,
                    size_bytes,
                    truncated,
                )
            }
            WsPayloadKind::Ping => {
                let payload_bytes = input.payload.into_bytes();
                if payload_bytes.len() > MAX_CONTROL_FRAME_BYTES {
                    return Err(AppError::Validation(format!(
                        "WebSocket Ping payload cannot exceed {MAX_CONTROL_FRAME_BYTES} bytes (RFC 6455)"
                    )));
                }
                let size_bytes = payload_bytes.len() as u64;
                let (preview, truncated) = preview_binary_or_utf8(&payload_bytes);
                (
                    WsFrameKind::Ping,
                    Message::Ping(payload_bytes.into()),
                    preview,
                    size_bytes,
                    truncated,
                )
            }
        };

        tx.send(WsControlCmd::Send {
            id: id.clone(),
            kind,
            message,
            text_preview,
            size_bytes,
            is_truncated,
            timestamp: timestamp.clone(),
        })
        .await
        .map_err(|_| AppError::Network("WebSocket connection is already closed".to_string()))?;

        Ok(WsMessageAck {
            id,
            size_bytes,
            timestamp,
        })
    }

    /// Gracefully closes an active WebSocket session with an RFC 6455 CloseFrame.
    pub async fn disconnect(
        &self,
        session_id: &str,
        code: Option<u16>,
        reason: Option<String>,
    ) -> bool {
        let handle = {
            let mut map = self.sessions.write().await;
            map.remove(session_id.trim())
        };

        let Some(handle) = handle else {
            return false;
        };

        let close_code = CloseCode::from(code.unwrap_or(1000));
        let mut close_reason = reason.unwrap_or_default();
        // RFC 6455: close frame payload (2-byte code + UTF-8 reason) must be <= 125 bytes
        if close_reason.len() > MAX_CONTROL_FRAME_BYTES - 2 {
            let (trimmed, _) = truncate_utf8_preview(&close_reason, MAX_CONTROL_FRAME_BYTES - 2);
            close_reason = trimmed;
        }
        let close_frame = Some(CloseFrame {
            code: close_code,
            reason: close_reason.into(),
        });

        if handle.tx.try_send(WsControlCmd::Close(close_frame)).is_err() {
            handle.cancel.cancel();
        }
        true
    }

    /// Lists all currently open WebSocket sessions (with redacted URLs).
    pub async fn list_sessions(&self) -> Vec<WsSessionSummary> {
        let map = self.sessions.read().await;
        map.iter()
            .map(|(id, h)| WsSessionSummary {
                session_id: id.clone(),
                url: h.url_redacted.clone(),
                connected_at: h.connected_at.clone(),
            })
            .collect()
    }

    pub async fn active_session_count(&self) -> usize {
        self.sessions.read().await.len()
    }

    /// Gracefully disconnects all active WebSocket sessions (called on application exit).
    pub async fn disconnect_all(&self) {
        let handles: Vec<WsSessionHandle> = {
            let mut map = self.sessions.write().await;
            map.drain().map(|(_, h)| h).collect()
        };
        for handle in handles {
            let close_frame = Some(CloseFrame {
                code: CloseCode::Normal,
                reason: "Application closing".into(),
            });
            if handle.tx.try_send(WsControlCmd::Close(close_frame)).is_err() {
                handle.cancel.cancel();
            }
        }
    }
}

fn emit_closed_once(
    flag: &AtomicBool,
    sink: &WsEventSink,
    session_id: &str,
    code: Option<u16>,
    reason: String,
    initiated_by: WsCloseInitiator,
) {
    if !flag.swap(true, Ordering::SeqCst) {
        (sink)(WsEvent::Closed {
            session_id: session_id.to_string(),
            code,
            reason,
            initiated_by,
            timestamp: Utc::now().to_rfc3339(),
        });
    }
}

fn build_tls_connector(
    verify_tls: bool,
    extra_ca_certs: &[native_tls::Certificate],
) -> AppResult<Connector> {
    let mut builder = native_tls::TlsConnector::builder();
    builder.danger_accept_invalid_certs(!verify_tls);
    builder.danger_accept_invalid_hostnames(!verify_tls);
    for cert in extra_ca_certs {
        builder.add_root_certificate(cert.clone());
    }
    let tls = builder
        .build()
        .map_err(|e| AppError::Internal(format!("Failed to initialize WebSocket TLS connector: {e}")))?;
    Ok(Connector::NativeTls(tls))
}

fn truncate_utf8_preview(input: &str, max_bytes: usize) -> (String, bool) {
    if input.len() <= max_bytes {
        return (input.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    (input[..end].to_string(), true)
}

fn encode_binary_preview(bytes: &[u8]) -> (String, bool) {
    if bytes.len() <= MAX_WS_PREVIEW_BYTES {
        (BASE64_STANDARD.encode(bytes), false)
    } else {
        (BASE64_STANDARD.encode(&bytes[..MAX_WS_PREVIEW_BYTES]), true)
    }
}

fn preview_binary_or_utf8(bytes: &[u8]) -> (String, bool) {
    if bytes.is_empty() {
        return (String::new(), false);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => truncate_utf8_preview(text, MAX_WS_PREVIEW_BYTES),
        Err(_) => encode_binary_preview(bytes),
    }
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;
    use tokio::sync::mpsc::unbounded_channel;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    use super::*;
    use crate::models::http::{ApiKeyLocation, AuthConfig, KeyValueItem};
    use crate::security::log_redactor::REDACTED_VALUE;

    async fn spawn_echo_ws_server() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind ws");
        let addr = listener.local_addr().expect("addr");

        let handle = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut captured_auth = String::new();
                    let mut captured_uri = String::new();

                    #[allow(clippy::result_large_err)]
                    let callback = |req: &Request, mut resp: Response| {
                        captured_uri = req.uri().to_string();
                        if let Some(auth) = req.headers().get("authorization") {
                            captured_auth = auth.to_str().unwrap_or("").to_string();
                        }
                        if let Some(proto) = req.headers().get("sec-websocket-protocol") {
                            let first = proto
                                .to_str()
                                .unwrap_or("")
                                .split(',')
                                .next()
                                .unwrap_or("")
                                .trim();
                            if !first.is_empty()
                                && let Ok(val) = HeaderValue::from_str(first)
                            {
                                resp.headers_mut().insert("sec-websocket-protocol", val);
                            }
                        }
                        resp.headers_mut()
                            .insert("x-ws-mock", HeaderValue::from_static("ready"));
                        Ok(resp)
                    };

                    let Ok(mut ws) = accept_hdr_async(stream, callback).await else {
                        return;
                    };

                    // Immediately send handshake metadata message for verification
                    let greeting = serde_json::json!({
                        "uri": captured_uri,
                        "auth": captured_auth,
                    })
                    .to_string();
                    let _ = ws.send(Message::Text(greeting.into())).await;

                    while let Some(Ok(msg)) = ws.next().await {
                        match msg {
                            Message::Text(t) => {
                                let reply = format!("echo:{t}");
                                if ws.send(Message::Text(reply.into())).await.is_err() {
                                    break;
                                }
                            }
                            Message::Binary(b) => {
                                if ws.send(Message::Binary(b)).await.is_err() {
                                    break;
                                }
                            }
                            Message::Ping(p) => {
                                let _ = ws.send(Message::Pong(p)).await;
                            }
                            Message::Close(frame) => {
                                let _ = ws.send(Message::Close(frame)).await;
                                break;
                            }
                            _ => {}
                        }
                    }
                });
            }
        });

        (format!("ws://{addr}"), handle)
    }

    #[tokio::test]
    async fn connects_sends_receives_text_binary_ping_and_scrubs_secrets() {
        let (ws_base, server) = spawn_echo_ws_server().await;
        let manager = WebSocketManager::new();
        let (ev_tx, mut ev_rx) = unbounded_channel::<WsEvent>();
        let sink: WsEventSink = Arc::new(move |ev| {
            let _ = ev_tx.send(ev);
        });

        let input = WsConnectInput {
            session_id: "ws-1".to_string(),
            url: format!("{ws_base}/live"),
            query_params: vec![],
            headers: vec![KeyValueItem {
                key: "X-Client".to_string(),
                value: "rustapi-test".to_string(),
                enabled: true,
            }],
            auth: AuthConfig::ApiKey {
                key: "token".to_string(),
                value: "super-ws-secret-999".to_string(),
                add_to: ApiKeyLocation::Query,
            },
            subprotocols: vec!["chat.v1".to_string(), "json".to_string()],
            verify_tls: Some(true),
            timeout_ms: Some(5_000),
        };

        let meta = WsResolvedMeta {
            secret_values: vec!["super-ws-secret-999".to_string()],
            unresolved_variables: vec!["missing_var".to_string()],
        };

        manager
            .connect_with_sink(input, meta, true, &[], sink)
            .await
            .expect("connect succeeds");

        // 1. Expect Connecting -> Connected (with secret scrubbed from URL!)
        let ev1 = timeout(Duration::from_secs(2), ev_rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(ev1, WsEvent::Connecting { .. }));

        let ev2 = timeout(Duration::from_secs(2), ev_rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev2 {
            WsEvent::Connected {
                final_url,
                protocol,
                response_headers,
                is_insecure_ws,
                unresolved_variables,
                ..
            } => {
                assert!(!final_url.contains("super-ws-secret-999"));
                assert!(final_url.contains(REDACTED_VALUE));
                assert_eq!(protocol.as_deref(), Some("chat.v1"));
                assert!(!is_insecure_ws);
                assert_eq!(unresolved_variables, vec!["missing_var".to_string()]);
                assert!(
                    response_headers
                        .iter()
                        .any(|h| h.key.eq_ignore_ascii_case("x-ws-mock") && h.value == "ready")
                );
            }
            other => panic!("expected Connected, got {other:?}"),
        }

        // 2. Greeting from server confirms actual query secret arrived on wire
        let ev_greet = timeout(Duration::from_secs(2), ev_rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev_greet {
            WsEvent::Message {
                direction,
                kind,
                text_preview,
                ..
            } => {
                assert_eq!(direction, WsDirection::Incoming);
                assert_eq!(kind, WsFrameKind::Text);
                assert!(text_preview.contains("token=super-ws-secret-999"));
            }
            other => panic!("expected greeting message, got {other:?}"),
        }

        // 3. Send Text message and expect outgoing + echoed incoming
        let ack = manager
            .send(WsSendInput {
                session_id: "ws-1".to_string(),
                kind: WsPayloadKind::Text,
                payload: "hello rustapi".to_string(),
            })
            .await
            .expect("send text");
        assert_eq!(ack.size_bytes, 13);

        let mut saw_out_text = false;
        let mut saw_in_echo = false;
        for _ in 0..4 {
            let ev = timeout(Duration::from_secs(2), ev_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let WsEvent::Message {
                direction,
                kind,
                text_preview,
                ..
            } = ev
            {
                if direction == WsDirection::Outgoing
                    && kind == WsFrameKind::Text
                    && text_preview == "hello rustapi"
                {
                    saw_out_text = true;
                }
                if direction == WsDirection::Incoming
                    && kind == WsFrameKind::Text
                    && text_preview == "echo:hello rustapi"
                {
                    saw_in_echo = true;
                }
            }
            if saw_out_text && saw_in_echo {
                break;
            }
        }
        assert!(saw_out_text && saw_in_echo);

        // 4. Send Binary (Base64) and Ping
        let raw_bin = b"\x01\x02\x03\xff";
        let bin_b64 = BASE64_STANDARD.encode(raw_bin);
        let bin_ack = manager
            .send(WsSendInput {
                session_id: "ws-1".to_string(),
                kind: WsPayloadKind::BinaryBase64,
                payload: bin_b64.clone(),
            })
            .await
            .expect("send binary");
        assert_eq!(bin_ack.size_bytes, 4);

        manager
            .send(WsSendInput {
                session_id: "ws-1".to_string(),
                kind: WsPayloadKind::Ping,
                payload: "hb".to_string(),
            })
            .await
            .expect("send ping");

        let mut saw_in_bin = false;
        let mut saw_in_pong = false;
        for _ in 0..8 {
            let ev = timeout(Duration::from_secs(2), ev_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let WsEvent::Message {
                direction,
                kind,
                text_preview,
                ..
            } = ev
            {
                if direction == WsDirection::Incoming
                    && kind == WsFrameKind::Binary
                    && text_preview == bin_b64
                {
                    saw_in_bin = true;
                }
                if direction == WsDirection::Incoming
                    && kind == WsFrameKind::Pong
                    && text_preview == "hb"
                {
                    saw_in_pong = true;
                }
            }
            if saw_in_bin && saw_in_pong {
                break;
            }
        }
        assert!(saw_in_bin && saw_in_pong);

        // 5. List active sessions & graceful disconnect
        let active = manager.list_sessions().await;
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].session_id, "ws-1");
        assert!(!active[0].url.contains("super-ws-secret-999"));

        assert!(
            manager
                .disconnect("ws-1", Some(1000), Some("Done".to_string()))
                .await
        );
        assert!(manager.list_sessions().await.is_empty());

        // Expect Closed event
        let mut saw_closed = false;
        for _ in 0..5 {
            if let Ok(Some(ev)) = timeout(Duration::from_secs(2), ev_rx.recv()).await
                && matches!(ev, WsEvent::Closed { .. })
            {
                saw_closed = true;
                break;
            }
        }
        assert!(saw_closed);

        server.abort();
    }

    #[test]
    fn truncates_multibyte_utf8_preview_safely() {
        let text = "Xin chào thế giới";
        let (preview, truncated) = truncate_utf8_preview(text, 7);
        assert!(truncated);
        assert!(preview.len() <= 7);
        assert_eq!(preview, "Xin ch");
    }
}
