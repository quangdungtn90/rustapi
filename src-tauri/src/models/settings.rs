use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 300_000;

pub const DEFAULT_MAX_REDIRECTS: u32 = 10;
pub const MAX_ALLOWED_REDIRECTS: u32 = 50;

pub const DEFAULT_MAX_PREVIEW_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB
pub const MIN_PREVIEW_BYTES: u64 = 64 * 1024; // 64 KiB
pub const MAX_PREVIEW_BYTES: u64 = 20 * 1024 * 1024; // 20 MiB

pub const DEFAULT_MAX_HISTORY_ITEMS: u32 = 500;
pub const MIN_HISTORY_ITEMS: u32 = 10;
pub const MAX_HISTORY_ITEMS: u32 = 10_000;

pub const DEFAULT_SIDEBAR_WIDTH: u32 = 260;
pub const MIN_SIDEBAR_WIDTH: u32 = 180;
pub const MAX_SIDEBAR_WIDTH: u32 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SplitOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub split_orientation: SplitOrientation,
    pub sidebar_width: u32,
    pub default_timeout_ms: u64,
    pub max_redirects: u32,
    pub verify_tls: bool,
    pub max_preview_bytes: u64,
    pub max_history_items: u32,
    pub warn_insecure_http: bool,
    pub auto_save_requests: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            split_orientation: SplitOrientation::Vertical,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            default_timeout_ms: DEFAULT_TIMEOUT_MS,
            max_redirects: DEFAULT_MAX_REDIRECTS,
            verify_tls: true,
            max_preview_bytes: DEFAULT_MAX_PREVIEW_BYTES,
            max_history_items: DEFAULT_MAX_HISTORY_ITEMS,
            warn_insecure_http: true,
            auto_save_requests: true,
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> AppResult<()> {
        if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&self.default_timeout_ms) {
            return Err(AppError::Validation(format!(
                "defaultTimeoutMs must be between {MIN_TIMEOUT_MS} and {MAX_TIMEOUT_MS}"
            )));
        }
        if self.max_redirects > MAX_ALLOWED_REDIRECTS {
            return Err(AppError::Validation(format!(
                "maxRedirects cannot exceed {MAX_ALLOWED_REDIRECTS}"
            )));
        }
        if !(MIN_PREVIEW_BYTES..=MAX_PREVIEW_BYTES).contains(&self.max_preview_bytes) {
            return Err(AppError::Validation(format!(
                "maxPreviewBytes must be between {MIN_PREVIEW_BYTES} and {MAX_PREVIEW_BYTES}"
            )));
        }
        if !(MIN_HISTORY_ITEMS..=MAX_HISTORY_ITEMS).contains(&self.max_history_items) {
            return Err(AppError::Validation(format!(
                "maxHistoryItems must be between {MIN_HISTORY_ITEMS} and {MAX_HISTORY_ITEMS}"
            )));
        }
        if !(MIN_SIDEBAR_WIDTH..=MAX_SIDEBAR_WIDTH).contains(&self.sidebar_width) {
            return Err(AppError::Validation(format!(
                "sidebarWidth must be between {MIN_SIDEBAR_WIDTH} and {MAX_SIDEBAR_WIDTH}"
            )));
        }
        Ok(())
    }
}
