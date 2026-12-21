use serde::Serialize;
use thiserror::Error;

/// Domain-level errors produced by the scraper, normalizer, cache, and Supabase sync engine.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("HTTP request failed: {}", format_reqwest_error(.0))]
    Http(#[from] reqwest::Error),

    #[error("URL parsing error: {0}")]
    Url(#[from] url::ParseError),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Filesystem error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Supabase configuration missing: {0}")]
    Config(String),

    #[error("Supabase API error (HTTP {status}): {message}")]
    Supabase { status: u16, message: String },

    #[error("Scraper error: {0}")]
    Scraper(String),

    #[error("Updater error: {0}")]
    Updater(String),

    #[error("A sync job is already in progress")]
    SyncInProgress,

    #[error("Sync cancelled by user")]
    Cancelled,
}

/// Safe, structured error payload serialized across the Tauri IPC boundary.
/// Never leaks credentials or raw Authorization headers to the UI layer.
#[derive(Debug, Clone, Serialize)]
pub struct UiError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
}

impl UiError {
    fn from_app_error(err: &AppError) -> Self {
        let (code, retryable) = match err {
            AppError::Http(e) => ("HTTP_ERROR", e.is_timeout() || e.is_connect()),
            AppError::Url(_) => ("URL_ERROR", false),
            AppError::Json(_) => ("JSON_ERROR", false),
            AppError::Io(_) => ("IO_ERROR", false),
            AppError::Config(_) => ("CONFIG_MISSING", false),
            AppError::Supabase { status, .. } => {
                ("SUPABASE_ERROR", *status >= 500 || *status == 429)
            }
            AppError::Scraper(_) => ("SCRAPER_ERROR", true),
            AppError::Updater(_) => ("UPDATER_ERROR", true),
            AppError::SyncInProgress => ("SYNC_IN_PROGRESS", false),
            AppError::Cancelled => ("CANCELLED", false),
        };
        Self {
            code: code.to_string(),
            message: err.to_string(),
            retryable,
        }
    }
}

impl From<AppError> for UiError {
    fn from(err: AppError) -> Self {
        Self::from_app_error(&err)
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        UiError::from_app_error(self).serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Formats reqwest errors including nested DNS/TLS/connect causes without exposing credentials.
fn format_reqwest_error(err: &reqwest::Error) -> String {
    use std::error::Error as StdError;
    let mut parts = vec![err.to_string()];
    let mut source = err.source();
    let mut depth = 0;
    while let Some(s) = source {
        if depth >= 3 {
            break;
        }
        let msg = s.to_string();
        if !parts.last().map(|p| p == &msg).unwrap_or(false) {
            parts.push(msg);
        }
        source = s.source();
        depth += 1;
    }
    parts.join(" -> ")
}
