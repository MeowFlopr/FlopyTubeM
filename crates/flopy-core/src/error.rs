use thiserror::Error;

#[derive(Debug, Error)]
pub enum FlopyError {
    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("HTTP {status} from {endpoint}: {body}")]
    HttpStatus {
        endpoint: String,
        status: u16,
        body: String,
    },

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Invalid URL: {0}")]
    Url(#[from] url::ParseError),

    #[error("JavaScript decipher error: {0}")]
    Decipher(String),

    #[error("Stream unavailable: {0}")]
    StreamUnavailable(String),

    #[error("Invalid proxy configuration: {0}")]
    InvalidProxy(String),

    #[error("Invalid session token or cookies")]
    InvalidSession,

    #[error("Internal error: {0}")]
    Internal(String),
}

pub type FlopyResult<T> = Result<T, FlopyError>;
