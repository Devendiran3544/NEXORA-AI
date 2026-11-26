pub mod audio_wav;
pub mod barge_in;
pub mod capture;
pub mod conversation;
pub mod denoiser;
pub mod error;
pub mod format;
pub mod manager;
pub mod state;
pub mod stt;
pub mod stt_model;
pub mod tts;
pub mod tts_playback;
pub mod vad;

pub use audio_wav::{
    build_whisper_multipart_body, encode_f32_canonical_wav_in_memory, encode_pcm16_wav_in_memory,
    WAV_HEADER_BYTES,
};
pub use barge_in::{
    BargeInConfig, BargeInDetector, BargeInEnvironmentMode, BargeInEvent, BargeInFrameDecision,
};
pub use capture::{AudioDeviceInfo, AudioDeviceManager};
pub use conversation::{
    ConversationManager, ConversationState, ConversationStateMachine, ConversationStatus,
    ConversationTelemetryEvent, VoiceTurnReply, VoiceTurnRequest, VoiceTurnResponder,
    DEFAULT_CONVERSATION_AI_TIMEOUT_MS, DEFAULT_CONVERSATION_STT_TIMEOUT_MS,
};
pub use denoiser::AudioDenoiser;
pub use error::{VoiceError, VoiceResult};
pub use format::{
    calculate_rms_dbfs, downmix_to_mono, f32_to_i16, i16_to_f32, AudioResampler, AudioSpec,
    CANONICAL_CHANNELS, CANONICAL_SAMPLE_RATE,
};
pub use manager::{
    VoiceConfig, VoiceFramePipeline, VoiceManager, VoiceStatus, VoiceTelemetryEvent,
    MAX_UTTERANCE_SAMPLES, PRE_ROLL_FRAMES,
};
pub use state::{AudioState, AudioStateMachine};
pub use stt::{
    sanitize_whisper_text, AudioUtterance, SttConfig, SttInferenceBackend, SttLanguage, SttManager,
    SttSegment, SttState, SttStatus, SttTelemetryEvent, SttTranscriptionResult,
    WhisperServerBackend, MAX_STT_QUEUE_CAPACITY,
};
pub use stt_model::{
    SttDownloadProgress, SttDownloadStatus, SttModelManager, SttModelMetadata, GGML_MAGIC_BYTES,
};
pub use tts::{
    contains_tamil_script, detect_text_language, validate_tts_text, SynthesizedAudio, TtsConfig,
    TtsLanguage, TtsManager, TtsSpeakAccepted, TtsSpeakRequest, TtsState, TtsStatus,
    TtsSynthesisBackend, TtsTelemetryEvent, TtsVoiceInfo, WindowsOneCoreBackend,
    DEFAULT_TTS_ESTIMATED_RAM_MB, MAX_TTS_QUEUE_CAPACITY, MAX_TTS_TEXT_CHARS,
};
pub use tts_playback::{
    prepare_mono_playback_samples, AudioOutputDeviceInfo, CpalPlaybackSink, PlaybackControl,
    PlaybackReferenceSnapshot, PlaybackReferenceState, TtsPlaybackSink, MAX_PLAYBACK_FRAMES,
};
pub use vad::{VadConfig, VadDecision, VoiceActivityDetector, VAD_FRAME_SIZE};
