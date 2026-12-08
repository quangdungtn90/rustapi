use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, SET_COOKIE};
use reqwest::{Response, Version};
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::http::body_builder::TransferProgressSink;
use crate::models::http::{
    HttpTransferProgressEvent, ResponseBodyKind, ResponseCookie, ResponseHeader,
};

const MAX_INLINE_IMAGE_PREVIEW_BYTES: usize = 512 * 1024; // 512 KiB
const RECEIVE_PROGRESS_INTERVAL: Duration = Duration::from_millis(80);
const RECEIVE_PROGRESS_MIN_BYTES_DELTA: u64 = 256 * 1024; // 256 KiB

#[derive(Debug)]
pub struct ReadResponseData {
    pub status_code: u16,
    pub status_text: String,
    pub http_version: String,
    pub headers: Vec<ResponseHeader>,
    pub cookies: Vec<ResponseCookie>,
    pub body: String,
    pub binary_preview_data_url: Option<String>,
    pub body_kind: ResponseBodyKind,
    pub content_type: Option<String>,
    pub suggested_filename: Option<String>,
    pub size_bytes: u64,
    pub preview_bytes: u64,
    pub is_truncated: bool,
    pub is_binary: bool,
}

/// Streams response chunks up to `max_preview_bytes` without buffering unbounded payloads into RAM.
pub async fn read_response_stream(
    mut response: Response,
    max_preview_bytes: u64,
    deadline: Instant,
    timeout_ms: u64,
    cancel_token: &CancellationToken,
    progress: Option<(&str, &TransferProgressSink)>,
) -> AppResult<ReadResponseData> {
    let status = response.status();
    let status_code = status.as_u16();
    let status_text = status.canonical_reason().unwrap_or("").to_string();
    let http_version = format_http_version(response.version());
    let declared_length = response.content_length();

    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let suggested_filename = response
        .headers()
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_disposition_filename);

    let mut headers = Vec::with_capacity(response.headers().len());
    let mut cookies = Vec::new();
    for (name, value) in response.headers() {
        let value_str = String::from_utf8_lossy(value.as_bytes()).into_owned();
        if name == SET_COOKIE
            && let Some(cookie) = parse_set_cookie(&value_str)
        {
            cookies.push(cookie);
        }
        headers.push(ResponseHeader {
            key: name.as_str().to_string(),
            value: value_str,
        });
    }

    let preview_cap = usize::try_from(max_preview_bytes).unwrap_or(usize::MAX);
    let initial_capacity = declared_length
        .and_then(|len| usize::try_from(len).ok())
        .map(|len| len.min(preview_cap).min(256 * 1024))
        .unwrap_or(0);
    let mut buffer: Vec<u8> = Vec::with_capacity(initial_capacity);
    let mut total_read: u64 = 0;
    let mut is_truncated = false;
    let mut last_emit = Instant::now();
    let mut last_reported_bytes: u64 = 0;

    loop {
        let next_chunk = tokio::select! {
            biased;
            () = cancel_token.cancelled() => {
                return Err(AppError::Cancelled);
            }
            () = sleep_until(deadline) => {
                return Err(AppError::Timeout(timeout_ms));
            }
            chunk_res = response.chunk() => {
                chunk_res.map_err(|e| AppError::Network(format!("Error reading response stream: {e}")))?
            }
        };

        let Some(chunk) = next_chunk else {
            break;
        };

        total_read = total_read.saturating_add(chunk.len() as u64);

        if buffer.len() < preview_cap {
            let remaining = preview_cap - buffer.len();
            if chunk.len() <= remaining {
                buffer.extend_from_slice(&chunk);
            } else {
                buffer.extend_from_slice(&chunk[..remaining]);
                is_truncated = true;
                if let Some((execution_id, sink)) = progress {
                    (sink)(HttpTransferProgressEvent::ReceivingBody {
                        execution_id: execution_id.to_string(),
                        bytes_received: buffer.len() as u64,
                        total_bytes: declared_length,
                        preview_cap_bytes: max_preview_bytes,
                    });
                }
                break;
            }
        } else {
            is_truncated = true;
            break;
        }

        if let Some((execution_id, sink)) = progress {
            let now = Instant::now();
            let bytes_now = buffer.len() as u64;
            let delta = bytes_now.saturating_sub(last_reported_bytes);
            if now.duration_since(last_emit) >= RECEIVE_PROGRESS_INTERVAL
                || delta >= RECEIVE_PROGRESS_MIN_BYTES_DELTA
            {
                last_emit = now;
                last_reported_bytes = bytes_now;
                (sink)(HttpTransferProgressEvent::ReceivingBody {
                    execution_id: execution_id.to_string(),
                    bytes_received: bytes_now,
                    total_bytes: declared_length,
                    preview_cap_bytes: max_preview_bytes,
                });
            }
        }
    }

    // Drop stream early if truncated so we don't download hundreds of megabytes unnecessarily.
    drop(response);

    let preview_bytes = buffer.len() as u64;
    let size_bytes = match declared_length {
        Some(declared) if declared > total_read => declared,
        _ => total_read,
    };

    let (body, binary_preview_data_url, body_kind, is_binary) =
        decode_body(&buffer, content_type.as_deref(), is_truncated);

    Ok(ReadResponseData {
        status_code,
        status_text,
        http_version,
        headers,
        cookies,
        body,
        binary_preview_data_url,
        body_kind,
        content_type,
        suggested_filename,
        size_bytes,
        preview_bytes,
        is_truncated,
        is_binary,
    })
}

fn format_http_version(version: Version) -> String {
    match version {
        Version::HTTP_09 => "HTTP/0.9".to_string(),
        Version::HTTP_10 => "HTTP/1.0".to_string(),
        Version::HTTP_11 => "HTTP/1.1".to_string(),
        Version::HTTP_2 => "HTTP/2".to_string(),
        Version::HTTP_3 => "HTTP/3".to_string(),
        _ => "HTTP".to_string(),
    }
}

fn decode_body(
    bytes: &[u8],
    content_type: Option<&str>,
    is_truncated: bool,
) -> (String, Option<String>, ResponseBodyKind, bool) {
    if bytes.is_empty() {
        return (String::new(), None, ResponseBodyKind::Empty, false);
    }

    let mime = content_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    let explicitly_binary = mime.starts_with("image/")
        || mime.starts_with("audio/")
        || mime.starts_with("video/")
        || mime == "application/octet-stream"
        || mime == "application/pdf"
        || mime == "application/zip"
        || mime == "application/gzip"
        || mime.starts_with("font/");

    if explicitly_binary && mime != "image/svg+xml" {
        let preview_data_url = if mime.starts_with("image/")
            && !is_truncated
            && bytes.len() <= MAX_INLINE_IMAGE_PREVIEW_BYTES
        {
            Some(format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes)))
        } else {
            None
        };
        return (String::new(), preview_data_url, ResponseBodyKind::Binary, true);
    }

    // Attempt UTF-8 decode; if truncated mid-codepoint, slice cleanly at the last valid boundary.
    let text = match std::str::from_utf8(bytes) {
        Ok(valid) => valid.to_string(),
        Err(err) if is_truncated && err.error_len().is_none() => {
            std::str::from_utf8(&bytes[..err.valid_up_to()])
                .unwrap_or("")
                .to_string()
        }
        Err(_) => {
            // Non-UTF8 bytes: treat as binary so we don't corrupt raw bytes
            return (String::new(), None, ResponseBodyKind::Binary, true);
        }
    };

    let body_kind = classify_text_kind(&mime, &text);
    (text, None, body_kind, false)
}

fn classify_text_kind(mime: &str, text: &str) -> ResponseBodyKind {
    if mime == "application/json" || mime.ends_with("+json") || mime == "text/json" {
        return ResponseBodyKind::Json;
    }
    if mime == "text/html" || mime == "application/xhtml+xml" {
        return ResponseBodyKind::Html;
    }
    if mime == "application/xml" || mime == "text/xml" || mime.ends_with("+xml") {
        return ResponseBodyKind::Xml;
    }

    // Fallback heuristic if server omitted or misconfigured Content-Type
    let trimmed = text.trim_start();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return ResponseBodyKind::Json;
    }

    ResponseBodyKind::Text
}

/// Parses an HTTP `Set-Cookie` header value into structured attributes.
pub fn parse_set_cookie(raw: &str) -> Option<ResponseCookie> {
    let mut parts = raw.split(';');
    let first = parts.next()?.trim();
    let (name, value) = first.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }

    let mut cookie = ResponseCookie {
        name: name.to_string(),
        value: value.trim().to_string(),
        domain: None,
        path: None,
        expires: None,
        max_age: None,
        http_only: false,
        secure: false,
        same_site: None,
    };

    for attr in parts {
        let attr = attr.trim();
        if attr.is_empty() {
            continue;
        }
        if let Some((k, v)) = attr.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "domain" => cookie.domain = Some(val.to_string()),
                "path" => cookie.path = Some(val.to_string()),
                "expires" => cookie.expires = Some(val.to_string()),
                "max-age" => cookie.max_age = val.parse::<i64>().ok(),
                "samesite" => cookie.same_site = Some(val.to_string()),
                _ => {}
            }
        } else {
            match attr.to_ascii_lowercase().as_str() {
                "httponly" => cookie.http_only = true,
                "secure" => cookie.secure = true,
                _ => {}
            }
        }
    }

    Some(cookie)
}

/// Extracts and sanitizes a download filename from an HTTP `Content-Disposition` header.
/// Supports RFC 5987 (`filename*=UTF-8''...`) with precedence over `filename="..."` / `filename=...`.
pub fn parse_content_disposition_filename(raw: &str) -> Option<String> {
    let mut filename_star: Option<String> = None;
    let mut filename_plain: Option<String> = None;

    for segment in raw.split(';').skip(1) {
        let trimmed = segment.trim();
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let val_trimmed = val.trim();

        if key_lower == "filename*" {
            // Format: charset'lang'percent-encoded (e.g. UTF-8''my%20file.pdf)
            let unquoted = val_trimmed.trim_matches('"');
            let encoded = if let Some((_, rest)) = unquoted.split_once("''") {
                rest
            } else if let Some(last_quote) = unquoted.rfind('\'') {
                &unquoted[last_quote + 1..]
            } else {
                unquoted
            };
            let decoded = percent_decode_utf8(encoded);
            if let Some(clean) = sanitize_filename(&decoded) {
                filename_star = Some(clean);
            }
        } else if key_lower == "filename" {
            let unquoted = val_trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(val_trimmed);
            let unescaped = unquoted.replace("\\\"", "\"").replace("\\\\", "\\");
            if let Some(clean) = sanitize_filename(&unescaped) {
                filename_plain = Some(clean);
            }
        }
    }

    filename_star.or(filename_plain)
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn sanitize_filename(raw: &str) -> Option<String> {
    // Strip any directory prefix sent by a misbehaving or hostile server
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();

    let mut clean = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            clean.push('_');
        } else {
            clean.push(ch);
        }
    }

    let trimmed = clean.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }

    // Bound length to 180 chars to stay safe on Windows MAX_PATH
    let bounded: String = trimmed.chars().take(180).collect();
    Some(bounded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_set_cookie_attributes() {
        let raw = "session_id=abc123; Path=/api; Domain=example.com; Max-Age=3600; HttpOnly; Secure; SameSite=Strict";
        let cookie = parse_set_cookie(raw).expect("valid cookie");
        assert_eq!(cookie.name, "session_id");
        assert_eq!(cookie.value, "abc123");
        assert_eq!(cookie.path.as_deref(), Some("/api"));
        assert_eq!(cookie.domain.as_deref(), Some("example.com"));
        assert_eq!(cookie.max_age, Some(3600));
        assert!(cookie.http_only);
        assert!(cookie.secure);
        assert_eq!(cookie.same_site.as_deref(), Some("Strict"));
    }

    #[test]
    fn safely_trims_truncated_multibyte_utf8_boundary() {
        // "Xin chào" — 'à' is 2 bytes [0xC3, 0xA0]
        let full = "Xin chào".as_bytes();
        // Cut right in the middle of 'à'
        let cut = &full[..full.len() - 2];
        let (text, _, kind, is_binary) = decode_body(cut, Some("text/plain"), true);
        assert!(!is_binary);
        assert_eq!(kind, ResponseBodyKind::Text);
        assert_eq!(text, "Xin ch");
    }

    #[test]
    fn classifies_binary_images_with_inline_preview() {
        let png_stub = [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let (body, data_url, kind, is_binary) = decode_body(&png_stub, Some("image/png"), false);
        assert!(is_binary);
        assert_eq!(kind, ResponseBodyKind::Binary);
        assert!(body.is_empty());
        assert!(
            data_url
                .as_deref()
                .is_some_and(|u| u.starts_with("data:image/png;base64,"))
        );
    }

    #[test]
    fn parses_content_disposition_plain_and_rfc5987() {
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"invoice_2026.pdf\"").as_deref(),
            Some("invoice_2026.pdf")
        );
        assert_eq!(
            parse_content_disposition_filename(
                "attachment; filename=\"fallback.pdf\"; filename*=UTF-8''b%C3%A1o%20c%C3%A1o.pdf"
            )
            .as_deref(),
            Some("báo cáo.pdf")
        );
        // Path traversal must be stripped to safe basename
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"../../etc/passwd\"").as_deref(),
            Some("passwd")
        );
        assert_eq!(parse_content_disposition_filename("inline"), None);
    }
}
