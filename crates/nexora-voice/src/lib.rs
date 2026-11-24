pub mod capture;
pub mod denoiser;
pub mod error;
pub mod format;
pub mod manager;
pub mod state;
pub mod vad;

pub use capture::{AudioDeviceInfo, AudioDeviceManager};
pub use denoiser::AudioDenoiser;
pub use error::{VoiceError, VoiceResult};
pub use format::{
    calculate_rms_dbfs, downmix_to_mono, f32_to_i16, i16_to_f32, AudioResampler, AudioSpec,
    CANONICAL_CHANNELS, CANONICAL_SAMPLE_RATE,
};
pub use manager::{
    VoiceConfig, VoiceManager, VoiceStatus, VoiceTelemetryEvent, MAX_UTTERANCE_SAMPLES,
};
pub use state::{AudioState, AudioStateMachine};
pub use vad::{VadConfig, VadDecision, VoiceActivityDetector, VAD_FRAME_SIZE};
