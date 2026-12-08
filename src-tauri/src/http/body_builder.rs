use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use futures_util::Stream;
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};
use reqwest::multipart::{Form, Part};
use reqwest::{Body, RequestBuilder};
use tokio::fs::File;
use tokio_util::io::ReaderStream;

use crate::error::{AppError, AppResult};
use crate::models::http::{FormDataItem, HttpTransferProgressEvent, RequestBody};

const UPLOAD_PROGRESS_INTERVAL: Duration = Duration::from_millis(80);
const UPLOAD_PROGRESS_MIN_BYTES_DELTA: u64 = 256 * 1024; // 256 KiB

pub type TransferProgressSink = Arc<dyn Fn(HttpTransferProgressEvent) + Send + Sync>;

/// Lightweight streaming adapter that counts bytes yielded from a file `ReaderStream`
/// and emits throttled `UploadingBody` progress events without buffering in RAM.
struct UploadProgressStream<S> {
    inner: S,
    execution_id: String,
    total_bytes: Option<u64>,
    bytes_sent: u64,
    last_reported_bytes: u64,
    last_emit: Instant,
    sink: TransferProgressSink,
}

impl<S, B, E> Stream for UploadProgressStream<S>
where
    S: Stream<Item = Result<B, E>> + Unpin,
    B: AsRef<[u8]>,
{
    type Item = Result<B, E>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_next(cx) {
            Poll::Ready(Some(Ok(chunk))) => {
                let len = chunk.as_ref().len() as u64;
                this.bytes_sent = this.bytes_sent.saturating_add(len);
                let now = Instant::now();
                let delta = this.bytes_sent.saturating_sub(this.last_reported_bytes);
                let reached_end = this
                    .total_bytes
                    .is_some_and(|total| this.bytes_sent >= total);

                if reached_end
                    || now.duration_since(this.last_emit) >= UPLOAD_PROGRESS_INTERVAL
                    || delta >= UPLOAD_PROGRESS_MIN_BYTES_DELTA
                {
                    this.last_emit = now;
                    this.last_reported_bytes = this.bytes_sent;
                    (this.sink)(HttpTransferProgressEvent::UploadingBody {
                        execution_id: this.execution_id.clone(),
                        bytes_sent: this.bytes_sent,
                        total_bytes: this.total_bytes,
                    });
                }
                Poll::Ready(Some(Ok(chunk)))
            }
            other => other,
        }
    }
}

/// Attaches the request body to `builder`, streaming file uploads asynchronously without
/// loading entire files into RAM. Only sets default `Content-Type`/`Content-Length` when not explicitly set.
pub async fn apply_request_body(
    mut builder: RequestBuilder,
    body: &RequestBody,
    has_explicit_content_type: bool,
    has_explicit_content_length: bool,
    upload_progress: Option<(&str, &TransferProgressSink)>,
) -> AppResult<RequestBuilder> {
    match body {
        RequestBody::None => Ok(builder),

        RequestBody::Json { content } => {
            if !has_explicit_content_type {
                builder = builder.header(CONTENT_TYPE, "application/json");
            }
            Ok(builder.body(content.clone()))
        }

        RequestBody::Graphql { query, variables } => {
            if !has_explicit_content_type {
                builder = builder.header(CONTENT_TYPE, "application/json");
            }
            let vars_trimmed = variables.trim();
            let payload = if vars_trimmed.is_empty() {
                serde_json::json!({ "query": query })
            } else {
                let parsed_vars: serde_json::Value =
                    serde_json::from_str(vars_trimmed).map_err(|e| {
                        AppError::Validation(format!("Invalid GraphQL variables JSON: {e}"))
                    })?;
                serde_json::json!({
                    "query": query,
                    "variables": parsed_vars
                })
            };
            let body_str = serde_json::to_string(&payload).map_err(|e| {
                AppError::Internal(format!("Failed to serialize GraphQL payload: {e}"))
            })?;
            Ok(builder.body(body_str))
        }

        RequestBody::Text {
            content,
            content_type,
        } => {
            if !has_explicit_content_type {
                let ct = content_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("text/plain; charset=utf-8");
                let header_val = HeaderValue::from_str(ct).map_err(|e| {
                    AppError::Validation(format!("Invalid body Content-Type '{ct}': {e}"))
                })?;
                builder = builder.header(CONTENT_TYPE, header_val);
            }
            Ok(builder.body(content.clone()))
        }

        RequestBody::UrlEncoded { items } => {
            let pairs: Vec<(&str, &str)> = items
                .iter()
                .filter(|item| item.enabled && !item.key.trim().is_empty())
                .map(|item| (item.key.as_str(), item.value.as_str()))
                .collect();
            Ok(builder.form(&pairs))
        }

        RequestBody::FormData { items } => {
            let mut form = Form::new();
            for item in items {
                match item {
                    FormDataItem::Text {
                        key,
                        value,
                        enabled,
                    } => {
                        if !enabled || key.trim().is_empty() {
                            continue;
                        }
                        form = form.text(key.clone(), value.clone());
                    }
                    FormDataItem::File {
                        key,
                        file_path,
                        enabled,
                    } => {
                        if !enabled || key.trim().is_empty() {
                            continue;
                        }
                        let path = Path::new(file_path);
                        let file = File::open(path).await.map_err(|e| {
                            AppError::Io(format!(
                                "Failed to open form file '{}': {e}",
                                path.display()
                            ))
                        })?;
                        let metadata = file.metadata().await.map_err(|e| {
                            AppError::Io(format!(
                                "Failed to read file metadata '{}': {e}",
                                path.display()
                            ))
                        })?;
                        let file_name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string();
                        let stream = ReaderStream::new(file);
                        let part =
                            Part::stream_with_length(Body::wrap_stream(stream), metadata.len())
                                .file_name(file_name);
                        form = form.part(key.clone(), part);
                    }
                }
            }
            Ok(builder.multipart(form))
        }

        RequestBody::Binary {
            file_path,
            content_type,
        } => {
            let trimmed_path = file_path.trim();
            if trimmed_path.is_empty() {
                return Err(AppError::Validation(
                    "Binary body file path cannot be empty".to_string(),
                ));
            }
            let path = Path::new(trimmed_path);
            let file = File::open(path).await.map_err(|e| {
                AppError::Io(format!("Failed to open binary file '{}': {e}", path.display()))
            })?;
            let file_len = file
                .metadata()
                .await
                .map_err(|e| {
                    AppError::Io(format!(
                        "Failed to read binary file metadata '{}': {e}",
                        path.display()
                    ))
                })?
                .len();

            if !has_explicit_content_type {
                let ct = content_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("application/octet-stream");
                let header_val = HeaderValue::from_str(ct).map_err(|e| {
                    AppError::Validation(format!("Invalid binary Content-Type '{ct}': {e}"))
                })?;
                builder = builder.header(CONTENT_TYPE, header_val);
            }
            if !has_explicit_content_length {
                builder = builder.header(CONTENT_LENGTH, file_len);
            }

            let stream = ReaderStream::new(file);
            if let Some((execution_id, sink)) = upload_progress {
                let progress_stream = UploadProgressStream {
                    inner: stream,
                    execution_id: execution_id.to_string(),
                    total_bytes: Some(file_len),
                    bytes_sent: 0,
                    last_reported_bytes: 0,
                    last_emit: Instant::now() - UPLOAD_PROGRESS_INTERVAL,
                    sink: Arc::clone(sink),
                };
                Ok(builder.body(Body::wrap_stream(progress_stream)))
            } else {
                Ok(builder.body(Body::wrap_stream(stream)))
            }
        }
    }
}
