use thiserror::Error;

#[derive(Error, Debug)]
pub enum ModuleError {
    #[error("Module '{0}' not found in registry")]
    NotFound(String),

    #[error("Invalid state transition for module '{id}': from {from} to {to}")]
    InvalidStateTransition {
        id: String,
        from: String,
        to: String,
    },

    #[error("Security violation in module '{id}': {reason}")]
    SecurityViolation { id: String, reason: String },

    #[error("Module lifecycle execution failed: {0}")]
    LifecycleFailed(String),

    #[error("Manifest validation error: {0}")]
    ManifestError(String),
}

pub type ModuleResult<T> = Result<T, ModuleError>;
