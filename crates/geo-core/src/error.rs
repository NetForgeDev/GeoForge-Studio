use thiserror::Error;

#[derive(Debug, Error)]
pub enum GeoError {
    #[error("invalid IP address: {0}")]
    InvalidIp(String),

    #[error("IP not found in database: {0}")]
    NotFound(String),

    #[error("invalid or corrupted database ({path}): {reason}")]
    InvalidDatabase { path: String, reason: String },

    #[error("unsupported query or missing module: {0}")]
    Unsupported(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parse error: {0}")]
    Json(String),

    #[error("provider error: {0}")]
    Provider(String),
}
