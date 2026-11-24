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
}

pub type VoiceResult<T> = Result<T, VoiceError>;
