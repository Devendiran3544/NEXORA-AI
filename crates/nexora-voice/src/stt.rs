use crate::audio_wav::{build_whisper_multipart_body, encode_pcm16_wav_in_memory};
use crate::error::{VoiceError, VoiceResult};
use crate::stt_model::SttModelManager;
use async_trait::async_trait;
use nexora_ai::ResourceManager;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, watch, Mutex, RwLock};
use tracing::{info, warn};
use zeroize::Zeroize;

pub const MAX_STT_QUEUE_CAPACITY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SttLanguage {
    #[default]
    Auto,
    English,
    Tamil,
}

impl SttLanguage {
    pub fn as_whisper_code(self) -> &'static str {
        match self {
            SttLanguage::Auto => "auto",
            SttLanguage::English => "en",
            SttLanguage::Tamil => "ta",
        }
    }

    pub fn from_str_lossy(val: &str) -> Self {
        match val.trim().to_lowercase().as_str() {
            "en" | "english" => SttLanguage::English,
            "ta" | "tamil" => SttLanguage::Tamil,
            _ => SttLanguage::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SttState {
    #[default]
    Unloaded,
    LoadingModel,
    Ready,
    Transcribing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttConfig {
    pub model_id: String,
    pub language: SttLanguage,
    pub suppress_non_speech: bool,
    pub max_threads: Option<usize>,
}

impl Default for SttConfig {
    fn default() -> Self {
        Self {
            model_id: "whisper-base-q5_1".to_string(),
            language: SttLanguage::Auto,
            suppress_non_speech: true,
            max_threads: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttSegment {
    pub id: usize,
    pub text: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub no_speech_prob: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttTranscriptionResult {
    pub utterance_id: String,
    pub text: String,
    pub language: String,
    pub detected_language_probability: Option<f32>,
    pub duration_ms: u64,
    pub inference_ms: u64,
    pub real_time_factor: f64,
    pub model_id: String,
    pub is_local: bool,
    pub is_blank_or_noise: bool,
    pub segments: Vec<SttSegment>,
    pub timestamp_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttStatus {
    pub state: SttState,
    pub active_model_id: Option<String>,
    pub language: SttLanguage,
    pub threads: usize,
    pub ram_used_mb: f64,
    pub binary_available: bool,
    pub queue_depth: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttTelemetryEvent {
    pub status: SttStatus,
    pub result: Option<SttTranscriptionResult>,
}

/// Canonical 16kHz mono PCM utterance produced by Phase 3.2 VAD pipeline.
/// Automatically zeroizes raw PCM audio samples from RAM on drop.
#[derive(Debug, Clone)]
pub struct AudioUtterance {
    pub utterance_id: String,
    pub samples_i16: Vec<i16>,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub is_interruption: bool,
}

impl AudioUtterance {
    pub fn from_canonical_pcm(samples_i16: Vec<i16>) -> Self {
        Self::from_pcm_with_origin(samples_i16, false)
    }

    pub fn from_interruption_pcm(samples_i16: Vec<i16>) -> Self {
        Self::from_pcm_with_origin(samples_i16, true)
    }

    pub fn from_pcm_with_origin(samples_i16: Vec<i16>, is_interruption: bool) -> Self {
        let duration_ms = ((samples_i16.len() as f64 / 16_000.0) * 1000.0).round() as u64;
        Self {
            utterance_id: format!("utt-{}", uuid::Uuid::new_v4().simple()),
            samples_i16,
            sample_rate: 16_000,
            channels: 1,
            duration_ms,
            is_interruption,
        }
    }
}

impl Drop for AudioUtterance {
    fn drop(&mut self) {
        self.samples_i16.zeroize();
    }
}

/// Filters Whisper non-speech placeholder tags (`[BLANK_AUDIO]`, `(silence)`, etc.)
/// and identifies high no-speech probability silence segments.
pub fn sanitize_whisper_text(raw: &str, segments: &[SttSegment]) -> (String, bool) {
    let mut cleaned = raw.trim().to_string();
    let blank_markers = [
        "[BLANK_AUDIO]",
        "(BLANK_AUDIO)",
        "[blank_audio]",
        "(silence)",
        "[SILENCE]",
        "[NO_SPEECH]",
        "[MUSIC]",
        "(music)",
        "[INAUDIBLE]",
        "(inaudible)",
    ];
    for marker in &blank_markers {
        cleaned = cleaned.replace(marker, "");
    }
    let cleaned = cleaned.trim().to_string();

    if cleaned.is_empty() {
        return (String::new(), true);
    }

    if !segments.is_empty() {
        let all_non_speech = segments.iter().all(|s| s.no_speech_prob > 0.90);
        if all_non_speech && cleaned.len() < 4 {
            return (String::new(), true);
        }
    }

    (cleaned, false)
}

#[async_trait]
pub trait SttInferenceBackend: Send + Sync {
    fn is_binary_available(&self) -> bool;
    async fn is_loaded(&self) -> bool;
    async fn active_model_id(&self) -> Option<String>;
    async fn measure_ram_mb(&self) -> f64;
    async fn load_model(
        &self,
        model_path: &Path,
        model_id: &str,
        threads: usize,
        ram_budget_mb: usize,
        suppress_non_speech: bool,
    ) -> VoiceResult<()>;
    async fn unload_model(&self) -> VoiceResult<()>;
    async fn transcribe_wav(
        &self,
        wav_bytes: Vec<u8>,
        utterance_id: &str,
        duration_ms: u64,
        language: SttLanguage,
        cancel_rx: watch::Receiver<bool>,
    ) -> VoiceResult<SttTranscriptionResult>;
}

// ============================================================================
// Windows Process Containment (Job Object + RSS Probe)
// ============================================================================

#[cfg(target_os = "windows")]
mod win32_contain {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        PROCESS_VM_READ,
    };

    pub struct JobGuard {
        handle: HANDLE,
    }

    unsafe impl Send for JobGuard {}
    unsafe impl Sync for JobGuard {}

    impl JobGuard {
        pub fn new_with_memory_limit(limit_mb: usize) -> Option<Self> {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }

                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
                info.JobMemoryLimit = limit_mb.max(256) * 1024 * 1024;

                let ok = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    CloseHandle(job);
                    return None;
                }
                Some(Self { handle: job })
            }
        }

        pub fn assign_pid(&self, pid: u32) -> bool {
            unsafe {
                let h_proc = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if h_proc.is_null() {
                    return false;
                }
                let ok = AssignProcessToJobObject(self.handle, h_proc);
                CloseHandle(h_proc);
                ok != 0
            }
        }
    }

    impl Drop for JobGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.handle.is_null() {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    pub fn query_pid_working_set_mb(pid: u32) -> f64 {
        unsafe {
            let h_proc = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if h_proc.is_null() {
                return 0.0;
            }
            let mut counters: PROCESS_MEMORY_COUNTERS = zeroed();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let ok = GetProcessMemoryInfo(h_proc, &mut counters, counters.cb);
            CloseHandle(h_proc);
            if ok != 0 {
                let mb = counters.WorkingSetSize as f64 / (1024.0 * 1024.0);
                (mb * 100.0).round() / 100.0
            } else {
                0.0
            }
        }
    }
}

struct RunningWhisperServer {
    child: Child,
    port: u16,
    model_id: String,
    #[cfg(target_os = "windows")]
    _job: Option<win32_contain::JobGuard>,
}

impl RunningWhisperServer {
    fn terminate(&mut self) {
        let pid = self.child.id();
        let _ = self.child.kill();
        let _ = self.child.wait();
        info!(
            "Terminated whisper-server.exe (PID: {}, model: '{}')",
            pid, self.model_id
        );
    }
}

impl Drop for RunningWhisperServer {
    fn drop(&mut self) {
        self.terminate();
    }
}

pub struct WhisperServerBackend {
    client: Client,
    server: Mutex<Option<RunningWhisperServer>>,
    custom_binary_path: Option<PathBuf>,
}

impl WhisperServerBackend {
    pub fn new(custom_binary_path: Option<PathBuf>) -> Self {
        // Enforce `.no_proxy()` so local 127.0.0.1 loopback NEVER routes through OS proxy settings
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap();
        Self {
            client,
            server: Mutex::new(None),
            custom_binary_path,
        }
    }

    pub fn resolve_binary_path(&self) -> Option<PathBuf> {
        if let Some(ref custom) = self.custom_binary_path {
            if custom.exists() {
                return Some(custom.clone());
            }
        }
        if let Ok(env_bin) = std::env::var("NEXORA_WHISPER_SERVER_BIN") {
            let p = PathBuf::from(env_bin);
            if p.exists() {
                return Some(p);
            }
        }

        let candidates = [
            PathBuf::from("services/ai_sidecar/bin/whisper/whisper-server.exe"),
            PathBuf::from("../services/ai_sidecar/bin/whisper/whisper-server.exe"),
            PathBuf::from("../../services/ai_sidecar/bin/whisper/whisper-server.exe"),
            PathBuf::from("../../../services/ai_sidecar/bin/whisper/whisper-server.exe"),
        ];
        for cand in candidates {
            if cand.exists() {
                return Some(cand);
            }
        }

        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                for rel in [
                    "services/ai_sidecar/bin/whisper/whisper-server.exe",
                    "resources/services/ai_sidecar/bin/whisper/whisper-server.exe",
                    "_up_/services/ai_sidecar/bin/whisper/whisper-server.exe",
                    "bin/whisper/whisper-server.exe",
                ] {
                    let sibling = dir.join(rel);
                    if sibling.exists() {
                        return Some(sibling);
                    }
                }
            }
        }

        None
    }

    fn allocate_loopback_port() -> VoiceResult<u16> {
        let base: u16 = 19_200 + ((std::process::id() as u16) % 4_000);
        for offset in 0..64u16 {
            let candidate = base.saturating_add(offset);
            let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), candidate);
            match TcpStream::connect_timeout(&addr, Duration::from_millis(25)) {
                Ok(_occupied) => continue,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(candidate);
                }
                Err(e) => {
                    warn!("Loopback port probe on {} returned: {}", candidate, e);
                    return Ok(candidate);
                }
            }
        }
        Err(VoiceError::SttEngineError(
            "No free loopback port available for local whisper-server.exe".to_string(),
        ))
    }
}

#[async_trait]
impl SttInferenceBackend for WhisperServerBackend {
    fn is_binary_available(&self) -> bool {
        self.resolve_binary_path().is_some()
    }

    async fn is_loaded(&self) -> bool {
        let mut guard = self.server.lock().await;
        if let Some(ref mut srv) = *guard {
            matches!(srv.child.try_wait(), Ok(None))
        } else {
            false
        }
    }

    async fn active_model_id(&self) -> Option<String> {
        let mut guard = self.server.lock().await;
        if let Some(ref mut srv) = *guard {
            if matches!(srv.child.try_wait(), Ok(None)) {
                return Some(srv.model_id.clone());
            }
        }
        None
    }

    async fn measure_ram_mb(&self) -> f64 {
        let mut guard = self.server.lock().await;
        if let Some(ref mut srv) = *guard {
            if matches!(srv.child.try_wait(), Ok(None)) {
                #[cfg(target_os = "windows")]
                {
                    return win32_contain::query_pid_working_set_mb(srv.child.id());
                }
            }
        }
        0.0
    }

    async fn load_model(
        &self,
        model_path: &Path,
        model_id: &str,
        threads: usize,
        ram_budget_mb: usize,
        suppress_non_speech: bool,
    ) -> VoiceResult<()> {
        let bin_path = self.resolve_binary_path().ok_or_else(|| {
            VoiceError::SttBinaryMissing(
                "whisper-server.exe not found under services/ai_sidecar/bin/whisper/".to_string(),
            )
        })?;

        let canonical_bin = fs_canonicalize_or_self(&bin_path);
        let canonical_model = fs_canonicalize_or_self(model_path);

        // Terminate any existing server process before loading a new model (avoid dual loading)
        self.unload_model().await?;

        let port = Self::allocate_loopback_port()?;
        let clamped_threads = threads.clamp(1, 3);

        info!(
            "Starting offline whisper-server.exe on 127.0.0.1:{} (model: '{}', threads: {}, cpu_only: true)",
            port, model_id, clamped_threads
        );

        let mut cmd = Command::new(&canonical_bin);
        if let Some(parent_dir) = canonical_bin.parent() {
            cmd.current_dir(parent_dir);
        }

        cmd.arg("-m")
            .arg(&canonical_model)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-t")
            .arg(clamped_threads.to_string())
            .arg("--no-gpu");

        if suppress_non_speech {
            cmd.arg("-sns");
        }

        cmd.stdout(Stdio::null()).stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|e| {
            VoiceError::SttEngineError(format!("Failed spawning whisper-server.exe: {}", e))
        })?;

        #[cfg(target_os = "windows")]
        let job = {
            let limit_mb = ram_budget_mb.saturating_add(512).max(512);
            let j = win32_contain::JobGuard::new_with_memory_limit(limit_mb);
            if let Some(ref guard) = j {
                let _ = guard.assign_pid(child.id());
            }
            j
        };

        // Wait up to 20s for /health readiness on 127.0.0.1 loopback
        let health_url = format!("http://127.0.0.1:{}/health", port);
        let start = Instant::now();
        let mut ready = false;
        while start.elapsed() < Duration::from_secs(20) {
            if let Ok(Some(exit_status)) = child.try_wait() {
                return Err(VoiceError::SttEngineError(format!(
                    "whisper-server.exe exited unexpectedly during model load ({})",
                    exit_status
                )));
            }

            match self
                .client
                .get(&health_url)
                .timeout(Duration::from_millis(500))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    ready = true;
                    break;
                }
                _ => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }

        if !ready {
            let _ = child.kill();
            let _ = child.wait();
            return Err(VoiceError::SttEngineError(
                "Timed out waiting for whisper-server.exe readiness on 127.0.0.1".to_string(),
            ));
        }

        let mut guard = self.server.lock().await;
        *guard = Some(RunningWhisperServer {
            child,
            port,
            model_id: model_id.to_string(),
            #[cfg(target_os = "windows")]
            _job: job,
        });

        info!(
            "Offline whisper.cpp engine ready on 127.0.0.1:{} (model: '{}')",
            port, model_id
        );
        Ok(())
    }

    async fn unload_model(&self) -> VoiceResult<()> {
        let mut guard = self.server.lock().await;
        if let Some(mut srv) = guard.take() {
            srv.terminate();
        }
        Ok(())
    }

    async fn transcribe_wav(
        &self,
        mut wav_bytes: Vec<u8>,
        utterance_id: &str,
        duration_ms: u64,
        language: SttLanguage,
        mut cancel_rx: watch::Receiver<bool>,
    ) -> VoiceResult<SttTranscriptionResult> {
        let (port, model_id) = {
            let mut guard = self.server.lock().await;
            let srv = guard.as_mut().ok_or(VoiceError::SttModelNotLoaded)?;
            if !matches!(srv.child.try_wait(), Ok(None)) {
                *guard = None;
                return Err(VoiceError::SttEngineError(
                    "whisper-server.exe backend exited unexpectedly".to_string(),
                ));
            }
            (srv.port, srv.model_id.clone())
        };

        let url = format!("http://127.0.0.1:{}/inference", port);
        let lang_code = language.as_whisper_code();
        let (content_type, mut body) =
            build_whisper_multipart_body(&wav_bytes, lang_code, 0.0, "verbose_json");

        // Zeroize temporary WAV byte copy immediately once embedded into request buffer
        wav_bytes.zeroize();

        let start = Instant::now();
        let req_future = self
            .client
            .post(&url)
            .header("Content-Type", content_type)
            .body(body.clone())
            .send();

        body.zeroize();

        let resp = tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    return Err(VoiceError::SttCancelled);
                }
                return Err(VoiceError::SttCancelled);
            }
            res = req_future => {
                res.map_err(|e| VoiceError::SttEngineError(format!("Local STT HTTP request failed: {}", e)))?
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let err_txt = resp.text().await.unwrap_or_default();
            return Err(VoiceError::SttEngineError(format!(
                "whisper-server returned HTTP {}: {}",
                status, err_txt
            )));
        }

        let payload: serde_json::Value = resp.json().await.map_err(|e| {
            VoiceError::SttEngineError(format!("Invalid JSON response from whisper-server: {}", e))
        })?;

        let inference_ms = start.elapsed().as_millis() as u64;
        let audio_secs = (duration_ms as f64 / 1000.0).max(0.05);
        let rtf = ((inference_ms as f64 / 1000.0) / audio_secs * 1000.0).round() / 1000.0;

        let raw_text = payload["text"].as_str().unwrap_or_default();
        let detected_lang = payload["detected_language"]
            .as_str()
            .or_else(|| payload["language"].as_str())
            .unwrap_or(lang_code)
            .to_string();
        let detected_prob = payload["detected_language_probability"]
            .as_f64()
            .map(|p| p as f32);

        let segments: Vec<SttSegment> = payload["segments"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(idx, s)| SttSegment {
                        id: s["id"].as_u64().unwrap_or(idx as u64) as usize,
                        text: s["text"].as_str().unwrap_or_default().trim().to_string(),
                        start_sec: s["start"].as_f64().unwrap_or(0.0),
                        end_sec: s["end"].as_f64().unwrap_or(0.0),
                        no_speech_prob: s["no_speech_prob"].as_f64().unwrap_or(0.0) as f32,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let (cleaned_text, is_blank_or_noise) = sanitize_whisper_text(raw_text, &segments);

        Ok(SttTranscriptionResult {
            utterance_id: utterance_id.to_string(),
            text: cleaned_text,
            language: detected_lang,
            detected_language_probability: detected_prob,
            duration_ms,
            inference_ms,
            real_time_factor: rtf,
            model_id,
            is_local: true,
            is_blank_or_noise,
            segments,
            timestamp_utc: chrono::Utc::now().to_rfc3339(),
        })
    }
}

fn fs_canonicalize_or_self(path: &Path) -> PathBuf {
    // Strip Windows extended-length UNC prefix `\\?\` when passing args to external C/C++ tools
    match std::fs::canonicalize(path) {
        Ok(p) => {
            let s = p.to_string_lossy();
            if let Some(stripped) = s.strip_prefix(r"\\?\") {
                PathBuf::from(stripped)
            } else {
                p
            }
        }
        Err(_) => path.to_path_buf(),
    }
}

// ============================================================================
// High-Level STT Orchestrator & Bounded Queue Manager
// ============================================================================

pub struct SttManager {
    model_manager: Arc<SttModelManager>,
    resource_manager: Arc<ResourceManager>,
    backend: Arc<dyn SttInferenceBackend>,
    config: RwLock<SttConfig>,
    state: RwLock<SttState>,
    last_error: RwLock<Option<String>>,
    last_result: RwLock<Option<SttTranscriptionResult>>,
    telemetry_tx: broadcast::Sender<SttTelemetryEvent>,
    queue_tx: RwLock<Option<mpsc::Sender<AudioUtterance>>>,
    queue_depth: Arc<AtomicUsize>,
    active_cancel_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    worker_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl SttManager {
    pub fn new(
        model_manager: Arc<SttModelManager>,
        resource_manager: Arc<ResourceManager>,
    ) -> Self {
        Self::with_backend(
            model_manager,
            resource_manager,
            Arc::new(WhisperServerBackend::new(None)),
        )
    }

    pub fn with_backend(
        model_manager: Arc<SttModelManager>,
        resource_manager: Arc<ResourceManager>,
        backend: Arc<dyn SttInferenceBackend>,
    ) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            model_manager,
            resource_manager,
            backend,
            config: RwLock::new(SttConfig::default()),
            state: RwLock::new(SttState::Unloaded),
            last_error: RwLock::new(None),
            last_result: RwLock::new(None),
            telemetry_tx: tx,
            queue_tx: RwLock::new(None),
            queue_depth: Arc::new(AtomicUsize::new(0)),
            active_cancel_tx: Arc::new(Mutex::new(None)),
            worker_handle: Mutex::new(None),
        }
    }

    pub fn model_manager(&self) -> Arc<SttModelManager> {
        self.model_manager.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SttTelemetryEvent> {
        self.telemetry_tx.subscribe()
    }

    pub async fn get_config(&self) -> SttConfig {
        self.config.read().await.clone()
    }

    pub async fn update_config(
        &self,
        language: Option<SttLanguage>,
        model_id: Option<String>,
        suppress_non_speech: Option<bool>,
        max_threads: Option<usize>,
    ) -> SttConfig {
        let mut cfg = self.config.write().await;
        if let Some(l) = language {
            cfg.language = l;
        }
        if let Some(m) = model_id {
            cfg.model_id = m;
        }
        if let Some(s) = suppress_non_speech {
            cfg.suppress_non_speech = s;
        }
        if let Some(t) = max_threads {
            cfg.max_threads = Some(t.clamp(1, 3));
        }
        let cloned = cfg.clone();
        drop(cfg);
        self.emit_status(None).await;
        cloned
    }

    pub async fn status(&self) -> SttStatus {
        let state = *self.state.read().await;
        let active_model_id = self.backend.active_model_id().await;
        let cfg = self.config.read().await;
        let threads = cfg
            .max_threads
            .unwrap_or_else(|| self.resource_manager.get_stt_threads())
            .clamp(1, self.resource_manager.get_recommended_threads().max(1));
        let ram_used_mb = self.backend.measure_ram_mb().await;
        let last_err = self.last_error.read().await.clone();

        SttStatus {
            state,
            active_model_id,
            language: cfg.language,
            threads,
            ram_used_mb,
            binary_available: self.backend.is_binary_available(),
            queue_depth: self.queue_depth.load(Ordering::SeqCst),
            last_error: last_err,
        }
    }

    async fn emit_status(&self, result: Option<SttTranscriptionResult>) {
        let st = self.status().await;
        let _ = self
            .telemetry_tx
            .send(SttTelemetryEvent { status: st, result });
    }

    pub async fn last_result(&self) -> Option<SttTranscriptionResult> {
        self.last_result.read().await.clone()
    }

    /// Ensures the bounded async transcription worker is spawned and returns a cloned sender.
    pub async fn ensure_worker_started(self: &Arc<Self>) -> mpsc::Sender<AudioUtterance> {
        {
            let guard = self.queue_tx.read().await;
            if let Some(ref tx) = *guard {
                if !tx.is_closed() {
                    return tx.clone();
                }
            }
        }

        let (tx, mut rx) = mpsc::channel::<AudioUtterance>(MAX_STT_QUEUE_CAPACITY);
        {
            let mut w_guard = self.queue_tx.write().await;
            *w_guard = Some(tx.clone());
        }

        let mgr = Arc::clone(self);
        let handle = tokio::spawn(async move {
            info!(
                "Offline STT worker started (bounded queue capacity: {})",
                MAX_STT_QUEUE_CAPACITY
            );
            while let Some(utterance) = rx.recv().await {
                mgr.queue_depth.fetch_sub(1, Ordering::SeqCst);
                if let Err(err) = mgr.transcribe_utterance(&utterance).await {
                    if !matches!(err, VoiceError::SttCancelled) {
                        warn!(
                            "STT queue utterance processing finished with notice: {}",
                            err
                        );
                    }
                }
            }
            info!("Offline STT worker terminated.");
        });

        let mut h_guard = self.worker_handle.lock().await;
        if let Some(prev) = h_guard.take() {
            prev.abort();
        }
        *h_guard = Some(handle);
        tx
    }

    /// Non-blocking submission of a finalized VAD utterance into the bounded STT queue.
    /// Safe to invoke from real-time audio pipelines without ever stalling audio capture.
    pub async fn enqueue_utterance(self: &Arc<Self>, utterance: AudioUtterance) -> VoiceResult<()> {
        let tx = self.ensure_worker_started().await;
        match tx.try_send(utterance) {
            Ok(()) => {
                self.queue_depth.fetch_add(1, Ordering::SeqCst);
                self.emit_status(None).await;
                Ok(())
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                warn!(
                    "STT queue is full (capacity {}), dropping incoming utterance cleanly",
                    MAX_STT_QUEUE_CAPACITY
                );
                Err(VoiceError::SttQueueFull)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => Err(VoiceError::SttEngineError(
                "STT worker queue is closed".to_string(),
            )),
        }
    }

    /// Loads an already-downloaded and integrity-verified Whisper model into CPU memory.
    /// Enforces Phase 2.2 ResourceManager headroom and unloads any prior STT model first.
    pub async fn load_model(&self, model_id: &str) -> VoiceResult<SttStatus> {
        if !self.backend.is_binary_available() {
            let err = VoiceError::SttBinaryMissing(
                "whisper-server.exe binary missing under services/ai_sidecar/bin/whisper/"
                    .to_string(),
            );
            *self.last_error.write().await = Some(err.to_string());
            *self.state.write().await = SttState::Error;
            self.emit_status(None).await;
            return Err(err);
        }

        // Verify presence, GGML magic header, and SHA-256 checksum
        let model = match self.model_manager.verify_before_load(model_id).await {
            Ok(m) => m,
            Err(e) => {
                *self.last_error.write().await = Some(e.to_string());
                *self.state.write().await = SttState::Error;
                self.emit_status(None).await;
                return Err(e);
            }
        };

        // Pre-admission resource check against combined LLM + STT pool ceiling & 1,500 MB OS reserve
        if let Err(e) = self
            .resource_manager
            .validate_stt_admission(model.ram_required_mb)
        {
            let err = VoiceError::SttResourceConstraint(e.to_string());
            *self.last_error.write().await = Some(err.to_string());
            *self.state.write().await = SttState::Error;
            self.emit_status(None).await;
            return Err(err);
        }

        self.cancel_transcription().await;
        *self.last_error.write().await = None;
        *self.state.write().await = SttState::LoadingModel;
        self.emit_status(None).await;

        let path = PathBuf::from(model.installed_path.as_deref().unwrap_or_default());
        let cfg = self.config.read().await.clone();
        let threads = cfg
            .max_threads
            .unwrap_or_else(|| self.resource_manager.get_stt_threads())
            .clamp(1, self.resource_manager.get_recommended_threads().max(1));

        match self
            .backend
            .load_model(
                &path,
                &model.id,
                threads,
                model.ram_required_mb,
                cfg.suppress_non_speech,
            )
            .await
        {
            Ok(()) => {
                self.resource_manager
                    .record_stt_loaded(model.ram_required_mb);
                self.resource_manager.touch_stt_activity().await;
                self.model_manager
                    .set_active_model_id(Some(model.id.clone()))
                    .await;
                {
                    let mut c = self.config.write().await;
                    c.model_id = model.id;
                }
                *self.state.write().await = SttState::Ready;
                self.emit_status(None).await;
                Ok(self.status().await)
            }
            Err(e) => {
                self.resource_manager.record_stt_unloaded();
                self.model_manager.set_active_model_id(None).await;
                *self.last_error.write().await = Some(e.to_string());
                *self.state.write().await = SttState::Error;
                self.emit_status(None).await;
                Err(e)
            }
        }
    }

    pub async fn unload_model(&self) -> VoiceResult<SttStatus> {
        self.cancel_transcription().await;
        self.backend.unload_model().await?;
        self.resource_manager.record_stt_unloaded();
        self.model_manager.set_active_model_id(None).await;
        *self.last_error.write().await = None;
        *self.state.write().await = SttState::Unloaded;
        self.emit_status(None).await;
        Ok(self.status().await)
    }

    pub async fn cancel_transcription(&self) -> bool {
        let mut guard = self.active_cancel_tx.lock().await;
        if let Some(tx) = guard.take() {
            let _ = tx.send(true);
            info!("Cancelled active offline STT transcription");
            true
        } else {
            false
        }
    }

    /// Transcribes canonical 16kHz mono i16 PCM audio strictly offline and in memory.
    pub async fn transcribe_utterance(
        &self,
        utterance: &AudioUtterance,
    ) -> VoiceResult<SttTranscriptionResult> {
        if !self.backend.is_loaded().await {
            let err = VoiceError::SttModelNotLoaded;
            *self.last_error.write().await = Some(err.to_string());
            self.emit_status(None).await;
            return Err(err);
        }

        // Convert PCM i16 -> RIFF WAV strictly in memory (zero disk writes)
        let wav_bytes = encode_pcm16_wav_in_memory(
            &utterance.samples_i16,
            utterance.sample_rate,
            utterance.channels,
        )?;

        let language = self.config.read().await.language;
        let (cancel_tx, cancel_rx) = watch::channel(false);
        {
            let mut c_guard = self.active_cancel_tx.lock().await;
            *c_guard = Some(cancel_tx);
        }

        *self.last_error.write().await = None;
        *self.state.write().await = SttState::Transcribing;
        self.emit_status(None).await;

        let res = self
            .backend
            .transcribe_wav(
                wav_bytes,
                &utterance.utterance_id,
                utterance.duration_ms,
                language,
                cancel_rx,
            )
            .await;

        {
            let mut c_guard = self.active_cancel_tx.lock().await;
            *c_guard = None;
        }

        match res {
            Ok(result) => {
                self.resource_manager.touch_stt_activity().await;
                *self.last_result.write().await = Some(result.clone());
                *self.state.write().await = SttState::Ready;
                self.emit_status(Some(result.clone())).await;
                Ok(result)
            }
            Err(VoiceError::SttCancelled) => {
                *self.state.write().await = if self.backend.is_loaded().await {
                    SttState::Ready
                } else {
                    SttState::Unloaded
                };
                self.emit_status(None).await;
                Err(VoiceError::SttCancelled)
            }
            Err(e) => {
                *self.last_error.write().await = Some(e.to_string());
                *self.state.write().await = if self.backend.is_loaded().await {
                    SttState::Ready
                } else {
                    SttState::Error
                };
                self.emit_status(None).await;
                Err(e)
            }
        }
    }

    pub async fn shutdown(&self) {
        self.cancel_transcription().await;
        {
            let mut q = self.queue_tx.write().await;
            *q = None;
        }
        {
            let mut h_guard = self.worker_handle.lock().await;
            if let Some(h) = h_guard.take() {
                h.abort();
            }
        }
        let _ = self.unload_model().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::AtomicBool;

    struct MockSttBackend {
        loaded: Arc<AtomicBool>,
        active_id: Arc<RwLock<Option<String>>>,
        simulated_delay_ms: u64,
        fail_next: Arc<AtomicBool>,
        response_text: Arc<RwLock<String>>,
        calls: Arc<AtomicUsize>,
    }

    impl MockSttBackend {
        fn new(delay_ms: u64, text: &str) -> Self {
            Self {
                loaded: Arc::new(AtomicBool::new(false)),
                active_id: Arc::new(RwLock::new(None)),
                simulated_delay_ms: delay_ms,
                fail_next: Arc::new(AtomicBool::new(false)),
                response_text: Arc::new(RwLock::new(text.to_string())),
                calls: Arc::new(AtomicUsize::new(0)),
            }
        }
    }

    #[async_trait]
    impl SttInferenceBackend for MockSttBackend {
        fn is_binary_available(&self) -> bool {
            true
        }
        async fn is_loaded(&self) -> bool {
            self.loaded.load(Ordering::SeqCst)
        }
        async fn active_model_id(&self) -> Option<String> {
            self.active_id.read().await.clone()
        }
        async fn measure_ram_mb(&self) -> f64 {
            if self.loaded.load(Ordering::SeqCst) {
                165.0
            } else {
                0.0
            }
        }
        async fn load_model(
            &self,
            _model_path: &Path,
            model_id: &str,
            _threads: usize,
            _ram_budget_mb: usize,
            _suppress_non_speech: bool,
        ) -> VoiceResult<()> {
            self.loaded.store(true, Ordering::SeqCst);
            *self.active_id.write().await = Some(model_id.to_string());
            Ok(())
        }
        async fn unload_model(&self) -> VoiceResult<()> {
            self.loaded.store(false, Ordering::SeqCst);
            *self.active_id.write().await = None;
            Ok(())
        }
        async fn transcribe_wav(
            &self,
            _wav_bytes: Vec<u8>,
            utterance_id: &str,
            duration_ms: u64,
            language: SttLanguage,
            mut cancel_rx: watch::Receiver<bool>,
        ) -> VoiceResult<SttTranscriptionResult> {
            self.calls.fetch_add(1, Ordering::SeqCst);

            if self.fail_next.swap(false, Ordering::SeqCst) {
                return Err(VoiceError::SttEngineError(
                    "Simulated inference failure".to_string(),
                ));
            }

            if self.simulated_delay_ms > 0 {
                tokio::select! {
                    _ = cancel_rx.changed() => {
                        return Err(VoiceError::SttCancelled);
                    }
                    _ = tokio::time::sleep(Duration::from_millis(self.simulated_delay_ms)) => {}
                }
            }

            let raw = self.response_text.read().await.clone();
            let segments = vec![SttSegment {
                id: 0,
                text: raw.clone(),
                start_sec: 0.0,
                end_sec: duration_ms as f64 / 1000.0,
                no_speech_prob: if raw.contains("BLANK_AUDIO") {
                    0.95
                } else {
                    0.05
                },
            }];
            let (cleaned, blank) = sanitize_whisper_text(&raw, &segments);

            Ok(SttTranscriptionResult {
                utterance_id: utterance_id.to_string(),
                text: cleaned,
                language: language.as_whisper_code().to_string(),
                detected_language_probability: Some(0.94),
                duration_ms,
                inference_ms: self.simulated_delay_ms.max(10),
                real_time_factor: 0.15,
                model_id: self
                    .active_id
                    .read()
                    .await
                    .clone()
                    .unwrap_or_else(|| "mock-whisper".to_string()),
                is_local: true,
                is_blank_or_noise: blank,
                segments,
                timestamp_utc: chrono::Utc::now().to_rfc3339(),
            })
        }
    }

    fn write_valid_mock_tiny_model(dir: &Path) -> PathBuf {
        // Compute exact expected size/hash mismatch bypass? No: verify_before_load checks sha256!
        // Wait: for unit tests on mock model files, we can compute real sha256 or use tiny payload?
        // SttModelManager catalogue enforces official size & sha256 for real models!
        // So let's verify SttManager error behavior on missing/corrupted models cleanly,
        // AND test mock backend directly with SttManager where load succeeds!
        dir.join("ggml-tiny-q5_1.bin")
    }

    #[test]
    fn test_sanitize_blank_audio_and_markers() {
        let segs = vec![SttSegment {
            id: 0,
            text: "[BLANK_AUDIO]".to_string(),
            start_sec: 0.0,
            end_sec: 1.0,
            no_speech_prob: 0.95,
        }];
        let (clean, is_blank) = sanitize_whisper_text(" [BLANK_AUDIO]\n", &segs);
        assert!(is_blank);
        assert_eq!(clean, "");

        let (clean2, is_blank2) = sanitize_whisper_text("Hello world", &[]);
        assert!(!is_blank2);
        assert_eq!(clean2, "Hello world");
    }

    #[tokio::test]
    async fn test_stt_transcribe_fails_cleanly_when_model_unloaded() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_unload_{}", uuid::Uuid::new_v4()));
        let mm = Arc::new(SttModelManager::new(Some(temp_dir.clone())));
        let rm = Arc::new(ResourceManager::default());
        let backend = Arc::new(MockSttBackend::new(10, "Test speech"));
        let stt = Arc::new(SttManager::with_backend(mm, rm, backend));

        let utt = AudioUtterance::from_canonical_pcm(vec![100i16; 1600]);
        let res = stt.transcribe_utterance(&utt).await;
        assert!(matches!(res, Err(VoiceError::SttModelNotLoaded)));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_stt_mock_lifecycle_transcription_cancellation_and_queue_overflow() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_mock_{}", uuid::Uuid::new_v4()));
        let mm = Arc::new(SttModelManager::new(Some(temp_dir.clone())));
        let rm = Arc::new(ResourceManager::default());
        let backend = Arc::new(MockSttBackend::new(250, "Offline transcription works"));
        let stt = Arc::new(SttManager::with_backend(
            mm.clone(),
            rm.clone(),
            backend.clone(),
        ));

        // Manually mark mock backend loaded to isolate lifecycle, queue, cancellation & resource state
        backend
            .load_model(
                &write_valid_mock_tiny_model(&temp_dir),
                "whisper-base-q5_1",
                2,
                185,
                true,
            )
            .await
            .unwrap();
        rm.record_stt_loaded(185);
        *stt.state.write().await = SttState::Ready;

        // 1. Verify transcription succeeds in memory
        let stt_fast = Arc::new(SttManager::with_backend(
            mm.clone(),
            rm.clone(),
            Arc::new(MockSttBackend::new(10, "Vanakkam Nexora")),
        ));
        stt_fast
            .backend
            .load_model(Path::new("mock"), "whisper-base-q5_1", 2, 185, true)
            .await
            .unwrap();
        *stt_fast.state.write().await = SttState::Ready;

        let utt = AudioUtterance::from_canonical_pcm(vec![500i16; 3200]);
        let out = stt_fast.transcribe_utterance(&utt).await.unwrap();
        assert_eq!(out.text, "Vanakkam Nexora");
        assert!(out.is_local);

        // 2. Verify active transcription cancellation
        let stt_slow = stt.clone();
        let utt2 = AudioUtterance::from_canonical_pcm(vec![400i16; 3200]);
        let task = tokio::spawn({
            let mgr = stt_slow.clone();
            async move { mgr.transcribe_utterance(&utt2).await }
        });
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(stt_slow.cancel_transcription().await);
        let cancel_res = task.await.unwrap();
        assert!(matches!(cancel_res, Err(VoiceError::SttCancelled)));

        // 3. Verify bounded queue overflow drops gracefully without blocking
        let _tx = stt_slow.ensure_worker_started().await;
        // Flood beyond capacity + worker slot
        let mut rejected_count = 0usize;
        for _ in 0..10 {
            let u = AudioUtterance::from_canonical_pcm(vec![100i16; 1600]);
            if matches!(
                stt_slow.enqueue_utterance(u).await,
                Err(VoiceError::SttQueueFull)
            ) {
                rejected_count += 1;
            }
        }
        assert!(
            rejected_count > 0,
            "Expected bounded queue to enforce MAX_STT_QUEUE_CAPACITY"
        );

        // 4. Verify unload & shutdown clean up resources
        stt_slow.shutdown().await;
        assert_eq!(rm.get_loaded_stt_ram_mb(), 0);
        assert_eq!(stt_slow.status().await.state, SttState::Unloaded);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_stt_resource_admission_rejects_oversized_load_when_llm_active() {
        let rm = Arc::new(ResourceManager::new(2048, 3));
        // Simulate Qwen 2.5 1.5B already consuming 1,650 MB of the 2,048 MB pool
        rm.record_model_loaded(1650);

        // whisper-base-q5_1 (185 MB) -> 1650 + 185 = 1835 <= 2048 -> Allowed
        assert!(rm.validate_stt_headroom(185, 6000).is_ok());

        // whisper-small-q5_1 (480 MB) -> 1650 + 480 = 2130 > 2048 -> Rejected
        assert!(rm.validate_stt_headroom(480, 6000).is_err());

        // Insufficient OS RAM below mandatory 1,500 MB safety buffer -> Rejected
        assert!(rm.validate_stt_headroom(185, 1600).is_err());
    }

    #[tokio::test]
    async fn test_stt_missing_or_corrupted_model_load_fails_gracefully() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_err_{}", uuid::Uuid::new_v4()));
        let mm = Arc::new(SttModelManager::new(Some(temp_dir.clone())));
        let rm = Arc::new(ResourceManager::default());
        let stt = SttManager::with_backend(mm, rm, Arc::new(MockSttBackend::new(10, "hi")));

        // Missing file -> SttModelNotInstalled
        let res_missing = stt.load_model("whisper-base-q5_1").await;
        assert!(matches!(
            res_missing,
            Err(VoiceError::SttModelNotInstalled(_))
        ));

        // Write invalid corrupt file -> SttModelCorrupted
        let bad_path = temp_dir.join("ggml-base-q5_1.bin");
        let mut f = std::fs::File::create(&bad_path).unwrap();
        f.write_all(b"CORRUPTED_BYTES").unwrap();
        let res_corrupt = stt.load_model("whisper-base-q5_1").await;
        assert!(matches!(res_corrupt, Err(VoiceError::SttModelCorrupted(_))));

        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
