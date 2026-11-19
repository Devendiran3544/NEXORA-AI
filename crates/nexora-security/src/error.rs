use thiserror::Error;

#[derive(Error, Debug)]
pub enum SecurityError {
    #[error("Windows Credential Manager failure: {0}")]
    WinCredError(String),

    #[error("Missing permission/capability: Required {0:?}")]
    MissingCapability(String),

    #[error("Invalid IPC input: {0}")]
    InputValidation(String),

    #[error("Audit log verification failure: {0}")]
    AuditTampering(String),

    #[error("Cryptographic operation error: {0}")]
    CryptoError(String),

    #[error("Credential not found for provider: {0}")]
    CredentialNotFound(String),
}

pub type SecurityResult<T> = Result<T, SecurityError>;
