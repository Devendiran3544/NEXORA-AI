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

    #[error("Token budget exceeded: Requested {requested}, remaining {available}")]
    TokenBudgetExceeded { requested: usize, available: usize },

    #[error("Inference timed out after {0} ms")]
    Timeout(u64),

    #[error("Input validation failure: {0}")]
    Validation(String),

    #[error("Circuit breaker active for provider '{0}': requests temporarily suspended")]
    CircuitBreakerOpen(String),
}

pub type AiResult<T> = Result<T, AiError>;
