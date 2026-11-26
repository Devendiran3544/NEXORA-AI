use thiserror::Error;

#[derive(Error, Debug)]
pub enum AssistantError {
    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Security boundary violation: {0}")]
    SecurityViolation(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Windows integration error: {0}")]
    WindowsError(String),

    #[error("Storage error: {0}")]
    StorageError(#[from] nexora_storage::StorageError),

    #[error("AI orchestration error: {0}")]
    AiError(#[from] nexora_ai::AiError),

    #[error("Core error: {0}")]
    CoreError(#[from] nexora_core::CoreError),

    #[error("Cancelled by user")]
    Cancelled,
}

pub type AssistantResult<T> = Result<T, AssistantError>;
