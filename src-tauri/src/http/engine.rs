use std::collections::HashMap;
use std::error::Error as StdError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{
    CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue, LOCATION, USER_AGENT,
};
use tokio::fs::File;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::http::body_builder::{TransferProgressSink, apply_request_body};
use crate::http::client_manager::{ClientProfile, HttpClientManager};
use crate::http::redirect_policy::{
    RedirectOutcome, evaluate_redirect, strip_body_headers, strip_sensitive_headers_with_extra,
};
use crate::http::response_reader::read_response_stream;
use crate::models::http::{
    DownloadProgressEvent, DownloadResponseOutput, HttpRequestInput, HttpResponseOutput,
    HttpTransferProgressEvent, RequestBody, SseStreamEvent, SseStreamSummary,
};
use crate::models::network::ResolvedProxyConfig;
use crate::models::settings::{
    AppSettings, MAX_ALLOWED_REDIRECTS, MAX_PREVIEW_BYTES, MAX_TIMEOUT_MS, MIN_PREVIEW_BYTES,
    MIN_TIMEOUT_MS,
};
use crate::security::log_redactor::redact_headers_with_extra;
use crate::security::url_validator::validate_http_url;

const DEFAULT_USER_AGENT: &str = concat!("RustAPI/", env!("CARGO_PKG_VERSION"));
const DOWNLOAD_WRITER_BUF_BYTES: usize = 64 * 1024; // 64 KiB buffered disk write
const DOWNLOAD_PROGRESS_INTERVAL: Duration = Duration::from_millis(80);
const DOWNLOAD_PROGRESS_MIN_BYTES_DELTA: u64 = 256 * 1024; // 256 KiB

pub type DownloadProgressSink = Arc<dyn Fn(DownloadProgressEvent) + Send + Sync>;
pub type SseEventSink = Arc<dyn Fn(SseStreamEvent) + Send + Sync>;

/// Resolved proxy & custom CA certificate context injected into `HttpEngine` per execution.
#[derive(Debug, Default, Clone)]
pub struct NetworkExecutionContext {
    pub proxy: Option<ResolvedProxyConfig>,
    pub ca_pems: Vec<String>,
    pub ca_fingerprint: String,
}

/// Thread-safe registry of in-flight HTTP request cancellation tokens.
#[derive(Debug, Default, Clone)]
pub struct CancellationRegistry {
    active: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl CancellationRegistry {
    pub fn register(&self, execution_id: String) -> (CancellationToken, CancelGuard) {
        let token = CancellationToken::new();
        if let Ok(mut map) = self.active.lock() {
            map.insert(execution_id.clone(), token.clone());
        }
        let guard = CancelGuard {
            execution_id,
            active: Arc::clone(&self.active),
        };
        (token, guard)
    }

    /// Cancels an active execution if found. Returns `true` if a running request was signalled.
    pub fn cancel(&self, execution_id: &str) -> bool {
        if let Ok(map) = self.active.lock()
            && let Some(token) = map.get(execution_id)
        {
            token.cancel();
            return true;
        }
        false
    }

    pub fn active_count(&self) -> usize {
        self.active.lock().map(|m| m.len()).unwrap_or(0)
    }
}

/// RAII drop guard ensuring completed/failed requests always remove their token from the registry.
pub struct CancelGuard {
    execution_id: String,
    active: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.active.lock() {
            map.remove(&self.execution_id);
        }
    }
}

/// High-performance asynchronous HTTP Engine built on pooled `reqwest` clients.
#[derive(Debug)]
pub struct HttpEngine {
    client_manager: HttpClientManager,
    cancellations: CancellationRegistry,
}

struct DispatchedResponse {
    execution_id: String,
    response: reqwest::Response,
    final_url: String,
    redirect_chain: Vec<String>,
    is_insecure_http: bool,
    security_warning: Option<String>,
    started_at: Instant,
    deadline: Instant,
    timeout_ms: u64,
    ttfb_ms: u64,
    cancel_token: CancellationToken,
    _cancel_guard: CancelGuard,
}

impl HttpEngine {
    pub fn new() -> AppResult<Self> {
        Ok(Self {
            client_manager: HttpClientManager::new()?,
            cancellations: CancellationRegistry::default(),
        })
    }

    pub fn cancel(&self, execution_id: &str) -> bool {
        self.cancellations.cancel(execution_id)
    }

    pub fn invalidate_client_cache(&self) {
        self.client_manager.invalidate_cache();
    }

    pub fn custom_client_cache_len(&self) -> usize {
        self.client_manager.custom_cache_len()
    }

    pub fn active_request_count(&self) -> usize {
        self.cancellations.active_count()
    }

    /// Executes an HTTP request with connection pooling, cross-origin safe redirects,
    /// streaming preview cap, timeout deadline, and instant cancellation support.
    pub async fn execute(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
    ) -> AppResult<HttpResponseOutput> {
        self.execute_with_sensitive_headers(input, defaults, &[]).await
    }

    /// Executes an HTTP request while also treating `extra_sensitive_headers` (e.g., custom API Key
    /// headers injected by `AuthConfig`) as sensitive for both log redaction and cross-origin stripping.
    pub async fn execute_with_sensitive_headers(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        extra_sensitive_headers: &[String],
    ) -> AppResult<HttpResponseOutput> {
        self.execute_with_progress(input, defaults, extra_sensitive_headers, None)
            .await
    }

    /// Executes an HTTP request while streaming lifecycle & transfer progress events to `progress_sink`.
    pub async fn execute_with_progress(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        extra_sensitive_headers: &[String],
        progress_sink: Option<TransferProgressSink>,
    ) -> AppResult<HttpResponseOutput> {
        let fallback_net = NetworkExecutionContext {
            proxy: input
                .settings
                .proxy_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ResolvedProxyConfig::from_custom_url),
            ca_pems: Vec::new(),
            ca_fingerprint: String::new(),
        };
        self.execute_with_network(
            input,
            defaults,
            extra_sensitive_headers,
            &fallback_net,
            progress_sink,
        )
        .await
    }

    /// Executes an HTTP request using an explicit `NetworkExecutionContext` (resolved Proxy Profile + Custom CAs).
    pub async fn execute_with_network(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        extra_sensitive_headers: &[String],
        network: &NetworkExecutionContext,
        progress_sink: Option<TransferProgressSink>,
    ) -> AppResult<HttpResponseOutput> {
        let max_preview_bytes = input
            .settings
            .max_preview_bytes
            .unwrap_or(defaults.max_preview_bytes)
            .clamp(MIN_PREVIEW_BYTES, MAX_PREVIEW_BYTES);

        let dispatched = self
            .send_with_redirects(
                input,
                defaults,
                extra_sensitive_headers,
                network,
                progress_sink.as_ref(),
            )
            .await?;

        if let Some(sink) = &progress_sink {
            (sink)(HttpTransferProgressEvent::HeadersReceived {
                execution_id: dispatched.execution_id.clone(),
                status_code: dispatched.response.status().as_u16(),
                ttfb_ms: dispatched.ttfb_ms,
                content_length: dispatched.response.content_length(),
            });
        }

        let progress_pair = progress_sink
            .as_ref()
            .map(|sink| (dispatched.execution_id.as_str(), sink));

        let read_data = read_response_stream(
            dispatched.response,
            max_preview_bytes,
            dispatched.deadline,
            dispatched.timeout_ms,
            &dispatched.cancel_token,
            progress_pair,
        )
        .await?;

        let total_ms = dispatched.started_at.elapsed().as_millis() as u64;

        Ok(HttpResponseOutput {
            execution_id: dispatched.execution_id,
            status_code: read_data.status_code,
            status_text: read_data.status_text,
            http_version: read_data.http_version,
            final_url: dispatched.final_url,
            redirect_chain: dispatched.redirect_chain,
            headers: read_data.headers,
            cookies: read_data.cookies,
            body: read_data.body,
            binary_preview_data_url: read_data.binary_preview_data_url,
            body_kind: read_data.body_kind,
            content_type: read_data.content_type,
            suggested_filename: read_data.suggested_filename,
            size_bytes: read_data.size_bytes,
            preview_bytes: read_data.preview_bytes,
            is_truncated: read_data.is_truncated,
            is_binary: read_data.is_binary,
            is_insecure_http: dispatched.is_insecure_http,
            security_warning: dispatched.security_warning,
            ttfb_ms: dispatched.ttfb_ms,
            total_ms,
        })
    }

    /// Executes an HTTP request and streams the response body directly to disk chunk-by-chunk
    /// without buffering the entire payload in memory.
    pub async fn download_to_file(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        file_path: &str,
    ) -> AppResult<DownloadResponseOutput> {
        self.download_to_file_with_progress(input, defaults, file_path, &[], None)
            .await
    }

    pub async fn download_to_file_with_sensitive_headers(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        file_path: &str,
        extra_sensitive_headers: &[String],
    ) -> AppResult<DownloadResponseOutput> {
        self.download_to_file_with_progress(
            input,
            defaults,
            file_path,
            extra_sensitive_headers,
            None,
        )
        .await
    }

    /// Streams a full HTTP response directly to disk via a 64 KiB `BufWriter`, emitting throttled
    /// `DownloadProgressEvent` updates and deleting any partial file on cancellation or error.
    pub async fn download_to_file_with_progress(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        file_path: &str,
        extra_sensitive_headers: &[String],
        progress_sink: Option<DownloadProgressSink>,
    ) -> AppResult<DownloadResponseOutput> {
        let fallback_net = NetworkExecutionContext {
            proxy: input
                .settings
                .proxy_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ResolvedProxyConfig::from_custom_url),
            ca_pems: Vec::new(),
            ca_fingerprint: String::new(),
        };
        self.download_to_file_with_network(
            input,
            defaults,
            file_path,
            extra_sensitive_headers,
            &fallback_net,
            progress_sink,
        )
        .await
    }

    pub async fn download_to_file_with_network(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        file_path: &str,
        extra_sensitive_headers: &[String],
        network: &NetworkExecutionContext,
        progress_sink: Option<DownloadProgressSink>,
    ) -> AppResult<DownloadResponseOutput> {
        let dest = file_path.trim();
        if dest.is_empty() {
            return Err(AppError::Validation(
                "Destination file path cannot be empty".to_string(),
            ));
        }

        let mut dispatched = match self
            .send_with_redirects(input, defaults, extra_sensitive_headers, network, None)
            .await
        {
            Ok(d) => d,
            Err(err) => {
                if let Some(sink) = &progress_sink {
                    let exec_id = input
                        .execution_id
                        .clone()
                        .unwrap_or_default();
                    if matches!(err, AppError::Cancelled) {
                        (sink)(DownloadProgressEvent::Cancelled {
                            execution_id: exec_id,
                            bytes_written: 0,
                        });
                    } else {
                        (sink)(DownloadProgressEvent::Failed {
                            execution_id: exec_id,
                            code: err.code().to_string(),
                            message: err.to_string(),
                        });
                    }
                }
                return Err(err);
            }
        };

        let execution_id = dispatched.execution_id.clone();
        let status_code = dispatched.response.status().as_u16();
        let total_bytes = dispatched.response.content_length();
        let content_type = dispatched
            .response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        let file = File::create(dest).await.map_err(|e| {
            let err = AppError::Io(format!("Failed to create output file '{dest}': {e}"));
            if let Some(sink) = &progress_sink {
                (sink)(DownloadProgressEvent::Failed {
                    execution_id: execution_id.clone(),
                    code: err.code().to_string(),
                    message: err.to_string(),
                });
            }
            err
        })?;
        let mut writer = BufWriter::with_capacity(DOWNLOAD_WRITER_BUF_BYTES, file);

        if let Some(sink) = &progress_sink {
            (sink)(DownloadProgressEvent::Started {
                execution_id: execution_id.clone(),
                status_code,
                total_bytes,
                content_type,
            });
        }

        let mut bytes_written: u64 = 0;
        let mut last_reported_bytes: u64 = 0;
        let stream_started = Instant::now();
        let mut last_emit = stream_started;

        loop {
            let next_chunk = tokio::select! {
                biased;
                () = dispatched.cancel_token.cancelled() => {
                    drop(writer);
                    let _ = tokio::fs::remove_file(dest).await;
                    if let Some(sink) = &progress_sink {
                        (sink)(DownloadProgressEvent::Cancelled {
                            execution_id: execution_id.clone(),
                            bytes_written,
                        });
                    }
                    return Err(AppError::Cancelled);
                }
                () = sleep_until(dispatched.deadline) => {
                    drop(writer);
                    let _ = tokio::fs::remove_file(dest).await;
                    let err = AppError::Timeout(dispatched.timeout_ms);
                    if let Some(sink) = &progress_sink {
                        (sink)(DownloadProgressEvent::Failed {
                            execution_id: execution_id.clone(),
                            code: err.code().to_string(),
                            message: err.to_string(),
                        });
                    }
                    return Err(err);
                }
                chunk_res = dispatched.response.chunk() => {
                    match chunk_res {
                        Ok(chunk) => chunk,
                        Err(e) => {
                            drop(writer);
                            let _ = tokio::fs::remove_file(dest).await;
                            let err = AppError::Network(format!("Error streaming response: {e}"));
                            if let Some(sink) = &progress_sink {
                                (sink)(DownloadProgressEvent::Failed {
                                    execution_id: execution_id.clone(),
                                    code: err.code().to_string(),
                                    message: err.to_string(),
                                });
                            }
                            return Err(err);
                        }
                    }
                }
            };

            let Some(chunk) = next_chunk else {
                break;
            };

            if let Err(e) = writer.write_all(&chunk).await {
                drop(writer);
                let _ = tokio::fs::remove_file(dest).await;
                let err = AppError::Io(format!("Failed to write response chunk: {e}"));
                if let Some(sink) = &progress_sink {
                    (sink)(DownloadProgressEvent::Failed {
                        execution_id: execution_id.clone(),
                        code: err.code().to_string(),
                        message: err.to_string(),
                    });
                }
                return Err(err);
            }
            bytes_written = bytes_written.saturating_add(chunk.len() as u64);

            if let Some(sink) = &progress_sink {
                let now = Instant::now();
                let delta = bytes_written.saturating_sub(last_reported_bytes);
                if now.duration_since(last_emit) >= DOWNLOAD_PROGRESS_INTERVAL
                    || delta >= DOWNLOAD_PROGRESS_MIN_BYTES_DELTA
                {
                    let elapsed = now.duration_since(stream_started);
                    let elapsed_ms = elapsed.as_millis() as u64;
                    let secs = elapsed.as_secs_f64();
                    let bytes_per_sec = if secs > 0.001 {
                        (bytes_written as f64 / secs) as u64
                    } else {
                        bytes_written
                    };
                    last_emit = now;
                    last_reported_bytes = bytes_written;
                    (sink)(DownloadProgressEvent::Progress {
                        execution_id: execution_id.clone(),
                        bytes_received: bytes_written,
                        total_bytes,
                        bytes_per_sec,
                        elapsed_ms,
                    });
                }
            }
        }

        if let Err(e) = writer.flush().await {
            drop(writer);
            let _ = tokio::fs::remove_file(dest).await;
            let err = AppError::Io(format!("Failed to flush output file: {e}"));
            if let Some(sink) = &progress_sink {
                (sink)(DownloadProgressEvent::Failed {
                    execution_id: execution_id.clone(),
                    code: err.code().to_string(),
                    message: err.to_string(),
                });
            }
            return Err(err);
        }

        let total_ms = dispatched.started_at.elapsed().as_millis() as u64;

        if let Some(sink) = &progress_sink {
            (sink)(DownloadProgressEvent::Completed {
                execution_id,
                file_path: dest.to_string(),
                status_code,
                bytes_written,
                total_ms,
            });
        }

        Ok(DownloadResponseOutput {
            file_path: dest.to_string(),
            status_code,
            bytes_written,
            total_ms,
        })
    }

    /// Streams a Server-Sent Events (`text/event-stream`) HTTP response live, emitting each
    /// parsed SSE frame over `event_sink` until EOF or cancellation.
    pub async fn stream_sse_with_network(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        extra_sensitive_headers: &[String],
        network: &NetworkExecutionContext,
        event_sink: Option<SseEventSink>,
    ) -> AppResult<SseStreamSummary> {
        let mut dispatched = match self
            .send_with_redirects(input, defaults, extra_sensitive_headers, network, None)
            .await
        {
            Ok(d) => d,
            Err(err) => {
                if let Some(sink) = &event_sink {
                    let exec_id = input.execution_id.clone().unwrap_or_default();
                    if matches!(err, AppError::Cancelled) {
                        (sink)(SseStreamEvent::Cancelled {
                            execution_id: exec_id,
                            event_count: 0,
                            bytes_received: 0,
                        });
                    } else {
                        (sink)(SseStreamEvent::Failed {
                            execution_id: exec_id,
                            code: err.code().to_string(),
                            message: err.to_string(),
                        });
                    }
                }
                return Err(err);
            }
        };

        let execution_id = dispatched.execution_id.clone();
        let status_code = dispatched.response.status().as_u16();
        let content_type = dispatched
            .response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        if let Some(sink) = &event_sink {
            (sink)(SseStreamEvent::Started {
                execution_id: execution_id.clone(),
                status_code,
                content_type,
            });
        }

        let mut bytes_received: u64 = 0;
        let mut event_count: u64 = 0;
        let mut line_buf = String::new();
        let mut cur_event_type = String::new();
        let mut cur_id: Option<String> = None;
        let mut cur_data_lines: Vec<String> = Vec::new();
        const MAX_SSE_LINE_BUF: usize = 512 * 1024;

        let flush_frame = |event_type: &mut String,
                           id: &mut Option<String>,
                           data_lines: &mut Vec<String>,
                           event_count: &mut u64| {
            if data_lines.is_empty() && event_type.is_empty() {
                return;
            }
            *event_count = event_count.saturating_add(1);
            let et = if event_type.is_empty() {
                "message".to_string()
            } else {
                std::mem::take(event_type)
            };
            let eid = id.take();
            let data = data_lines.join("\n");
            data_lines.clear();
            if let Some(sink) = &event_sink {
                (sink)(SseStreamEvent::Event {
                    execution_id: execution_id.clone(),
                    index: *event_count,
                    event_type: et,
                    id: eid,
                    data,
                    elapsed_ms: dispatched.started_at.elapsed().as_millis() as u64,
                });
            }
        };

        loop {
            let next_chunk = tokio::select! {
                biased;
                () = dispatched.cancel_token.cancelled() => {
                    if let Some(sink) = &event_sink {
                        (sink)(SseStreamEvent::Cancelled {
                            execution_id: execution_id.clone(),
                            event_count,
                            bytes_received,
                        });
                    }
                    return Err(AppError::Cancelled);
                }
                chunk_res = dispatched.response.chunk() => {
                    match chunk_res {
                        Ok(chunk) => chunk,
                        Err(e) => {
                            let err = AppError::Network(format!("Error reading SSE stream: {e}"));
                            if let Some(sink) = &event_sink {
                                (sink)(SseStreamEvent::Failed {
                                    execution_id: execution_id.clone(),
                                    code: err.code().to_string(),
                                    message: err.to_string(),
                                });
                            }
                            return Err(err);
                        }
                    }
                }
            };

            let Some(chunk) = next_chunk else {
                break;
            };
            bytes_received = bytes_received.saturating_add(chunk.len() as u64);
            let piece = String::from_utf8_lossy(&chunk);
            if line_buf.len() + piece.len() > MAX_SSE_LINE_BUF {
                line_buf.clear();
            }
            line_buf.push_str(&piece);

            while let Some(nl_idx) = line_buf.find('\n') {
                let mut line = line_buf[..nl_idx].to_string();
                line_buf.drain(..=nl_idx);
                if line.ends_with('\r') {
                    line.pop();
                }

                if line.is_empty() {
                    flush_frame(
                        &mut cur_event_type,
                        &mut cur_id,
                        &mut cur_data_lines,
                        &mut event_count,
                    );
                    continue;
                }

                if line.starts_with(':') {
                    continue; // SSE comment / keep-alive heartbeat
                }

                if let Some((field, raw_val)) = line.split_once(':') {
                    let val = raw_val.strip_prefix(' ').unwrap_or(raw_val);
                    match field {
                        "event" => cur_event_type = val.to_string(),
                        "id" => cur_id = Some(val.to_string()),
                        "data" => cur_data_lines.push(val.to_string()),
                        _ => {}
                    }
                } else {
                    // Non-standard plain chunk line fallback
                    cur_data_lines.push(line);
                }
            }
        }

        // Flush any trailing buffered data on stream EOF
        if !line_buf.trim().is_empty() {
            let trimmed = line_buf.trim_end_matches(['\r', '\n']);
            if let Some(val) = trimmed.strip_prefix("data:") {
                cur_data_lines.push(val.strip_prefix(' ').unwrap_or(val).to_string());
            } else if !trimmed.starts_with(':') {
                cur_data_lines.push(trimmed.to_string());
            }
        }
        flush_frame(
            &mut cur_event_type,
            &mut cur_id,
            &mut cur_data_lines,
            &mut event_count,
        );

        let total_ms = dispatched.started_at.elapsed().as_millis() as u64;
        if let Some(sink) = &event_sink {
            (sink)(SseStreamEvent::Completed {
                execution_id: execution_id.clone(),
                status_code,
                event_count,
                bytes_received,
                total_ms,
            });
        }

        Ok(SseStreamSummary {
            execution_id,
            status_code,
            event_count,
            bytes_received,
            total_ms,
        })
    }

    async fn send_with_redirects(
        &self,
        input: &HttpRequestInput,
        defaults: &AppSettings,
        extra_sensitive_headers: &[String],
        network: &NetworkExecutionContext,
        progress_sink: Option<&TransferProgressSink>,
    ) -> AppResult<DispatchedResponse> {
        let execution_id = input
            .execution_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| Uuid::now_v7().to_string());

        let (cancel_token, cancel_guard) = self.cancellations.register(execution_id.clone());

        // 1. Validate URL and append enabled query parameters (avoiding stray '?' when none enabled)
        let validated = validate_http_url(&input.url)?;
        let mut current_url = validated.url;
        let mut is_insecure_http = validated.is_insecure_http;
        let mut security_warning = validated.security_warning;

        let enabled_params: Vec<(&str, &str)> = input
            .query_params
            .iter()
            .filter(|qp| qp.enabled && !qp.key.trim().is_empty())
            .map(|qp| (qp.key.as_str(), qp.value.as_str()))
            .collect();
        if !enabled_params.is_empty() {
            let mut pairs = current_url.query_pairs_mut();
            for (k, v) in enabled_params {
                pairs.append_pair(k, v);
            }
        }

        // 2. Resolve effective settings with strict security & resource bounds
        let timeout_ms = input
            .settings
            .timeout_ms
            .unwrap_or(defaults.default_timeout_ms)
            .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
        let max_redirects = input
            .settings
            .max_redirects
            .unwrap_or(defaults.max_redirects)
            .min(MAX_ALLOWED_REDIRECTS);
        let verify_tls = input.settings.verify_tls.unwrap_or(defaults.verify_tls);

        // 3. Build validated headers (sensitive values are never logged)
        let mut current_headers = build_header_map(&input.headers)?;
        if !current_headers.contains_key(USER_AGENT) {
            current_headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
        }

        // Safe redacted logging
        let redacted_for_log = redact_headers_with_extra(
            input
                .headers
                .iter()
                .filter(|h| h.enabled && !h.key.trim().is_empty())
                .map(|h| (h.key.as_str(), h.value.as_str())),
            extra_sensitive_headers,
        );
        tracing::info!(
            execution_id = %execution_id,
            method = input.method.as_str(),
            host = current_url.host_str().unwrap_or(""),
            path = current_url.path(),
            verify_tls,
            timeout_ms,
            header_count = redacted_for_log.len(),
            "Executing HTTP request"
        );
        tracing::debug!(
            execution_id = %execution_id,
            headers = ?redacted_for_log,
            "Redacted request headers"
        );

        // 4. Acquire pooled client matching TLS/Custom-CA/Proxy profile
        let profile = ClientProfile {
            verify_tls,
            proxy: network.proxy.clone(),
            ca_fingerprint: network.ca_fingerprint.clone(),
        };
        let client = self.client_manager.get_client(&profile, &network.ca_pems)?;

        if let Some(sink) = progress_sink {
            (sink)(HttpTransferProgressEvent::Connecting {
                execution_id: execution_id.clone(),
            });
        }

        // 5. Execute request & explicit safe redirect loop under single deadline
        let started_at = Instant::now();
        let deadline = started_at + Duration::from_millis(timeout_ms);
        let mut current_method = input.method.to_reqwest();
        let mut current_body = input.body.clone();
        let mut redirect_chain: Vec<String> = Vec::new();
        let mut hops_done: u32 = 0;

        let (final_response, ttfb_ms) = loop {
            if cancel_token.is_cancelled() {
                return Err(AppError::Cancelled);
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or(AppError::Timeout(timeout_ms))?;

            let has_explicit_ct = current_headers.contains_key(CONTENT_TYPE);
            let has_explicit_cl = current_headers.contains_key(CONTENT_LENGTH);
            let builder = client
                .request(current_method.clone(), current_url.clone())
                .headers(current_headers.clone())
                .timeout(remaining);
            let upload_pair = progress_sink.map(|sink| (execution_id.as_str(), sink));
            let builder = apply_request_body(
                builder,
                &current_body,
                has_explicit_ct,
                has_explicit_cl,
                upload_pair,
            )
            .await?;

            let response = tokio::select! {
                biased;
                () = cancel_token.cancelled() => {
                    return Err(AppError::Cancelled);
                }
                () = sleep_until(deadline) => {
                    return Err(AppError::Timeout(timeout_ms));
                }
                res = builder.send() => {
                    res.map_err(|e| map_reqwest_error(e, timeout_ms))?
                }
            };

            let hop_ttfb_ms = started_at.elapsed().as_millis() as u64;

            if input.settings.follow_redirects {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok());

                match evaluate_redirect(
                    response.status(),
                    location,
                    &current_url,
                    &current_method,
                    hops_done,
                    max_redirects,
                )? {
                    RedirectOutcome::Follow {
                        next_url,
                        next_method,
                        drop_body,
                        strip_credentials,
                    } => {
                        redirect_chain.push(current_url.to_string());
                        hops_done += 1;

                        if strip_credentials {
                            strip_sensitive_headers_with_extra(
                                &mut current_headers,
                                extra_sensitive_headers,
                            );
                            tracing::debug!(
                                execution_id = %execution_id,
                                hop = hops_done,
                                "Stripped sensitive headers on cross-origin redirect"
                            );
                        }
                        if drop_body {
                            current_body = RequestBody::None;
                            strip_body_headers(&mut current_headers);
                        }

                        // Re-evaluate insecure HTTP warning if redirected onto remote plaintext HTTP
                        if let Ok(next_validated) = validate_http_url(next_url.as_str())
                            && next_validated.is_insecure_http
                        {
                            is_insecure_http = true;
                            security_warning = next_validated.security_warning;
                        }

                        current_url = next_url;
                        current_method = next_method;
                        drop(response);
                        continue;
                    }
                    RedirectOutcome::Stop => break (response, hop_ttfb_ms),
                }
            } else {
                break (response, hop_ttfb_ms);
            }
        };

        Ok(DispatchedResponse {
            execution_id,
            response: final_response,
            final_url: current_url.to_string(),
            redirect_chain,
            is_insecure_http,
            security_warning,
            started_at,
            deadline,
            timeout_ms,
            ttfb_ms,
            cancel_token,
            _cancel_guard: cancel_guard,
        })
    }
}

fn build_header_map(items: &[crate::models::http::KeyValueItem]) -> AppResult<HeaderMap> {
    let mut map = HeaderMap::new();
    for item in items {
        if !item.enabled {
            continue;
        }
        let key = item.key.trim();
        if key.is_empty() {
            continue;
        }
        let name = HeaderName::from_bytes(key.as_bytes())
            .map_err(|e| AppError::Validation(format!("Invalid header name '{key}': {e}")))?;
        let value = HeaderValue::from_str(&item.value).map_err(|e| {
            AppError::Validation(format!("Invalid header value for '{key}': {e}"))
        })?;
        map.append(name, value);
    }
    Ok(map)
}

fn map_reqwest_error(err: reqwest::Error, timeout_ms: u64) -> AppError {
    if err.is_timeout() {
        return AppError::Timeout(timeout_ms);
    }

    let mut cause_chain = Vec::new();
    let mut current: Option<&dyn StdError> = err.source();
    while let Some(src) = current {
        let msg = src.to_string();
        if !msg.is_empty() && !cause_chain.contains(&msg) {
            cause_chain.push(msg);
        }
        current = src.source();
    }

    let prefix = if err.is_connect() {
        "Connection failed"
    } else if err.is_builder() {
        "Request configuration error"
    } else if err.is_decode() {
        "Failed to decode response"
    } else {
        "HTTP request failed"
    };

    if cause_chain.is_empty() {
        AppError::Network(format!("{prefix}: {err}"))
    } else {
        AppError::Network(format!("{prefix}: {}", cause_chain.join(" -> ")))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::models::http::{
        AuthConfig, FormDataItem, HttpMethod, KeyValueItem, RequestBody, RequestSettings,
        ResponseBodyKind,
    };

    /// Spawns a minimal local HTTP/1.1 mock server on `127.0.0.1:0` and returns its base URL.
    async fn spawn_mock_server<F, Fut>(handler: F) -> (String, tokio::task::JoinHandle<()>)
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Vec<u8>> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
        let addr = listener.local_addr().expect("local addr");
        let handler = Arc::new(handler);

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    // Read headers first
                    let mut header_end = None;
                    while header_end.is_none() {
                        let Ok(n) = socket.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        raw.extend_from_slice(&buf[..n]);
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                        }
                    }

                    // If Content-Length is present, read the full request body
                    if let Some(end) = header_end {
                        let headers_str = String::from_utf8_lossy(&raw[..end]).to_string();
                        let content_len: usize = headers_str
                            .lines()
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);

                        while raw.len() < end + content_len {
                            let Ok(n) = socket.read(&mut buf).await else {
                                break;
                            };
                            if n == 0 {
                                break;
                            }
                            raw.extend_from_slice(&buf[..n]);
                        }
                    }

                    let req_text = String::from_utf8_lossy(&raw).into_owned();
                    let resp_bytes = handler(req_text).await;
                    let _ = socket.write_all(&resp_bytes).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn executes_get_with_query_params_headers_json_and_cookies() {
        let (base_url, server) = spawn_mock_server(|req| async move {
            let first_line = req.lines().next().unwrap_or("");
            let body = serde_json::json!({
                "requestLine": first_line,
                "hasCustomHeader": req.to_ascii_lowercase().contains("x-test-flag: enabled")
            })
            .to_string();

            format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: application/json\r\n\
                 Set-Cookie: sid=xyz789; Path=/; HttpOnly; SameSite=Lax\r\n\
                 Content-Length: {}\r\n\
                 Connection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .into_bytes()
        })
        .await;

        let engine = HttpEngine::new().expect("engine init");
        let input = HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Get,
            url: format!("{base_url}/v1/users"),
            query_params: vec![
                KeyValueItem {
                    key: "page".to_string(),
                    value: "2".to_string(),
                    enabled: true,
                },
                KeyValueItem {
                    key: "ignored".to_string(),
                    value: "true".to_string(),
                    enabled: false,
                },
            ],
            headers: vec![KeyValueItem {
                key: "X-Test-Flag".to_string(),
                value: "enabled".to_string(),
                enabled: true,
            }],
            auth: AuthConfig::None,
            body: RequestBody::None,
            settings: RequestSettings::default(),
            post_response: Default::default(),
        };

        let out = engine
            .execute(&input, &AppSettings::default())
            .await
            .expect("GET succeeds");

        assert_eq!(out.status_code, 200);
        assert_eq!(out.body_kind, ResponseBodyKind::Json);
        assert!(!out.is_truncated);
        assert!(!out.is_insecure_http); // loopback HTTP
        assert_eq!(out.cookies.len(), 1);
        assert_eq!(out.cookies[0].name, "sid");
        assert!(out.cookies[0].http_only);

        let parsed: serde_json::Value = serde_json::from_str(&out.body).expect("json body");
        assert_eq!(parsed["requestLine"], "GET /v1/users?page=2 HTTP/1.1");
        assert_eq!(parsed["hasCustomHeader"], true);

        server.abort();
    }

    #[tokio::test]
    async fn executes_post_json_urlencoded_formdata_and_all_methods() {
        let (base_url, server) = spawn_mock_server(|req| async move {
            let (head, body) = req.split_once("\r\n\r\n").unwrap_or((&req, ""));
            let first_line = head.lines().next().unwrap_or("");
            let method = first_line.split_whitespace().next().unwrap_or("");

            if method == "HEAD" {
                return b"HTTP/1.1 200 OK\r\nX-Echo-Method: HEAD\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
            }

            let resp = serde_json::json!({
                "method": method,
                "body": body,
            })
            .to_string();

            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.len(),
                resp
            )
            .into_bytes()
        })
        .await;

        let engine = HttpEngine::new().expect("engine init");
        let defaults = AppSettings::default();

        // POST JSON
        let post_out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Post,
                    url: format!("{base_url}/items"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::Json {
                        content: r#"{"name":"rustapi"}"#.to_string(),
                    },
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .expect("POST JSON");
        let v: serde_json::Value = serde_json::from_str(&post_out.body).unwrap();
        assert_eq!(v["method"], "POST");
        assert_eq!(v["body"], r#"{"name":"rustapi"}"#);

        // POST URL Encoded
        let form_out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Post,
                    url: format!("{base_url}/login"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::UrlEncoded {
                        items: vec![KeyValueItem {
                            key: "grant_type".to_string(),
                            value: "client_credentials".to_string(),
                            enabled: true,
                        }],
                    },
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .expect("POST UrlEncoded");
        let v: serde_json::Value = serde_json::from_str(&form_out.body).unwrap();
        assert_eq!(v["body"], "grant_type=client_credentials");

        // POST FormData text
        let multipart_out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Post,
                    url: format!("{base_url}/upload"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::FormData {
                        items: vec![FormDataItem::Text {
                            key: "title".to_string(),
                            value: "hello".to_string(),
                            enabled: true,
                        }],
                    },
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .expect("POST FormData");
        assert!(multipart_out.body.contains("hello"));

        // PUT, PATCH, DELETE, HEAD, OPTIONS
        for method in [
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
            HttpMethod::Head,
            HttpMethod::Options,
        ] {
            let out = engine
                .execute(
                    &HttpRequestInput {
                        execution_id: None,
                        request_id: None,
                        method,
                        url: format!("{base_url}/resource"),
                        query_params: vec![],
                        headers: vec![],
                        auth: AuthConfig::None,
            body: RequestBody::None,
                        settings: RequestSettings::default(),
            post_response: Default::default(),
                    },
                    &defaults,
                )
                .await
                .expect("method succeeds");
            assert_eq!(out.status_code, 200);
        }

        server.abort();
    }

    #[tokio::test]
    async fn strips_credentials_on_cross_origin_redirect_and_keeps_on_same_origin() {
        // Target Server B (different port => different origin!)
        let (url_b, server_b) = spawn_mock_server(|req| async move {
            let lower = req.to_ascii_lowercase();
            let body = serde_json::json!({
                "hasAuth": lower.contains("authorization:"),
                "hasApiKey": lower.contains("x-api-key:"),
                "hasSafeHeader": lower.contains("x-trace-id: keep-me"),
            })
            .to_string();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .into_bytes()
        })
        .await;

        let target_b = format!("{url_b}/landing");
        // Origin Server A
        let (url_a, server_a) = spawn_mock_server(move |req| {
            let target_b = target_b.clone();
            async move {
                let first_line = req.lines().next().unwrap_or("");
                if first_line.starts_with("GET /to-other-origin ") {
                    return format!(
                        "HTTP/1.1 302 Found\r\nLocation: {target_b}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes();
                }
                if first_line.starts_with("GET /to-same-origin ") {
                    return b"HTTP/1.1 302 Found\r\nLocation: /same-target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
                }
                let lower = req.to_ascii_lowercase();
                let body = serde_json::json!({
                    "hasAuth": lower.contains("authorization: bearer top-secret"),
                })
                .to_string();
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
                .into_bytes()
            }
        })
        .await;

        let engine = HttpEngine::new().expect("engine init");
        let defaults = AppSettings::default();
        let headers = vec![
            KeyValueItem {
                key: "Authorization".to_string(),
                value: "Bearer top-secret".to_string(),
                enabled: true,
            },
            KeyValueItem {
                key: "X-Api-Key".to_string(),
                value: "secret-key".to_string(),
                enabled: true,
            },
            KeyValueItem {
                key: "X-Trace-Id".to_string(),
                value: "keep-me".to_string(),
                enabled: true,
            },
        ];

        // 1. Cross-origin redirect MUST strip Authorization and X-Api-Key
        let cross_out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{url_a}/to-other-origin"),
                    query_params: vec![],
                    headers: headers.clone(),
                    auth: AuthConfig::None,
            body: RequestBody::None,
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .expect("cross-origin redirect");

        assert_eq!(cross_out.redirect_chain.len(), 1);
        let parsed: serde_json::Value = serde_json::from_str(&cross_out.body).unwrap();
        assert_eq!(parsed["hasAuth"], false);
        assert_eq!(parsed["hasApiKey"], false);
        assert_eq!(parsed["hasSafeHeader"], true);

        // 2. Same-origin redirect preserves Authorization
        let same_out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{url_a}/to-same-origin"),
                    query_params: vec![],
                    headers,
                    auth: AuthConfig::None,
            body: RequestBody::None,
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .expect("same-origin redirect");

        let parsed: serde_json::Value = serde_json::from_str(&same_out.body).unwrap();
        assert_eq!(parsed["hasAuth"], true);

        server_a.abort();
        server_b.abort();
    }

    #[tokio::test]
    async fn truncates_large_response_at_preview_limit() {
        let payload = "A".repeat(256 * 1024); // 256 KiB
        let payload_len = payload.len();
        let (base_url, server) = spawn_mock_server(move |_req| {
            let payload = payload.clone();
            async move {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {payload_len}\r\nConnection: close\r\n\r\n{payload}"
                )
                .into_bytes()
            }
        })
        .await;

        let engine = HttpEngine::new().expect("engine init");
        let out = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{base_url}/large"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
            body: RequestBody::None,
                    settings: RequestSettings {
                        max_preview_bytes: Some(MIN_PREVIEW_BYTES), // 64 KiB cap
                        ..RequestSettings::default()
                    },
            post_response: Default::default(),
                },
                &AppSettings::default(),
            )
            .await
            .expect("large response succeeds");

        assert!(out.is_truncated);
        assert_eq!(out.preview_bytes, MIN_PREVIEW_BYTES);
        assert_eq!(out.size_bytes, payload_len as u64);
        assert_eq!(out.body.len() as u64, MIN_PREVIEW_BYTES);

        server.abort();
    }

    #[tokio::test]
    async fn enforces_timeout_and_in_flight_cancellation() {
        let (base_url, server) = spawn_mock_server(|_req| async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_vec()
        })
        .await;

        let engine = Arc::new(HttpEngine::new().expect("engine init"));
        let defaults = AppSettings::default();

        // 1. Timeout
        let err = engine
            .execute(
                &HttpRequestInput {
                    execution_id: None,
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{base_url}/slow"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
            body: RequestBody::None,
                    settings: RequestSettings {
                        timeout_ms: Some(150),
                        ..RequestSettings::default()
                    },
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .unwrap_err();
        assert_eq!(err.code(), "TIMEOUT");
        assert_eq!(engine.cancellations.active_count(), 0);

        // 2. Active Cancellation
        let exec_id = "cancel-me-123".to_string();
        let engine_clone = Arc::clone(&engine);
        let cancel_id = exec_id.clone();
        let cancel_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            assert!(engine_clone.cancel(&cancel_id));
        });

        let cancel_err = engine
            .execute(
                &HttpRequestInput {
                    execution_id: Some(exec_id),
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{base_url}/slow"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
            body: RequestBody::None,
                    settings: RequestSettings {
                        timeout_ms: Some(10_000),
                        ..RequestSettings::default()
                    },
            post_response: Default::default(),
                },
                &defaults,
            )
            .await
            .unwrap_err();

        cancel_task.await.expect("cancel task");
        assert_eq!(cancel_err.code(), "CANCELLED");
        assert_eq!(engine.cancellations.active_count(), 0);

        server.abort();
    }

    #[tokio::test]
    async fn emits_download_progress_and_cleans_up_on_cancellation() {
        // 1. Streaming download of 600 KiB emits Started -> Progress -> Completed
        let payload_len = 600 * 1024usize;
        let payload = vec![b'B'; payload_len];
        let payload_arc = Arc::new(payload);
        let p_clone = Arc::clone(&payload_arc);

        let (base_url, server) = spawn_mock_server(move |_req| {
            let body = Arc::clone(&p_clone);
            async move {
                let mut out = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .into_bytes();
                out.extend_from_slice(&body);
                out
            }
        })
        .await;

        let engine = Arc::new(HttpEngine::new().expect("engine init"));
        let defaults = AppSettings::default();
        let dest = std::env::temp_dir().join(format!("rustapi-prog-{}.bin", Uuid::now_v7()));
        let dest_str = dest.to_string_lossy().to_string();

        let events = Arc::new(Mutex::new(Vec::<DownloadProgressEvent>::new()));
        let events_sink_ref = Arc::clone(&events);
        let sink: DownloadProgressSink = Arc::new(move |ev| {
            events_sink_ref.lock().unwrap().push(ev);
        });

        let out = engine
            .download_to_file_with_progress(
                &HttpRequestInput {
                    execution_id: Some("dl-1".to_string()),
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("{base_url}/archive.bin"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::None,
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
                &dest_str,
                &[],
                Some(sink),
            )
            .await
            .expect("download succeeds");

        assert_eq!(out.bytes_written, payload_len as u64);
        assert_eq!(tokio::fs::metadata(&dest).await.unwrap().len(), payload_len as u64);

        let recorded = events.lock().unwrap().clone();
        assert!(matches!(recorded.first(), Some(DownloadProgressEvent::Started { total_bytes: Some(n), .. }) if *n == payload_len as u64));
        assert!(recorded.iter().any(|e| matches!(e, DownloadProgressEvent::Progress { .. })));
        assert!(matches!(recorded.last(), Some(DownloadProgressEvent::Completed { bytes_written, .. }) if *bytes_written == payload_len as u64));

        let _ = tokio::fs::remove_file(&dest).await;
        server.abort();

        // 2. Mid-stream download cancellation deletes partial file & emits Cancelled
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind trickle");
        let addr = listener.local_addr().expect("addr");
        let trickle_server = tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let head = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 1048576\r\n\r\n";
                let _ = socket.write_all(head).await;
                let chunk = vec![b'Z'; 8192];
                for _ in 0..128 {
                    if socket.write_all(&chunk).await.is_err() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        });

        let cancel_dest =
            std::env::temp_dir().join(format!("rustapi-prog-cancel-{}.bin", Uuid::now_v7()));
        let cancel_dest_str = cancel_dest.to_string_lossy().to_string();
        let cancel_events = Arc::new(Mutex::new(Vec::<DownloadProgressEvent>::new()));
        let cancel_events_ref = Arc::clone(&cancel_events);
        let cancel_sink: DownloadProgressSink = Arc::new(move |ev| {
            cancel_events_ref.lock().unwrap().push(ev);
        });

        let eng_clone = Arc::clone(&engine);
        let cancel_trigger = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            assert!(eng_clone.cancel("dl-cancel-1"));
        });

        let err = engine
            .download_to_file_with_progress(
                &HttpRequestInput {
                    execution_id: Some("dl-cancel-1".to_string()),
                    request_id: None,
                    method: HttpMethod::Get,
                    url: format!("http://{addr}/trickle"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::None,
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &defaults,
                &cancel_dest_str,
                &[],
                Some(cancel_sink),
            )
            .await
            .unwrap_err();

        cancel_trigger.await.unwrap();
        assert_eq!(err.code(), "CANCELLED");
        assert!(!cancel_dest.exists(), "partial file must be removed on cancellation");
        assert!(
            cancel_events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, DownloadProgressEvent::Cancelled { .. }))
        );

        trickle_server.abort();
    }

    #[tokio::test]
    async fn streams_binary_upload_with_content_length_and_transfer_progress() {
        let (base_url, server) = spawn_mock_server(|req| async move {
            let (head, body) = req.split_once("\r\n\r\n").unwrap_or((&req, ""));
            let has_cl = head
                .to_ascii_lowercase()
                .contains("content-length: 65536");
            let resp = serde_json::json!({
                "hasContentLength": has_cl,
                "receivedBytes": body.len(),
            })
            .to_string();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.len(),
                resp
            )
            .into_bytes()
        })
        .await;

        let upload_file =
            std::env::temp_dir().join(format!("rustapi-upload-test-{}.bin", Uuid::now_v7()));
        tokio::fs::write(&upload_file, vec![b'U'; 65_536])
            .await
            .expect("write temp binary");

        let engine = HttpEngine::new().expect("engine");
        let events = Arc::new(Mutex::new(Vec::<HttpTransferProgressEvent>::new()));
        let ev_ref = Arc::clone(&events);
        let sink: TransferProgressSink = Arc::new(move |ev| {
            ev_ref.lock().unwrap().push(ev);
        });

        let out = engine
            .execute_with_progress(
                &HttpRequestInput {
                    execution_id: Some("up-1".to_string()),
                    request_id: None,
                    method: HttpMethod::Post,
                    url: format!("{base_url}/upload"),
                    query_params: vec![],
                    headers: vec![],
                    auth: AuthConfig::None,
                    body: RequestBody::Binary {
                        file_path: upload_file.to_string_lossy().to_string(),
                        content_type: Some("application/octet-stream".to_string()),
                    },
                    settings: RequestSettings::default(),
            post_response: Default::default(),
                },
                &AppSettings::default(),
                &[],
                Some(sink),
            )
            .await
            .expect("binary upload succeeds");

        assert_eq!(out.status_code, 200);
        let parsed: serde_json::Value = serde_json::from_str(&out.body).unwrap();
        assert_eq!(parsed["hasContentLength"], true);
        assert_eq!(parsed["receivedBytes"], 65_536);

        let recorded = events.lock().unwrap().clone();
        assert!(recorded.iter().any(|e| matches!(e, HttpTransferProgressEvent::Connecting { .. })));
        assert!(recorded.iter().any(|e| matches!(e, HttpTransferProgressEvent::UploadingBody { bytes_sent: 65_536, total_bytes: Some(65_536), .. })));
        assert!(recorded.iter().any(|e| matches!(e, HttpTransferProgressEvent::HeadersReceived { status_code: 200, .. })));

        let _ = tokio::fs::remove_file(&upload_file).await;
        server.abort();
    }
}
