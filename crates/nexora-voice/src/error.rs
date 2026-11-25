use crate::state::AudioState;
use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum VoiceError {
    #[error("Audio device error: {0}")]
    DeviceError(String),

    #[error("Audio stream error: {0}")]
    StreamError(String),

    #[error("Invalid audio state transition from {from:?} to {to:?}")]
    InvalidStateTransition { from: AudioState, to: AudioState },

    #[error("Microphone capture session already active")]
    AlreadyActive,

    #[error("Microphone capture session is not active")]
    NotActive,

    #[error("Audio format error: sample rate {sample_rate}Hz, channels {channels} is unsupported")]
    UnsupportedFormat { sample_rate: u32, channels: u16 },

    #[error("Audio buffer overflow: captured samples exceeded limit ({max_samples} samples)")]
    BufferOverflow { max_samples: usize },

    #[error("Security capability check failed: {0}")]
    PermissionDenied(String),

    #[error("STT model not found: {0}")]
    SttModelNotFound(String),

    #[error("STT model is not installed: {0}")]
    SttModelNotInstalled(String),

    #[error("STT model file is corrupted or incomplete: {0}")]
    SttModelCorrupted(String),

    #[error("No STT model is currently loaded")]
    SttModelNotLoaded,

    #[error("whisper.cpp runtime binary not found: {0}")]
    SttBinaryMissing(String),

    #[error("Offline STT engine error: {0}")]
    SttEngineError(String),

    #[error("STT model download failed: {0}")]
    SttDownloadFailed(String),

    #[error("STT model integrity verification failed for '{model_id}': expected {expected}, got {actual}")]
    SttChecksumMismatch {
        model_id: String,
        expected: String,
        actual: String,
    },

    #[error("STT resource constraint: {0}")]
    SttResourceConstraint(String),

    #[error("STT privacy violation: {0}")]
    SttPrivacyViolation(String),

    #[error("STT transcription was cancelled")]
    SttCancelled,

    #[error("STT transcription queue is full; utterance dropped to prevent memory growth")]
    SttQueueFull,
}

pub type VoiceResult<T> = Result<T, VoiceError>;
