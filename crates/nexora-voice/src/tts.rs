use crate::error::{VoiceError, VoiceResult};
use crate::tts_playback::{
    CpalPlaybackSink, PlaybackControl, PlaybackReferenceState, TtsPlaybackSink,
};
use async_trait::async_trait;
use nexora_ai::ResourceManager;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Mutex, Notify, RwLock};
use tracing::{error, info, warn};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

/// Maximum queued utterances waiting sequentially for playback.
pub const MAX_TTS_QUEUE_CAPACITY: usize = 8;

/// Maximum input character count allowed per utterance (~4000 chars ~= 3-4 min speech).
pub const MAX_TTS_TEXT_CHARS: usize = 4_000;

/// Conservative transient RAM reservation for OneCore COM synthesis + PCM playback buffer.
pub const DEFAULT_TTS_ESTIMATED_RAM_MB: usize = 32;

/// Hard PCM synthesis cap (~180s @ 22,050Hz mono 16-bit PCM = 7,938,000 bytes).
pub const MAX_SYNTH_PCM_BYTES: usize = 22_050 * 2 * 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsLanguage {
    #[default]
    Auto,
    English,
    Tamil,
}

impl TtsLanguage {
    pub fn from_str_lossy(val: &str) -> Self {
        match val.trim().to_lowercase().as_str() {
            "en" | "en-us" | "en-in" | "en-gb" | "english" => TtsLanguage::English,
            "ta" | "ta-in" | "ta-lk" | "tamil" => TtsLanguage::Tamil,
            _ => TtsLanguage::Auto,
        }
    }

    pub fn as_code(self) -> &'static str {
        match self {
            TtsLanguage::Auto => "auto",
            TtsLanguage::English => "en",
            TtsLanguage::Tamil => "ta",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsState {
    #[default]
    Idle,
    Synthesizing,
    Speaking,
    Paused,
    Stopping,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsVoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub gender: String,
    pub vendor: String,
    pub engine: String,
    pub is_english: bool,
    pub is_tamil: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsConfig {
    pub enabled: bool,
    pub voice_id: Option<String>,
    pub language: TtsLanguage,
    /// Speech rate adjustment clamped to [-5, 5] (maps cleanly to Windows SAPI [-10, 10]).
    pub rate: i32,
    /// Playback volume percentage clamped to [0, 100].
    pub volume: u16,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            voice_id: None,
            language: TtsLanguage::Auto,
            rate: 0,
            volume: 90,
        }
    }
}

impl TtsConfig {
    pub fn sanitized(mut self) -> Self {
        self.rate = self.rate.clamp(-5, 5);
        self.volume = self.volume.min(100);
        if let Some(ref vid) = self.voice_id {
            let trimmed = vid.trim();
            if trimmed.is_empty() {
                self.voice_id = None;
            } else {
                self.voice_id = Some(trimmed.to_string());
            }
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsStatus {
    pub state: TtsState,
    pub enabled: bool,
    pub active_utterance_id: Option<String>,
    pub active_voice_id: Option<String>,
    pub active_voice_name: Option<String>,
    pub active_language: Option<String>,
    pub queued_count: usize,
    pub max_queue_capacity: usize,
    pub progress_pct: f32,
    pub playback_device_name: Option<String>,
    pub output_available: bool,
    pub english_voice_available: bool,
    pub tamil_voice_available: bool,
    pub installed_voice_count: usize,
    pub config: TtsConfig,
    pub last_error: Option<String>,
    pub last_synthesis_ms: Option<u64>,
    pub last_audio_duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TtsTelemetryEvent {
    StateChanged {
        status: TtsStatus,
    },
    VoiceListUpdated {
        voices: Vec<TtsVoiceInfo>,
    },
    PlaybackProgress {
        utterance_id: String,
        progress_pct: f32,
        state: TtsState,
    },
    PlaybackCompleted {
        utterance_id: String,
        voice_id: String,
        duration_ms: u64,
        synthesis_ms: u64,
    },
    Error {
        message: String,
        status: TtsStatus,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsSpeakRequest {
    pub text: String,
    pub voice_id: Option<String>,
    pub language: Option<TtsLanguage>,
    pub interrupt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TtsSpeakAccepted {
    pub utterance_id: String,
    pub queue_position: usize,
    pub resolved_voice_id: String,
    pub resolved_voice_name: String,
    pub resolved_language: String,
}

/// In-memory synthesized PCM buffer scrubbed via Zeroize on Drop.
#[derive(Debug, Clone)]
pub struct SynthesizedAudio {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub synthesis_ms: u64,
}

impl Drop for SynthesizedAudio {
    fn drop(&mut self) {
        self.samples.zeroize();
    }
}

/// Detects whether text contains Tamil Unicode script characters (\u0B80..\u0BFF).
pub fn contains_tamil_script(text: &str) -> bool {
    text.chars().any(|c| ('\u{0B80}'..='\u{0BFF}').contains(&c))
}

/// Resolves the best language target for text when `language == TtsLanguage::Auto`.
pub fn detect_text_language(text: &str) -> TtsLanguage {
    if contains_tamil_script(text) {
        TtsLanguage::Tamil
    } else {
        TtsLanguage::English
    }
}

/// Normalizes and validates user text before offline TTS synthesis without touching disk.
pub fn validate_tts_text(raw_text: &str) -> VoiceResult<Zeroizing<String>> {
    let cleaned: String = raw_text
        .chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !c.is_control())
        .collect();
    let trimmed = cleaned.trim();

    if trimmed.is_empty() {
        return Err(VoiceError::TtsInvalidInput(
            "Cannot synthesize empty or whitespace-only text.".to_string(),
        ));
    }

    let char_count = trimmed.chars().count();
    if char_count > MAX_TTS_TEXT_CHARS {
        return Err(VoiceError::TtsInvalidInput(format!(
            "Text length ({} characters) exceeds maximum single-utterance limit of {} characters.",
            char_count, MAX_TTS_TEXT_CHARS
        )));
    }

    Ok(Zeroizing::new(trimmed.to_string()))
}

#[async_trait]
pub trait TtsSynthesisBackend: Send + Sync {
    async fn list_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>>;

    async fn synthesize_to_pcm(
        &self,
        text: &str,
        voice_id: &str,
        rate: i32,
    ) -> VoiceResult<SynthesizedAudio>;
}

/// Native Windows OneCore (with SAPI5 Desktop fallback) offline in-memory speech synthesizer.
#[derive(Debug, Default)]
pub struct WindowsOneCoreBackend;

impl WindowsOneCoreBackend {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(target_os = "windows")]
mod win_onecore {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::{w, IUnknown, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{HGLOBAL, RPC_E_CHANGED_MODE};
    use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVE_FORMAT_PCM};
    use windows::Win32::Media::Speech::{
        IEnumSpObjectTokens, ISpDataKey, ISpObjectToken, ISpObjectTokenCategory, ISpStream,
        ISpVoice, SpObjectTokenCategory, SpStream, SpVoice, SPCAT_VOICES, SPF_IS_NOT_XML,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IStream, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
    };

    const ONECORE_VOICES_CATEGORY: PCWSTR =
        w!(r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech_OneCore\Voices");

    // {C31ADBAE-527F-4ff5-A230-F62BB61FF70C}
    const SPDFID_WAVEFORMATEX: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);

    struct ComInitGuard {
        should_uninit: bool,
    }

    impl ComInitGuard {
        fn init_sta() -> VoiceResult<Self> {
            unsafe {
                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                if hr.is_ok() {
                    Ok(Self {
                        should_uninit: true,
                    })
                } else if hr == RPC_E_CHANGED_MODE {
                    Ok(Self {
                        should_uninit: false,
                    })
                } else {
                    Err(VoiceError::TtsEngineError(format!(
                        "Failed to initialize Windows COM apartment for TTS: {:?}",
                        hr
                    )))
                }
            }
        }
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    fn take_pwstr_and_free(pwstr: PWSTR) -> Option<String> {
        if pwstr.is_null() {
            return None;
        }
        unsafe {
            let mut len = 0usize;
            while *pwstr.0.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(pwstr.0, len);
            let s = OsString::from_wide(slice).to_string_lossy().into_owned();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            Some(s)
        }
    }

    fn read_key_string(key: &ISpDataKey, value_name: PCWSTR) -> Option<String> {
        unsafe {
            key.GetStringValue(value_name)
                .ok()
                .and_then(take_pwstr_and_free)
        }
    }

    fn to_wide_null_terminated(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn map_lcid_hex_to_bcp47(lcid_hex: &str) -> String {
        let normalized = lcid_hex
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches('0')
            .to_lowercase();
        match normalized.as_str() {
            "409" => "en-US".to_string(),
            "4009" => "en-IN".to_string(),
            "809" => "en-GB".to_string(),
            "c09" => "en-AU".to_string(),
            "1009" => "en-CA".to_string(),
            "449" => "ta-IN".to_string(),
            "849" => "ta-LK".to_string(),
            other if !other.is_empty() => format!("lcid-0x{}", other),
            _ => "unknown".to_string(),
        }
    }

    fn collect_category_voices(
        category_id: PCWSTR,
        engine_label: &str,
    ) -> VoiceResult<Vec<TtsVoiceInfo>> {
        unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL).map_err(|e| {
                    VoiceError::TtsEngineError(format!(
                        "Failed to create SpObjectTokenCategory: {}",
                        e
                    ))
                })?;

            category.SetId(category_id, false).map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to bind SAPI voice category: {}", e))
            })?;

            let enumerator: IEnumSpObjectTokens = category
                .EnumTokens(PCWSTR::null(), PCWSTR::null())
                .map_err(|e| {
                    VoiceError::TtsEngineError(format!("Failed to enumerate voice tokens: {}", e))
                })?;

            let mut voices = Vec::new();
            loop {
                let mut token_opt: Option<ISpObjectToken> = None;
                let mut fetched: u32 = 0;
                let hr = enumerator.Next(1, &mut token_opt, Some(&mut fetched));
                if hr.is_err() || fetched == 0 {
                    break;
                }
                let Some(token) = token_opt else {
                    break;
                };

                let id = match token.GetId() {
                    Ok(pw) => take_pwstr_and_free(pw).unwrap_or_default(),
                    Err(_) => continue,
                };
                if id.is_empty() {
                    continue;
                }

                let data_key: &ISpDataKey = &token;
                let default_name = read_key_string(data_key, PCWSTR::null());

                let attrs = token.OpenKey(w!("Attributes")).ok();
                let attr_name = attrs.as_ref().and_then(|k| read_key_string(k, w!("Name")));
                let name = attr_name
                    .or(default_name)
                    .unwrap_or_else(|| "Windows Voice".to_string());

                let lcid_raw = attrs
                    .as_ref()
                    .and_then(|k| read_key_string(k, w!("Language")))
                    .unwrap_or_default();
                let language = map_lcid_hex_to_bcp47(&lcid_raw);
                let gender = attrs
                    .as_ref()
                    .and_then(|k| read_key_string(k, w!("Gender")))
                    .unwrap_or_else(|| "Unknown".to_string());
                let vendor = attrs
                    .as_ref()
                    .and_then(|k| read_key_string(k, w!("Vendor")))
                    .unwrap_or_else(|| "Microsoft".to_string());

                let lang_lower = language.to_lowercase();
                let is_english = lang_lower.starts_with("en");
                let is_tamil = lang_lower.starts_with("ta");

                voices.push(TtsVoiceInfo {
                    id,
                    name,
                    language,
                    gender,
                    vendor,
                    engine: engine_label.to_string(),
                    is_english,
                    is_tamil,
                });
            }

            Ok(voices)
        }
    }

    pub fn list_voices_blocking() -> VoiceResult<Vec<TtsVoiceInfo>> {
        let _com = ComInitGuard::init_sta()?;
        let mut voices =
            collect_category_voices(ONECORE_VOICES_CATEGORY, "Windows OneCore").unwrap_or_default();

        if voices.is_empty() {
            voices = collect_category_voices(SPCAT_VOICES, "Windows SAPI5 Desktop")?;
        }

        // Deterministic sort: English & Tamil first by language then name
        voices.sort_by(|a, b| {
            a.language
                .cmp(&b.language)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(voices)
    }

    fn find_token_by_id(voice_id: &str) -> VoiceResult<ISpObjectToken> {
        for cat in [ONECORE_VOICES_CATEGORY, SPCAT_VOICES] {
            unsafe {
                let Ok(category): Result<ISpObjectTokenCategory, _> =
                    CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)
                else {
                    continue;
                };
                if category.SetId(cat, false).is_err() {
                    continue;
                }
                let Ok(enumerator) = category.EnumTokens(PCWSTR::null(), PCWSTR::null()) else {
                    continue;
                };
                loop {
                    let mut token_opt: Option<ISpObjectToken> = None;
                    let mut fetched = 0u32;
                    let hr = enumerator.Next(1, &mut token_opt, Some(&mut fetched));
                    if hr.is_err() || fetched == 0 {
                        break;
                    }
                    if let Some(token) = token_opt {
                        if let Ok(pw) = token.GetId() {
                            if let Some(id) = take_pwstr_and_free(pw) {
                                if id.eq_ignore_ascii_case(voice_id) {
                                    return Ok(token);
                                }
                            }
                        }
                    }
                }
            }
        }
        Err(VoiceError::TtsVoiceNotFound(format!(
            "Voice token '{}' is not installed on this Windows system.",
            voice_id
        )))
    }

    pub fn synthesize_to_pcm_blocking(
        text: &str,
        voice_id: &str,
        rate: i32,
    ) -> VoiceResult<SynthesizedAudio> {
        let started = Instant::now();
        let _com = ComInitGuard::init_sta()?;

        let token = find_token_by_id(voice_id)?;
        let voice: ISpVoice =
            unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }.map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to initialize COM SpVoice: {}", e))
            })?;

        unsafe {
            voice.SetVoice(&token).map_err(|e| {
                VoiceError::TtsVoiceNotFound(format!(
                    "Failed to select voice '{}': {}",
                    voice_id, e
                ))
            })?;

            // Map app rate [-5..5] -> SAPI rate [-5..5] (clamped well within [-10..10])
            voice.SetRate(rate.clamp(-10, 10)).map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to configure speech rate: {}", e))
            })?;

            // Synthesize at 100% digital headroom; playback stage applies output gain cleanly.
            voice.SetVolume(100).map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to set synthesis volume: {}", e))
            })?;
        }

        let base_stream: IStream = unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }
            .map_err(|e| {
                VoiceError::TtsEngineError(format!(
                    "Failed to allocate COM in-memory audio stream: {}",
                    e
                ))
            })?;

        let sp_stream: ISpStream = unsafe { CoCreateInstance(&SpStream, None, CLSCTX_ALL) }
            .map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to initialize SAPI SpStream: {}", e))
            })?;

        let sample_rate: u32 = 22_050;
        let channels: u16 = 1;
        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };

        unsafe {
            sp_stream
                .SetBaseStream(&base_stream, &SPDFID_WAVEFORMATEX, &wfx)
                .map_err(|e| {
                    VoiceError::TtsEngineError(format!(
                        "Failed to bind PCM format stream (22050Hz 16-bit mono): {}",
                        e
                    ))
                })?;

            // Force SAPI conversion to fixed 22,050Hz 16-bit mono PCM (fallowformatchanges = false)
            voice.SetOutput(&sp_stream, false).map_err(|e| {
                VoiceError::TtsEngineError(format!(
                    "Failed to route voice output to in-memory stream: {}",
                    e
                ))
            })?;

            let mut wide = to_wide_null_terminated(text);
            let speak_res = voice.Speak(
                PCWSTR::from_raw(wide.as_ptr()),
                SPF_IS_NOT_XML.0 as u32,
                None,
            );
            wide.zeroize();

            // Detach output before reading stream
            let _ = sp_stream.Close();
            let _ = voice.SetOutput(None::<&IUnknown>, true);

            speak_res.map_err(|e| {
                VoiceError::TtsEngineError(format!("Windows OneCore Speak failed: {}", e))
            })?;

            let mut stat = STATSTG::default();
            base_stream.Stat(&mut stat, STATFLAG_NONAME).map_err(|e| {
                VoiceError::TtsEngineError(format!(
                    "Failed to query synthesized audio stream size: {}",
                    e
                ))
            })?;

            let total_bytes = usize::try_from(stat.cbSize).unwrap_or(MAX_SYNTH_PCM_BYTES + 1);
            if total_bytes > MAX_SYNTH_PCM_BYTES {
                return Err(VoiceError::BufferOverflow {
                    max_samples: MAX_SYNTH_PCM_BYTES / 2,
                });
            }

            base_stream.Seek(0, STREAM_SEEK_SET, None).map_err(|e| {
                VoiceError::TtsEngineError(format!("Failed to rewind synthesized stream: {}", e))
            })?;

            let mut raw_bytes = Zeroizing::new(vec![0u8; total_bytes]);
            let mut offset = 0usize;
            while offset < total_bytes {
                let remaining = (total_bytes - offset).min(u32::MAX as usize) as u32;
                let mut read_count = 0u32;
                let hr = base_stream.Read(
                    raw_bytes.as_mut_ptr().add(offset) as *mut core::ffi::c_void,
                    remaining,
                    Some(&mut read_count),
                );
                if hr.is_err() || read_count == 0 {
                    break;
                }
                offset += read_count as usize;
            }

            let sample_count = offset / 2;
            let mut samples = Vec::with_capacity(sample_count);
            for &chunk in raw_bytes[..sample_count * 2].as_chunks::<2>().0 {
                samples.push(i16::from_le_bytes(chunk));
            }

            let duration_ms = ((samples.len() as u64) * 1000) / (sample_rate as u64);
            let synthesis_ms = started.elapsed().as_millis() as u64;

            Ok(SynthesizedAudio {
                samples,
                sample_rate,
                channels,
                duration_ms,
                synthesis_ms,
            })
        }
    }
}

#[async_trait]
impl TtsSynthesisBackend for WindowsOneCoreBackend {
    async fn list_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>> {
        #[cfg(target_os = "windows")]
        {
            let join = std::thread::Builder::new()
                .name("nexora-tts-enum".to_string())
                .spawn(win_onecore::list_voices_blocking)
                .map_err(|e| {
                    VoiceError::TtsEngineError(format!("Failed to spawn TTS enum thread: {}", e))
                })?;

            tokio::task::spawn_blocking(move || {
                join.join().unwrap_or_else(|_| {
                    Err(VoiceError::TtsEngineError(
                        "TTS enumeration COM thread panicked".to_string(),
                    ))
                })
            })
            .await
            .map_err(|e| VoiceError::TtsEngineError(format!("Async join failed: {}", e)))?
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err(VoiceError::TtsEngineError(
                "Windows OneCore TTS is only supported on Windows 11 x64.".to_string(),
            ))
        }
    }

    async fn synthesize_to_pcm(
        &self,
        text: &str,
        voice_id: &str,
        rate: i32,
    ) -> VoiceResult<SynthesizedAudio> {
        #[cfg(target_os = "windows")]
        {
            let owned_text = Zeroizing::new(text.to_string());
            let owned_voice = voice_id.to_string();

            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::Builder::new()
                .name("nexora-tts-synth".to_string())
                .spawn(move || {
                    let res =
                        win_onecore::synthesize_to_pcm_blocking(&owned_text, &owned_voice, rate);
                    let _ = tx.send(res);
                })
                .map_err(|e| {
                    VoiceError::TtsEngineError(format!(
                        "Failed to spawn isolated TTS COM synthesis thread: {}",
                        e
                    ))
                })?;

            rx.await.map_err(|_| {
                VoiceError::TtsEngineError("TTS COM synthesis worker exited unexpectedly".into())
            })?
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (text, voice_id, rate);
            Err(VoiceError::TtsEngineError(
                "Windows OneCore TTS is only supported on Windows 11 x64.".to_string(),
            ))
        }
    }
}

struct QueuedTtsItem {
    utterance_id: String,
    text: Zeroizing<String>,
    voice: TtsVoiceInfo,
    rate: i32,
    volume: u16,
    generation: u64,
}

#[derive(Default)]
struct TtsRuntimeState {
    state: TtsState,
    active_utterance_id: Option<String>,
    active_voice: Option<TtsVoiceInfo>,
    queue: VecDeque<QueuedTtsItem>,
    last_error: Option<String>,
    last_synthesis_ms: Option<u64>,
    last_audio_duration_ms: Option<u64>,
    playback_device_name: Option<String>,
    output_available: bool,
}

pub struct TtsManager {
    backend: Arc<dyn TtsSynthesisBackend>,
    playback: Arc<dyn TtsPlaybackSink>,
    resource_manager: Arc<ResourceManager>,
    config: Arc<RwLock<TtsConfig>>,
    cached_voices: Arc<RwLock<Vec<TtsVoiceInfo>>>,
    runtime: Arc<Mutex<TtsRuntimeState>>,
    active_control: Arc<RwLock<Option<Arc<PlaybackControl>>>>,
    worker_started: Mutex<bool>,
    worker_notify: Arc<Notify>,
    shutdown_flag: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    telemetry_tx: broadcast::Sender<TtsTelemetryEvent>,
    playback_reference: Arc<PlaybackReferenceState>,
    playback_idle_notify: Arc<Notify>,
}

impl TtsManager {
    pub fn new(resource_manager: Arc<ResourceManager>) -> Self {
        Self::with_backends(
            Arc::new(WindowsOneCoreBackend::new()),
            Arc::new(CpalPlaybackSink::new()),
            resource_manager,
        )
    }

    pub fn with_backends(
        backend: Arc<dyn TtsSynthesisBackend>,
        playback: Arc<dyn TtsPlaybackSink>,
        resource_manager: Arc<ResourceManager>,
    ) -> Self {
        let (telemetry_tx, _) = broadcast::channel(64);
        Self {
            backend,
            playback,
            resource_manager,
            config: Arc::new(RwLock::new(TtsConfig::default())),
            cached_voices: Arc::new(RwLock::new(Vec::new())),
            runtime: Arc::new(Mutex::new(TtsRuntimeState {
                state: TtsState::Idle,
                output_available: true,
                ..Default::default()
            })),
            active_control: Arc::new(RwLock::new(None)),
            worker_started: Mutex::new(false),
            worker_notify: Arc::new(Notify::new()),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            telemetry_tx,
            playback_reference: Arc::new(PlaybackReferenceState::new()),
            playback_idle_notify: Arc::new(Notify::new()),
        }
    }

    pub fn playback_reference(&self) -> Arc<PlaybackReferenceState> {
        self.playback_reference.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<TtsTelemetryEvent> {
        self.telemetry_tx.subscribe()
    }

    pub async fn ensure_worker_started(self: &Arc<Self>) {
        let mut started = self.worker_started.lock().await;
        if *started {
            return;
        }
        *started = true;
        drop(started);

        self.shutdown_flag.store(false, Ordering::SeqCst);
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            mgr.worker_loop().await;
        });
    }

    /// Refreshes and returns installed offline voices (plus updates device availability flags).
    pub async fn list_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>> {
        let voices = self.backend.list_voices().await?;
        let device = self.playback.probe_output_device().await;

        {
            let mut cache = self.cached_voices.write().await;
            *cache = voices.clone();
        }
        {
            let mut rt = self.runtime.lock().await;
            rt.playback_device_name = Some(device.name);
            rt.output_available = device.is_available;
        }

        let _ = self.telemetry_tx.send(TtsTelemetryEvent::VoiceListUpdated {
            voices: voices.clone(),
        });
        Ok(voices)
    }

    pub async fn get_status(&self) -> TtsStatus {
        let need_probe = self.runtime.lock().await.playback_device_name.is_none();
        if need_probe {
            let device = self.playback.probe_output_device().await;
            let mut rt = self.runtime.lock().await;
            rt.playback_device_name = Some(device.name);
            rt.output_available = device.is_available;
        }

        let voices = {
            let cache = self.cached_voices.read().await;
            if cache.is_empty() {
                drop(cache);
                if let Ok(fresh) = self.backend.list_voices().await {
                    let mut cache_w = self.cached_voices.write().await;
                    *cache_w = fresh.clone();
                    fresh
                } else {
                    Vec::new()
                }
            } else {
                cache.clone()
            }
        };

        let rt = self.runtime.lock().await;
        let cfg = self.config.read().await.clone();
        let ctrl = self.active_control.read().await.clone();

        Self::build_status(&rt, &cfg, &voices, ctrl.as_deref())
    }

    fn build_status(
        rt: &TtsRuntimeState,
        cfg: &TtsConfig,
        voices: &[TtsVoiceInfo],
        ctrl: Option<&PlaybackControl>,
    ) -> TtsStatus {
        let english_voice_available = voices.iter().any(|v| v.is_english);
        let tamil_voice_available = voices.iter().any(|v| v.is_tamil);
        let progress_pct = match rt.state {
            TtsState::Speaking | TtsState::Paused => ctrl.map(|c| c.progress_pct()).unwrap_or(0.0),
            _ => 0.0,
        };

        TtsStatus {
            state: rt.state,
            enabled: cfg.enabled,
            active_utterance_id: rt.active_utterance_id.clone(),
            active_voice_id: rt.active_voice.as_ref().map(|v| v.id.clone()),
            active_voice_name: rt.active_voice.as_ref().map(|v| v.name.clone()),
            active_language: rt.active_voice.as_ref().map(|v| v.language.clone()),
            queued_count: rt.queue.len(),
            max_queue_capacity: MAX_TTS_QUEUE_CAPACITY,
            progress_pct,
            playback_device_name: rt.playback_device_name.clone(),
            output_available: rt.output_available,
            english_voice_available,
            tamil_voice_available,
            installed_voice_count: voices.len(),
            config: cfg.clone(),
            last_error: rt.last_error.clone(),
            last_synthesis_ms: rt.last_synthesis_ms,
            last_audio_duration_ms: rt.last_audio_duration_ms,
        }
    }

    async fn emit_status_snapshot(&self) {
        let rt = self.runtime.lock().await;
        let cfg = self.config.read().await.clone();
        let voices = self.cached_voices.read().await.clone();
        let ctrl = self.active_control.read().await.clone();
        let status = Self::build_status(&rt, &cfg, &voices, ctrl.as_deref());
        let _ = self
            .telemetry_tx
            .send(TtsTelemetryEvent::StateChanged { status });
    }

    pub async fn update_config(&self, config: TtsConfig) -> VoiceResult<TtsConfig> {
        let clean = config.sanitized();

        if let Some(ref vid) = clean.voice_id {
            let voices = self.get_or_load_voices().await?;
            if !voices.iter().any(|v| v.id.eq_ignore_ascii_case(vid)) {
                return Err(VoiceError::TtsVoiceNotFound(format!(
                    "Selected TTS voice '{}' is not installed.",
                    vid
                )));
            }
        }

        {
            let mut guard = self.config.write().await;
            *guard = clean.clone();
        }
        self.emit_status_snapshot().await;
        Ok(clean)
    }

    async fn get_or_load_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>> {
        {
            let cache = self.cached_voices.read().await;
            if !cache.is_empty() {
                return Ok(cache.clone());
            }
        }
        let voices = self.backend.list_voices().await?;
        let mut cache = self.cached_voices.write().await;
        *cache = voices.clone();
        Ok(voices)
    }

    fn resolve_voice<'a>(
        voices: &'a [TtsVoiceInfo],
        cfg: &TtsConfig,
        override_voice_id: Option<&str>,
        override_language: Option<TtsLanguage>,
        text: &str,
    ) -> VoiceResult<&'a TtsVoiceInfo> {
        if voices.is_empty() {
            return Err(VoiceError::TtsVoiceNotFound(
                "No offline Windows TTS voices found on this system.".to_string(),
            ));
        }

        if let Some(req_id) = override_voice_id.map(str::trim).filter(|s| !s.is_empty()) {
            return voices
                .iter()
                .find(|v| v.id.eq_ignore_ascii_case(req_id))
                .ok_or_else(|| {
                    VoiceError::TtsVoiceNotFound(format!(
                        "Requested voice '{}' is unavailable.",
                        req_id
                    ))
                });
        }

        let requested_lang = override_language.unwrap_or(cfg.language);
        let effective_lang = match requested_lang {
            TtsLanguage::Auto => detect_text_language(text),
            explicit => explicit,
        };

        // If configured preferred voice already matches effective language, honor user preference
        if let Some(ref pref_id) = cfg.voice_id {
            if let Some(pref) = voices.iter().find(|v| v.id.eq_ignore_ascii_case(pref_id)) {
                let matches = match effective_lang {
                    TtsLanguage::Tamil => pref.is_tamil,
                    TtsLanguage::English => pref.is_english,
                    TtsLanguage::Auto => true,
                };
                if matches {
                    return Ok(pref);
                }
            }
        }

        match effective_lang {
            TtsLanguage::Tamil => voices.iter().find(|v| v.is_tamil).ok_or_else(|| {
                VoiceError::TtsVoiceNotFound(
                    "No Tamil offline voice (e.g. Microsoft Valluvar) is installed on Windows."
                        .to_string(),
                )
            }),
            TtsLanguage::English | TtsLanguage::Auto => voices
                .iter()
                .find(|v| v.is_english)
                .or_else(|| voices.first())
                .ok_or_else(|| {
                    VoiceError::TtsVoiceNotFound("No English offline voice installed.".to_string())
                }),
        }
    }

    /// Queues (or interrupts and speaks) user text strictly offline via the dedicated worker loop.
    /// Does not log raw text to protect user privacy.
    pub async fn speak(self: &Arc<Self>, req: TtsSpeakRequest) -> VoiceResult<TtsSpeakAccepted> {
        let clean_text = validate_tts_text(&req.text)?;
        let cfg = self.config.read().await.clone();

        if !cfg.enabled {
            return Err(VoiceError::TtsInvalidInput(
                "Offline text-to-speech is disabled in Settings.".to_string(),
            ));
        }

        if let Err(e) = self
            .resource_manager
            .validate_tts_admission(DEFAULT_TTS_ESTIMATED_RAM_MB)
        {
            return Err(VoiceError::TtsResourceConstraint(e.to_string()));
        }

        let device = self.playback.probe_output_device().await;
        if !device.is_available {
            let mut rt = self.runtime.lock().await;
            rt.output_available = false;
            rt.playback_device_name = Some(device.name);
            let msg = "No Windows audio output device is available for TTS playback.".to_string();
            rt.last_error = Some(msg.clone());
            return Err(VoiceError::TtsAudioOutputUnavailable(msg));
        }

        let voices = self.get_or_load_voices().await?;
        let voice = Self::resolve_voice(
            &voices,
            &cfg,
            req.voice_id.as_deref(),
            req.language,
            &clean_text,
        )?
        .clone();

        self.ensure_worker_started().await;

        let utterance_id = Uuid::new_v4().to_string();
        let queue_position;
        {
            let mut rt = self.runtime.lock().await;
            if req.interrupt {
                self.generation.fetch_add(1, Ordering::SeqCst);
                if let Some(ctrl) = self.active_control.read().await.as_ref() {
                    ctrl.request_resume();
                    ctrl.request_stop();
                }
                rt.queue.clear();
                if rt.active_utterance_id.is_some() {
                    rt.state = TtsState::Stopping;
                }
            } else if rt.queue.len() >= MAX_TTS_QUEUE_CAPACITY {
                return Err(VoiceError::TtsQueueFull);
            }

            let gen = self.generation.load(Ordering::SeqCst);
            rt.queue.push_back(QueuedTtsItem {
                utterance_id: utterance_id.clone(),
                text: clean_text,
                voice: voice.clone(),
                rate: cfg.rate,
                volume: cfg.volume,
                generation: gen,
            });
            rt.last_error = None;
            rt.output_available = true;
            rt.playback_device_name = Some(device.name);
            queue_position = rt.queue.len();
        }

        self.worker_notify.notify_one();
        self.emit_status_snapshot().await;

        info!(
            "Queued offline TTS utterance {} (chars={}, voice='{}', lang='{}', queue_pos={})",
            utterance_id,
            req.text.trim().chars().count(),
            voice.name,
            voice.language,
            queue_position
        );

        Ok(TtsSpeakAccepted {
            utterance_id,
            queue_position,
            resolved_voice_id: voice.id,
            resolved_voice_name: voice.name,
            resolved_language: voice.language,
        })
    }

    pub async fn stop(&self) -> VoiceResult<()> {
        self.generation.fetch_add(1, Ordering::SeqCst);

        if let Some(ctrl) = self.active_control.read().await.as_ref() {
            ctrl.request_resume();
            ctrl.request_stop();
        }

        let cleared;
        {
            let mut rt = self.runtime.lock().await;
            cleared = rt.queue.len();
            rt.queue.clear();
            if rt.active_utterance_id.is_some() {
                rt.state = TtsState::Stopping;
            } else {
                rt.state = TtsState::Idle;
                rt.last_error = None;
            }
        }

        self.worker_notify.notify_one();
        self.emit_status_snapshot().await;

        // Wait cleanly via Notify (bounded 150ms) for active playback control release.
        let wait_deadline = tokio::time::Instant::now() + Duration::from_millis(150);
        loop {
            let notified = self.playback_idle_notify.notified();
            if self.active_control.read().await.is_none() {
                break;
            }
            let remaining = wait_deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            if tokio::time::timeout(remaining, notified).await.is_err() {
                break;
            }
        }
        self.playback_reference.mark_inactive();

        info!("Offline TTS stopped (cleared_queued={})", cleared);
        Ok(())
    }

    pub async fn pause(&self) -> VoiceResult<()> {
        let ctrl_opt = self.active_control.read().await.clone();
        let Some(ctrl) = ctrl_opt else {
            return Err(VoiceError::TtsInvalidInput(
                "No active speech playback to pause.".to_string(),
            ));
        };

        {
            let mut rt = self.runtime.lock().await;
            if rt.state != TtsState::Speaking {
                return Err(VoiceError::TtsInvalidInput(format!(
                    "Cannot pause TTS while in state {:?}.",
                    rt.state
                )));
            }
            ctrl.request_pause();
            rt.state = TtsState::Paused;
        }

        self.emit_status_snapshot().await;
        Ok(())
    }

    pub async fn resume(&self) -> VoiceResult<()> {
        let ctrl_opt = self.active_control.read().await.clone();
        let Some(ctrl) = ctrl_opt else {
            return Err(VoiceError::TtsInvalidInput(
                "No paused speech playback to resume.".to_string(),
            ));
        };

        {
            let mut rt = self.runtime.lock().await;
            if rt.state != TtsState::Paused {
                return Err(VoiceError::TtsInvalidInput(format!(
                    "Cannot resume TTS while in state {:?}.",
                    rt.state
                )));
            }
            ctrl.request_resume();
            rt.state = TtsState::Speaking;
        }

        self.emit_status_snapshot().await;
        Ok(())
    }

    pub async fn clear_queue(&self) -> usize {
        let cleared;
        {
            let mut rt = self.runtime.lock().await;
            cleared = rt.queue.len();
            rt.queue.clear();
        }
        if cleared > 0 {
            self.emit_status_snapshot().await;
        }
        cleared
    }

    pub async fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        let _ = self.stop().await;
        self.worker_notify.notify_waiters();
    }

    async fn worker_loop(self: Arc<Self>) {
        loop {
            if self.shutdown_flag.load(Ordering::SeqCst) {
                break;
            }

            let next_item = {
                let mut rt = self.runtime.lock().await;
                let item = rt.queue.pop_front();
                if let Some(ref it) = item {
                    if it.generation != self.generation.load(Ordering::SeqCst) {
                        continue;
                    }
                    rt.state = TtsState::Synthesizing;
                    rt.active_utterance_id = Some(it.utterance_id.clone());
                    rt.active_voice = Some(it.voice.clone());
                    rt.last_error = None;
                }
                item
            };

            let Some(item) = next_item else {
                self.worker_notify.notified().await;
                continue;
            };

            self.emit_status_snapshot().await;

            // Step 1: In-memory offline synthesis
            let synth_res = self
                .backend
                .synthesize_to_pcm(&item.text, &item.voice.id, item.rate)
                .await
                .and_then(|audio| {
                    if audio.samples.is_empty() {
                        Err(VoiceError::TtsEngineError(format!(
                            "Voice '{}' produced empty audio (script/language may not be supported by this voice; use Auto or switch voice).",
                            item.voice.name
                        )))
                    } else {
                        Ok(audio)
                    }
                });

            let mut audio = match synth_res {
                Ok(a) => a,
                Err(e) => {
                    let msg = e.to_string();
                    error!("Offline TTS synthesis failed: {}", msg);
                    let mut rt = self.runtime.lock().await;
                    rt.active_utterance_id = None;
                    rt.active_voice = None;
                    rt.state = TtsState::Error;
                    rt.last_error = Some(msg.clone());
                    let cfg = self.config.read().await.clone();
                    let voices = self.cached_voices.read().await.clone();
                    let status = Self::build_status(&rt, &cfg, &voices, None);
                    drop(rt);
                    let _ = self.telemetry_tx.send(TtsTelemetryEvent::Error {
                        message: msg,
                        status,
                    });
                    continue;
                }
            };

            // Check if cancelled while COM thread synthesized
            if self.shutdown_flag.load(Ordering::SeqCst)
                || item.generation != self.generation.load(Ordering::SeqCst)
            {
                audio.samples.zeroize();
                let mut rt = self.runtime.lock().await;
                rt.active_utterance_id = None;
                rt.active_voice = None;
                if rt.queue.is_empty() {
                    rt.state = TtsState::Idle;
                }
                drop(rt);
                self.emit_status_snapshot().await;
                continue;
            }

            // Step 2: Transition to Speaking and stream through CPAL hardware sink
            let control = Arc::new(PlaybackControl::with_reference(
                audio.samples.len().max(1),
                self.playback_reference.clone(),
            ));
            self.playback_reference.mark_active(-20.0);
            {
                let mut ctrl_w = self.active_control.write().await;
                *ctrl_w = Some(control.clone());
            }
            {
                let mut rt = self.runtime.lock().await;
                rt.state = TtsState::Speaking;
                rt.last_synthesis_ms = Some(audio.synthesis_ms);
                rt.last_audio_duration_ms = Some(audio.duration_ms);
            }
            self.emit_status_snapshot().await;

            // Spawn smooth progress telemetry task tied strictly to `progress_stop` + Notify wakeup
            let progress_stop = Arc::new(AtomicBool::new(false));
            let progress_notify = Arc::new(Notify::new());
            let progress_task = {
                let tx = self.telemetry_tx.clone();
                let ctrl_p = control.clone();
                let rt_p = self.runtime.clone();
                let uid = item.utterance_id.clone();
                let stop_p = progress_stop.clone();
                let notify_p = progress_notify.clone();
                tokio::spawn(async move {
                    while !stop_p.load(Ordering::SeqCst) && !ctrl_p.is_stopped() {
                        tokio::select! {
                            _ = notify_p.notified() => break,
                            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
                        }
                        if stop_p.load(Ordering::SeqCst) || ctrl_p.is_stopped() {
                            break;
                        }
                        let st = rt_p.lock().await.state;
                        if matches!(st, TtsState::Speaking | TtsState::Paused) {
                            let _ = tx.send(TtsTelemetryEvent::PlaybackProgress {
                                utterance_id: uid.clone(),
                                progress_pct: ctrl_p.progress_pct(),
                                state: st,
                            });
                        }
                    }
                })
            };

            let play_res = self
                .playback
                .play_pcm_i16(
                    &audio.samples,
                    audio.sample_rate,
                    audio.channels,
                    item.volume,
                    control.clone(),
                )
                .await;

            progress_stop.store(true, Ordering::SeqCst);
            progress_notify.notify_waiters();
            let _ = progress_task.await;
            audio.samples.zeroize();

            {
                let mut ctrl_w = self.active_control.write().await;
                *ctrl_w = None;
            }
            self.playback_reference.mark_inactive();

            match play_res {
                Ok(()) => {
                    let _ = self
                        .telemetry_tx
                        .send(TtsTelemetryEvent::PlaybackCompleted {
                            utterance_id: item.utterance_id.clone(),
                            voice_id: item.voice.id.clone(),
                            duration_ms: audio.duration_ms,
                            synthesis_ms: audio.synthesis_ms,
                        });
                    let mut rt = self.runtime.lock().await;
                    rt.active_utterance_id = None;
                    rt.active_voice = None;
                    rt.state = TtsState::Idle;
                    rt.last_error = None;
                }
                Err(VoiceError::TtsCancelled) => {
                    let mut rt = self.runtime.lock().await;
                    rt.active_utterance_id = None;
                    rt.active_voice = None;
                    rt.state = TtsState::Idle;
                    rt.last_error = None;
                }
                Err(e) => {
                    let msg = e.to_string();
                    warn!("Offline TTS playback error: {}", msg);
                    let mut rt = self.runtime.lock().await;
                    rt.active_utterance_id = None;
                    rt.active_voice = None;
                    if matches!(e, VoiceError::TtsAudioOutputUnavailable(_)) {
                        rt.output_available = false;
                    }
                    rt.state = TtsState::Error;
                    rt.last_error = Some(msg.clone());
                    let cfg = self.config.read().await.clone();
                    let voices = self.cached_voices.read().await.clone();
                    let status = Self::build_status(&rt, &cfg, &voices, None);
                    drop(rt);
                    let _ = self.telemetry_tx.send(TtsTelemetryEvent::Error {
                        message: msg,
                        status,
                    });
                    self.playback_idle_notify.notify_waiters();
                    continue;
                }
            }

            self.emit_status_snapshot().await;
            self.playback_idle_notify.notify_waiters();
        }
    }
}

#[cfg(test)]
pub struct MockTtsSynthesisBackend {
    pub voices: RwLock<Vec<TtsVoiceInfo>>,
    pub synth_delay: Duration,
    pub fail_next_synth: AtomicBool,
    pub synth_calls: AtomicU64,
}

#[cfg(test)]
impl MockTtsSynthesisBackend {
    pub fn with_en_and_ta_voices(synth_delay: Duration) -> Self {
        let voices = vec![
            TtsVoiceInfo {
                id: "mock-en-david".to_string(),
                name: "Microsoft David - English (United States)".to_string(),
                language: "en-US".to_string(),
                gender: "Male".to_string(),
                vendor: "Microsoft".to_string(),
                engine: "Mock OneCore".to_string(),
                is_english: true,
                is_tamil: false,
            },
            TtsVoiceInfo {
                id: "mock-ta-valluvar".to_string(),
                name: "Microsoft Valluvar - Tamil (India)".to_string(),
                language: "ta-IN".to_string(),
                gender: "Male".to_string(),
                vendor: "Microsoft".to_string(),
                engine: "Mock OneCore".to_string(),
                is_english: false,
                is_tamil: true,
            },
        ];
        Self {
            voices: RwLock::new(voices),
            synth_delay,
            fail_next_synth: AtomicBool::new(false),
            synth_calls: AtomicU64::new(0),
        }
    }
}

#[cfg(test)]
#[async_trait]
impl TtsSynthesisBackend for MockTtsSynthesisBackend {
    async fn list_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>> {
        Ok(self.voices.read().await.clone())
    }

    async fn synthesize_to_pcm(
        &self,
        text: &str,
        voice_id: &str,
        _rate: i32,
    ) -> VoiceResult<SynthesizedAudio> {
        self.synth_calls.fetch_add(1, Ordering::SeqCst);
        if !self.synth_delay.is_zero() {
            tokio::time::sleep(self.synth_delay).await;
        }
        if self.fail_next_synth.swap(false, Ordering::SeqCst) {
            return Err(VoiceError::TtsEngineError(
                "Injected mock synthesis failure".to_string(),
            ));
        }
        let voices = self.voices.read().await;
        if !voices.iter().any(|v| v.id == voice_id) {
            return Err(VoiceError::TtsVoiceNotFound(voice_id.to_string()));
        }
        let sample_count = (text.chars().count().clamp(1, 200)) * 220;
        Ok(SynthesizedAudio {
            samples: vec![4000i16; sample_count],
            sample_rate: 22_050,
            channels: 1,
            duration_ms: ((sample_count as u64) * 1000) / 22_050,
            synthesis_ms: 5,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts_playback::MockPlaybackSink;

    fn make_test_manager(
        backend: Arc<MockTtsSynthesisBackend>,
        playback: Arc<MockPlaybackSink>,
    ) -> Arc<TtsManager> {
        let rm = Arc::new(ResourceManager::new(4096, 3));
        Arc::new(TtsManager::with_backends(backend, playback, rm))
    }

    #[test]
    fn test_language_script_detection() {
        assert!(!contains_tamil_script("Hello NEXORA AI"));
        assert_eq!(
            detect_text_language("Offline TTS ready."),
            TtsLanguage::English
        );
        assert!(contains_tamil_script("வணக்கம் NEXORA"));
        assert_eq!(detect_text_language("வணக்கம்"), TtsLanguage::Tamil);
    }

    #[tokio::test]
    async fn test_empty_and_oversized_input_rejected() {
        let mgr = make_test_manager(
            Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
                Duration::ZERO,
            )),
            Arc::new(MockPlaybackSink::available(Duration::from_millis(5))),
        );

        let empty_err = mgr
            .speak(TtsSpeakRequest {
                text: "   \n\t  ".to_string(),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(empty_err, VoiceError::TtsInvalidInput(_)));

        let oversized_err = mgr
            .speak(TtsSpeakRequest {
                text: "a".repeat(MAX_TTS_TEXT_CHARS + 1),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(oversized_err, VoiceError::TtsInvalidInput(_)));
    }

    #[tokio::test]
    async fn test_auto_voice_resolution_english_and_tamil() {
        let mgr = make_test_manager(
            Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
                Duration::ZERO,
            )),
            Arc::new(MockPlaybackSink::available(Duration::from_millis(5))),
        );

        let en = mgr
            .speak(TtsSpeakRequest {
                text: "System online.".to_string(),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await
            .unwrap();
        assert_eq!(en.resolved_language, "en-US");
        assert_eq!(en.resolved_voice_id, "mock-en-david");

        let ta = mgr
            .speak(TtsSpeakRequest {
                text: "வணக்கம் நண்பா".to_string(),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await
            .unwrap();
        assert_eq!(ta.resolved_language, "ta-IN");
        assert_eq!(ta.resolved_voice_id, "mock-ta-valluvar");

        mgr.shutdown().await;
    }

    #[tokio::test]
    async fn test_bounded_queue_and_clear_queue() {
        let playback = Arc::new(MockPlaybackSink::available(Duration::from_millis(20)));
        let mgr = make_test_manager(
            Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
                Duration::ZERO,
            )),
            playback.clone(),
        );

        // Fill active + 8 queued items cleanly without deadlock
        for i in 0..MAX_TTS_QUEUE_CAPACITY {
            let res = mgr
                .speak(TtsSpeakRequest {
                    text: format!("Sentence {}", i),
                    voice_id: None,
                    language: None,
                    interrupt: false,
                })
                .await;
            assert!(res.is_ok());
        }

        // Wait a tiny moment so worker pops 1st item, or check queue overflow when paused!
        let _ = mgr.pause().await;
        // Ensure queue is full up to MAX_TTS_QUEUE_CAPACITY by queuing until full
        let mut overflowed = false;
        for _ in 0..=MAX_TTS_QUEUE_CAPACITY {
            match mgr
                .speak(TtsSpeakRequest {
                    text: "Overflow check".to_string(),
                    voice_id: None,
                    language: None,
                    interrupt: false,
                })
                .await
            {
                Err(VoiceError::TtsQueueFull) => {
                    overflowed = true;
                    break;
                }
                Ok(_) => {}
                Err(e) => panic!("Unexpected error: {:?}", e),
            }
        }
        assert!(overflowed);

        let cleared = mgr.clear_queue().await;
        assert!(cleared > 0);
        mgr.shutdown().await;
    }

    #[tokio::test]
    async fn test_pause_resume_and_immediate_stop_lifecycle() {
        let playback = Arc::new(MockPlaybackSink::available(Duration::from_millis(15)));
        let mgr = make_test_manager(
            Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
                Duration::ZERO,
            )),
            playback,
        );

        mgr.speak(TtsSpeakRequest {
            text: "Testing interactive pause resume stop lifecycle.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        // Wait until worker reaches Speaking state
        let mut speaking = false;
        for _ in 0..30 {
            if mgr.get_status().await.state == TtsState::Speaking {
                speaking = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(speaking);

        mgr.pause().await.unwrap();
        assert_eq!(mgr.get_status().await.state, TtsState::Paused);

        mgr.resume().await.unwrap();
        assert_eq!(mgr.get_status().await.state, TtsState::Speaking);

        mgr.stop().await.unwrap();
        for _ in 0..20 {
            if mgr.get_status().await.state == TtsState::Idle {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(mgr.get_status().await.state, TtsState::Idle);
        mgr.shutdown().await;
    }

    #[tokio::test]
    async fn test_backend_error_and_recovery_without_stuck_state() {
        let backend = Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
            Duration::ZERO,
        ));
        backend.fail_next_synth.store(true, Ordering::SeqCst);
        let playback = Arc::new(MockPlaybackSink::available(Duration::from_millis(5)));
        let mgr = make_test_manager(backend, playback.clone());

        mgr.speak(TtsSpeakRequest {
            text: "First utterance hits injected error.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        for _ in 0..25 {
            if mgr.get_status().await.state == TtsState::Error {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let err_status = mgr.get_status().await;
        assert_eq!(err_status.state, TtsState::Error);
        assert!(err_status.last_error.is_some());

        // Subsequent speak must recover cleanly and play audio
        mgr.speak(TtsSpeakRequest {
            text: "Second utterance recovers cleanly.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        for _ in 0..40 {
            if playback.total_played_utterances.load(Ordering::SeqCst) == 1
                && mgr.get_status().await.state == TtsState::Idle
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        assert_eq!(playback.total_played_utterances.load(Ordering::SeqCst), 1);
        assert_eq!(mgr.get_status().await.state, TtsState::Idle);
        mgr.shutdown().await;
    }

    #[tokio::test]
    async fn test_resource_constraint_enforced() {
        let rm = Arc::new(ResourceManager::new(512, 3));
        rm.record_model_loaded(500);
        let mgr = Arc::new(TtsManager::with_backends(
            Arc::new(MockTtsSynthesisBackend::with_en_and_ta_voices(
                Duration::ZERO,
            )),
            Arc::new(MockPlaybackSink::available(Duration::from_millis(5))),
            rm,
        ));

        let res = mgr
            .speak(TtsSpeakRequest {
                text: "Check memory limit enforcement.".to_string(),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await;
        assert!(matches!(res, Err(VoiceError::TtsResourceConstraint(_))));
    }
}
