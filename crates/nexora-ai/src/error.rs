use thiserror::Error;

#[derive(Error, Debug)]
pub enum AiError {
    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Provider API error: status {status}, message: {message}")]
    ProviderApi { status: u16, message: String },

    #[error("Missing API key for provider '{0}'. Please configure in Settings.")]
    MissingApiKey(String),

    #[error("Local AI inference worker offline: {0}")]
    LocalWorkerOffline(String),

    #[error("Model '{0}' not found in local catalogue or installation directory")]
    ModelNotFound(String),

    #[error("Model download error: {0}")]
    ModelDownloadFailed(String),

    #[error("Model checksum mismatch for '{model_id}': expected {expected}, actual {actual}")]
    ModelChecksumMismatch {
        model_id: String,
        expected: String,
        actual: String,
    },

    #[error(
        "Token budget / context window exceeded: Requested {requested}, available {available}"
    )]
    TokenBudgetExceeded { requested: usize, available: usize },

    #[error(
        "Rate limit exceeded for provider '{provider}'. Retry after {retry_after_secs:?} seconds."
    )]
    RateLimitExceeded {
        provider: String,
        retry_after_secs: Option<u64>,
    },

    #[error("Inference request was cancelled by user")]
    RequestCancelled,

    #[error("Privacy policy restriction: {0}")]
    PrivacyViolation(String),

    #[error("Resource limit reached: {0}")]
    ResourceConstraint(String),

    #[error("Inference timed out after {0} ms")]
    Timeout(u64),

    #[error("Input validation failure: {0}")]
    Validation(String),

    #[error("Circuit breaker active for provider '{0}': requests temporarily suspended")]
    CircuitBreakerOpen(String),

    #[error("Serialization / JSON error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type AiResult<T> = Result<T, AiError>;
