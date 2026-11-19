use thiserror::Error;

#[derive(Error, Debug)]
pub enum CoreError {
    #[error("Configuration I/O error: {0}")]
    ConfigIo(#[from] std::io::Error),

    #[error("Configuration serialization error: {0}")]
    ConfigSerialization(#[from] serde_json::Error),

    #[error("Configuration validation failed: {0}")]
    ConfigValidation(String),

    #[error("System telemetry probe failed: {0}")]
    TelemetryError(String),

    #[error("Event bus dispatch failure: {0}")]
    EventDispatchError(String),

    #[error("Engine lifecycle error: {0}")]
    LifecycleError(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
