use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// Lightweight projection for Sidebar history list (excludes snapshots & headers to minimize RAM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct HistorySummary {
    pub id: String,
    pub request_id: Option<String>,
    pub method: String,
    pub url: String,
    pub status_code: Option<i64>,
    pub status_text: Option<String>,
    pub duration_ms: i64,
    pub ttfb_ms: Option<i64>,
    pub response_size_bytes: i64,
    pub error_message: Option<String>,
    pub executed_at: String,
}

/// Full history record loaded lazily on demand when the user selects an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDetail {
    pub id: String,
    pub request_id: Option<String>,
    pub method: String,
    pub url: String,
    pub status_code: Option<i64>,
    pub status_text: Option<String>,
    pub duration_ms: i64,
    pub ttfb_ms: Option<i64>,
    pub response_size_bytes: i64,
    pub request_snapshot_json: String,
    pub response_headers_json: String,
    pub error_message: Option<String>,
    pub executed_at: String,
}

/// Input payload for recording a completed or failed HTTP request in history.
#[derive(Debug, Clone)]
pub struct NewHistoryEntry {
    pub request_id: Option<String>,
    pub method: String,
    pub url: String,
    pub status_code: Option<i64>,
    pub status_text: Option<String>,
    pub duration_ms: i64,
    pub ttfb_ms: Option<i64>,
    pub response_size_bytes: i64,
    pub request_snapshot_json: String,
    pub response_headers_json: String,
    pub error_message: Option<String>,
}

/// Query filter for listing history entries.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub method: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}
