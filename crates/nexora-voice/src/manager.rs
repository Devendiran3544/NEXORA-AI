use crate::barge_in::{BargeInConfig, BargeInDetector, BargeInEvent};
use crate::capture::{AudioCaptureStream, AudioDeviceInfo, AudioDeviceManager};
use crate::denoiser::AudioDenoiser;
use crate::error::{VoiceError, VoiceResult};
use crate::format::{downmix_to_mono, f32_to_i16, AudioResampler, CANONICAL_SAMPLE_RATE};
use crate::state::{AudioState, AudioStateMachine};
use crate::stt::AudioUtterance;
use crate::tts_playback::{PlaybackReferenceSnapshot, PlaybackReferenceState};
use crate::vad::{VadConfig, VadDecision, VoiceActivityDetector, VAD_FRAME_SIZE};
use cpal::traits::DeviceTrait;
use crossbeam_channel::{bounded, Receiver};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, mpsc, Mutex, Notify, RwLock};
use tracing::{error, info, warn};
use zeroize::Zeroize;

/// Safety ceiling: Maximum 30 seconds of 16kHz mono audio (~1.92 MB RAM)
pub const MAX_UTTERANCE_SAMPLES: usize = 16_000 * 30;

/// 240 ms circular pre-roll (8 x 30ms frames @ 16kHz = 3,840 samples) so initial words
/// during VAD confirmation or barge-in are never truncated.
pub const PRE_ROLL_FRAMES: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    pub device_name: Option<String>,
    pub rnnoise_enabled: bool,
    pub vad_sensitivity: f32,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            device_name: None,
            rnnoise_enabled: true,
            vad_sensitivity: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub state: AudioState,
    pub device_name: String,
    pub rnnoise_enabled: bool,
    pub vad_sensitivity: f32,
    pub is_speech_active: bool,
    pub audio_level_dbfs: f32,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceTelemetryEvent {
    pub state: AudioState,
    pub is_speech: bool,
    pub audio_level_dbfs: f32,
    pub speech_probability: f32,
    pub state_changed: bool,
}

/// Deterministic, self-contained 16kHz canonical frame processor coordinating VAD,
/// bounded pre-roll buffering, playback-aware barge-in detection, and safe utterance flushing.
pub struct VoiceFramePipeline {
    vad: VoiceActivityDetector,
    barge_in: BargeInDetector,
    pre_roll: VecDeque<Vec<f32>>,
    interruption_latched: bool,
    interruption_quiet_frames: usize,
}

impl VoiceFramePipeline {
    pub fn new(vad_sensitivity: f32, barge_in_cfg: BargeInConfig) -> Self {
        Self {
            vad: VoiceActivityDetector::new(VadConfig {
                sensitivity: vad_sensitivity,
                min_speech_frames: 3,
                silence_hangover_frames: 15,
            }),
            barge_in: BargeInDetector::new(barge_in_cfg),
            pre_roll: VecDeque::with_capacity(PRE_ROLL_FRAMES + 1),
            interruption_latched: false,
            interruption_quiet_frames: 0,
        }
    }

    pub fn update_barge_in_config(&mut self, cfg: BargeInConfig) {
        self.barge_in.update_config(cfg);
    }

    pub fn update_vad_sensitivity(&mut self, sensitivity: f32) {
        self.vad.set_sensitivity(sensitivity);
    }

    pub fn clear_buffers(&mut self) {
        for mut f in self.pre_roll.drain(..) {
            f.zeroize();
        }
        self.interruption_latched = false;
        self.interruption_quiet_frames = 0;
        self.vad.reset();
        self.barge_in.reset();
    }

    pub fn is_interruption_latched(&self) -> bool {
        self.interruption_latched
    }

    /// Processes a single canonical 30ms frame (480 samples @ 16kHz).
    /// Returns `(VadDecision, Option<BargeInEvent>, bool /* finalized_utterance */, bool /* false_trigger_suppressed */)`.
    pub fn process_canonical_frame(
        &mut self,
        frame: &[f32],
        sm: &AudioStateMachine,
        utterance_buf: &mut Vec<f32>,
        last_completed: &mut Option<Vec<i16>>,
        utterance_sink: &Option<mpsc::Sender<AudioUtterance>>,
        playback_snapshot: PlaybackReferenceSnapshot,
    ) -> (VadDecision, Option<BargeInEvent>, bool, bool) {
        let vad_decision = self.vad.process_frame(frame);
        let barge_decision = self
            .barge_in
            .evaluate_frame(frame, &vad_decision, playback_snapshot);

        let cur = sm.current();
        let mut barge_event = None;
        let mut flushed_utterance = false;
        let mut transitioned_this_frame = false;

        // Maintain bounded 240ms circular pre-roll while idle/listening prior to active utterance capture
        if cur == AudioState::Listening {
            if self.pre_roll.len() >= PRE_ROLL_FRAMES {
                if let Some(mut old) = self.pre_roll.pop_front() {
                    old.zeroize();
                }
            }
            self.pre_roll.push_back(frame.to_vec());
        }

        if barge_decision.interruption_triggered && !self.interruption_latched {
            self.interruption_latched = true;
            self.interruption_quiet_frames = 0;
            transitioned_this_frame = true;
            if cur == AudioState::Listening {
                let _ = sm.transition(AudioState::SpeechDetected);
            }
            self.drain_pre_roll_into(utterance_buf);
            barge_event = Some(BargeInEvent {
                epoch_ms: self.barge_in.elapsed_ms(),
                confidence: barge_decision.confidence,
                energy_dbfs: barge_decision.energy_dbfs,
                zcr: 0.1,
                playback_was_active: playback_snapshot.is_playing,
                confirmed_frames: barge_decision.speech_streak,
            });
        } else if barge_decision.suppress_vad_to_stt && !self.interruption_latched {
            // Playback or echo tail active and no human interruption confirmed:
            // never allow loudspeaker bleed to enter STT utterance buffers.
            if cur == AudioState::SpeechDetected {
                let _ = sm.transition(AudioState::Listening);
                utterance_buf.zeroize();
                utterance_buf.clear();
            }
            return (
                VadDecision {
                    is_speech: false,
                    speech_probability: 0.0,
                    energy_dbfs: vad_decision.energy_dbfs,
                    state_changed: cur == AudioState::SpeechDetected,
                },
                None,
                false,
                barge_decision.false_trigger_suppressed,
            );
        }

        let updated_state = sm.current();
        if self.interruption_latched {
            if !transitioned_this_frame {
                if vad_decision.is_speech {
                    self.interruption_quiet_frames = 0;
                    Self::append_bounded(utterance_buf, frame);
                } else if updated_state == AudioState::SpeechDetected {
                    self.interruption_quiet_frames += 1;
                    // Hangover completes either when VAD finishes silence hangover or 15 consecutive quiet frames pass
                    if vad_decision.state_changed || self.interruption_quiet_frames >= 15 {
                        let _ = sm.transition(AudioState::Listening);
                        flushed_utterance = VoiceManager::flush_utterance_samples(
                            utterance_buf,
                            last_completed,
                            utterance_sink,
                            VAD_FRAME_SIZE,
                            true,
                        );
                        self.interruption_latched = false;
                        self.interruption_quiet_frames = 0;
                    } else {
                        Self::append_bounded(utterance_buf, frame);
                    }
                }
            }
        } else if vad_decision.is_speech && updated_state == AudioState::Listening {
            let _ = sm.transition(AudioState::SpeechDetected);
            self.drain_pre_roll_into(utterance_buf);
        } else if !vad_decision.is_speech && updated_state == AudioState::SpeechDetected {
            let _ = sm.transition(AudioState::Listening);
            flushed_utterance = VoiceManager::flush_utterance_samples(
                utterance_buf,
                last_completed,
                utterance_sink,
                VAD_FRAME_SIZE,
                false,
            );
        } else if updated_state == AudioState::SpeechDetected {
            Self::append_bounded(utterance_buf, frame);
        }

        (
            vad_decision,
            barge_event,
            flushed_utterance,
            barge_decision.false_trigger_suppressed,
        )
    }

    fn drain_pre_roll_into(&mut self, utterance_buf: &mut Vec<f32>) {
        while let Some(mut f) = self.pre_roll.pop_front() {
            Self::append_bounded(utterance_buf, &f);
            f.zeroize();
        }
    }

    fn append_bounded(utterance_buf: &mut Vec<f32>, frame: &[f32]) {
        if utterance_buf.len() + frame.len() <= MAX_UTTERANCE_SAMPLES {
            utterance_buf.extend_from_slice(frame);
        } else {
            warn!("Utterance buffer safety ceiling reached (30s). Stopping speech ingestion.");
        }
    }
}

struct AudioWorkerParams {
    raw_rx: Receiver<Vec<f32>>,
    err_rx: Receiver<String>,
    sm: Arc<AudioStateMachine>,
    abort: Arc<AtomicBool>,
    status_tx: broadcast::Sender<VoiceTelemetryEvent>,
    config: VoiceConfig,
    barge_in_config: Arc<std::sync::RwLock<BargeInConfig>>,
    playback_ref: Arc<RwLock<Option<Arc<PlaybackReferenceState>>>>,
    barge_in_tx: broadcast::Sender<BargeInEvent>,
    barge_in_notify: Arc<Notify>,
    capture_error_notify: Arc<Notify>,
    false_trigger_count: Arc<AtomicU64>,
    last_error: Arc<RwLock<Option<String>>>,
    source_sample_rate: u32,
    channels: u16,
    utterance_buf: Arc<Mutex<Vec<f32>>>,
    last_completed: Arc<Mutex<Option<Vec<i16>>>>,
    utterance_sink: Option<mpsc::Sender<AudioUtterance>>,
    interruption_latched_flag: Arc<AtomicBool>,
}

pub struct VoiceManager {
    state_machine: Arc<AudioStateMachine>,
    config: RwLock<VoiceConfig>,
    barge_in_config: Arc<std::sync::RwLock<BargeInConfig>>,
    status_tx: broadcast::Sender<VoiceTelemetryEvent>,
    barge_in_tx: broadcast::Sender<BargeInEvent>,
    barge_in_notify: Arc<Notify>,
    capture_error_notify: Arc<Notify>,
    false_trigger_count: Arc<AtomicU64>,
    active_stream: Mutex<Option<AudioCaptureStream>>,
    worker_abort: Arc<AtomicBool>,
    worker_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    current_device_name: RwLock<String>,
    last_error: Arc<RwLock<Option<String>>>,
    utterance_buffer: Arc<Mutex<Vec<f32>>>,
    last_completed_utterance: Arc<Mutex<Option<Vec<i16>>>>,
    utterance_sink: RwLock<Option<mpsc::Sender<AudioUtterance>>>,
    playback_ref: Arc<RwLock<Option<Arc<PlaybackReferenceState>>>>,
    interruption_latched_flag: Arc<AtomicBool>,
}

impl VoiceManager {
    pub fn new(config: VoiceConfig) -> Self {
        let (tx, _) = broadcast::channel(64);
        let (barge_tx, _) = broadcast::channel(32);
        Self {
            state_machine: Arc::new(AudioStateMachine::new()),
            config: RwLock::new(config),
            barge_in_config: Arc::new(std::sync::RwLock::new(BargeInConfig::default())),
            status_tx: tx,
            barge_in_tx: barge_tx,
            barge_in_notify: Arc::new(Notify::new()),
            capture_error_notify: Arc::new(Notify::new()),
            false_trigger_count: Arc::new(AtomicU64::new(0)),
            active_stream: Mutex::new(None),
            worker_abort: Arc::new(AtomicBool::new(false)),
            worker_handle: Mutex::new(None),
            current_device_name: RwLock::new("Default".to_string()),
            last_error: Arc::new(RwLock::new(None)),
            utterance_buffer: Arc::new(Mutex::new(Vec::with_capacity(16_000 * 5))),
            last_completed_utterance: Arc::new(Mutex::new(None)),
            utterance_sink: RwLock::new(None),
            playback_ref: Arc::new(RwLock::new(None)),
            interruption_latched_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Default for VoiceManager {
    fn default() -> Self {
        Self::new(VoiceConfig::default())
    }
}

impl VoiceManager {
    /// Connects a non-blocking bounded STT/conversation utterance queue sender.
    pub async fn set_utterance_sink(&self, sink: Option<mpsc::Sender<AudioUtterance>>) {
        let mut guard = self.utterance_sink.write().await;
        *guard = sink;
    }

    pub async fn set_playback_reference(&self, reference: Option<Arc<PlaybackReferenceState>>) {
        let mut guard = self.playback_ref.write().await;
        *guard = reference;
    }

    pub fn update_barge_in_config(&self, cfg: BargeInConfig) {
        if let Ok(mut g) = self.barge_in_config.write() {
            *g = cfg.sanitized();
        }
    }

    pub fn barge_in_config(&self) -> BargeInConfig {
        self.barge_in_config.read().map(|g| *g).unwrap_or_default()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<VoiceTelemetryEvent> {
        self.status_tx.subscribe()
    }

    pub fn subscribe_telemetry(&self) -> broadcast::Receiver<VoiceTelemetryEvent> {
        self.status_tx.subscribe()
    }

    pub fn subscribe_barge_in(&self) -> broadcast::Receiver<BargeInEvent> {
        self.barge_in_tx.subscribe()
    }

    pub fn barge_in_notifier(&self) -> Arc<Notify> {
        self.barge_in_notify.clone()
    }

    pub fn capture_error_notifier(&self) -> Arc<Notify> {
        self.capture_error_notify.clone()
    }

    pub fn false_trigger_suppressed_count(&self) -> u64 {
        self.false_trigger_count.load(Ordering::Relaxed)
    }

    pub fn current_state(&self) -> AudioState {
        self.state_machine.current()
    }

    pub async fn get_status(&self) -> VoiceStatus {
        let cfg = self.config.read().await;
        let dev = self.current_device_name.read().await;
        let err = self.last_error.read().await;

        VoiceStatus {
            state: self.state_machine.current(),
            device_name: dev.clone(),
            rnnoise_enabled: cfg.rnnoise_enabled,
            vad_sensitivity: cfg.vad_sensitivity,
            is_speech_active: self.state_machine.current() == AudioState::SpeechDetected,
            audio_level_dbfs: -100.0,
            error_message: err.clone(),
        }
    }

    pub async fn status(&self) -> VoiceStatus {
        self.get_status().await
    }

    pub async fn config(&self) -> VoiceConfig {
        self.config.read().await.clone()
    }

    pub async fn set_rnnoise_enabled(&self, enabled: bool) {
        let mut cfg = self.config.write().await;
        cfg.rnnoise_enabled = enabled;
    }

    pub async fn set_vad_sensitivity(&self, sensitivity: f32) {
        let mut cfg = self.config.write().await;
        cfg.vad_sensitivity = sensitivity.clamp(0.0, 1.0);
    }

    pub fn list_devices(&self) -> Vec<AudioDeviceInfo> {
        AudioDeviceManager::list_input_devices()
    }

    pub async fn update_config(&self, rnnoise_enabled: Option<bool>, vad_sensitivity: Option<f32>) {
        let mut cfg = self.config.write().await;
        if let Some(rn) = rnnoise_enabled {
            cfg.rnnoise_enabled = rn;
        }
        if let Some(sens) = vad_sensitivity {
            cfg.vad_sensitivity = sens.clamp(0.0, 1.0);
        }
    }

    /// Starts a live audio capture session on the requested or default microphone.
    /// Prevents duplicate sessions. Audio runs in a non-blocking background thread.
    pub async fn start_capture(&self, device_name: Option<String>) -> VoiceResult<()> {
        let current = self.state_machine.current();
        if current.is_active() {
            return Err(VoiceError::AlreadyActive);
        }

        // Clean up any stale worker handle before re-initializing after error/stop
        {
            let mut worker_guard = self.worker_handle.lock().await;
            if let Some(h) = worker_guard.take() {
                self.worker_abort.store(true, Ordering::SeqCst);
                let _ = tokio::task::spawn_blocking(move || h.join()).await;
            }
        }

        self.interruption_latched_flag
            .store(false, Ordering::SeqCst);

        // 1. Transition to DEVICE_INITIALIZING
        self.state_machine
            .transition(AudioState::DeviceInitializing)?;
        *self.last_error.write().await = None;

        let dev_query = device_name.clone();
        let device = match AudioDeviceManager::get_input_device(dev_query.as_deref()) {
            Ok(d) => d,
            Err(e) => {
                let err_msg = e.to_string();
                *self.last_error.write().await = Some(err_msg.clone());
                let _ = self.state_machine.transition(AudioState::Error);
                return Err(e);
            }
        };

        let resolved_name = device
            .name()
            .unwrap_or_else(|_| "Unknown Device".to_string());
        *self.current_device_name.write().await = resolved_name.clone();
        info!("Opening audio capture device: {}", resolved_name);

        // Bounded lock-free ring channel for raw audio frames from cpal callback
        let (raw_tx, raw_rx) = bounded::<Vec<f32>>(128);
        let (err_tx, err_rx) = bounded::<String>(8);

        // 2. Start hardware input stream
        let (capture_stream, stream_config) =
            match AudioDeviceManager::start_capture_stream(&device, raw_tx, err_tx) {
                Ok(res) => res,
                Err(e) => {
                    let err_msg = e.to_string();
                    *self.last_error.write().await = Some(err_msg.clone());
                    let _ = self.state_machine.transition(AudioState::Error);
                    return Err(e);
                }
            };

        *self.active_stream.lock().await = Some(capture_stream);
        self.worker_abort.store(false, Ordering::SeqCst);

        // 3. Transition to LISTENING
        self.state_machine.transition(AudioState::Listening)?;

        // Scrub any leftover buffer before spawning a fresh capture session
        {
            let mut u_guard = self.utterance_buffer.lock().await;
            u_guard.zeroize();
            u_guard.clear();
        }

        let sink_clone = self.utterance_sink.read().await.clone();

        // 4. Spawn background processing worker
        let params = AudioWorkerParams {
            raw_rx,
            err_rx,
            sm: self.state_machine.clone(),
            abort: self.worker_abort.clone(),
            status_tx: self.status_tx.clone(),
            config: self.config.read().await.clone(),
            barge_in_config: self.barge_in_config.clone(),
            playback_ref: self.playback_ref.clone(),
            barge_in_tx: self.barge_in_tx.clone(),
            barge_in_notify: self.barge_in_notify.clone(),
            capture_error_notify: self.capture_error_notify.clone(),
            false_trigger_count: self.false_trigger_count.clone(),
            last_error: self.last_error.clone(),
            source_sample_rate: stream_config.sample_rate().0,
            channels: stream_config.channels(),
            utterance_buf: self.utterance_buffer.clone(),
            last_completed: self.last_completed_utterance.clone(),
            utterance_sink: sink_clone,
            interruption_latched_flag: self.interruption_latched_flag.clone(),
        };

        let handle = std::thread::Builder::new()
            .name("NexoraAudioWorker".to_string())
            .spawn(move || {
                Self::audio_worker_loop(params);
            })
            .map_err(|e| VoiceError::StreamError(format!("Failed to spawn audio worker: {}", e)))?;

        *self.worker_handle.lock().await = Some(handle);

        Ok(())
    }

    /// Stops audio capture and terminates the background processing thread cleanly.
    /// Any in-progress speech segment exceeding minimum duration (~120ms) is flushed to STT.
    pub async fn stop_capture(&self) -> VoiceResult<()> {
        let current = self.state_machine.current();
        if !current.is_active() && current != AudioState::Error {
            return Ok(());
        }

        info!("Stopping audio capture stream...");
        let _ = self.state_machine.transition(AudioState::Stopping);

        // Signal worker thread to exit
        self.worker_abort.store(true, Ordering::SeqCst);

        // Drop cpal Stream (releases WASAPI lock immediately)
        {
            let mut stream_guard = self.active_stream.lock().await;
            *stream_guard = None;
        }

        // Join worker thread safely without starving Tokio async runtime
        let handle_opt = {
            let mut worker_guard = self.worker_handle.lock().await;
            worker_guard.take()
        };
        if let Some(h) = handle_opt {
            let _ = tokio::task::spawn_blocking(move || h.join()).await;
        }

        let was_interruption = self.interruption_latched_flag.swap(false, Ordering::SeqCst);

        // Flush any buffered active utterance accumulated prior to manual Stop (Push-to-Talk flow)
        {
            let mut u_guard = self.utterance_buffer.lock().await;
            let mut l_guard = self.last_completed_utterance.lock().await;
            let sink = self.utterance_sink.read().await;
            Self::flush_utterance_samples(
                &mut u_guard,
                &mut l_guard,
                &sink,
                VAD_FRAME_SIZE * 4,
                was_interruption,
            );
        }

        let _ = self.state_machine.transition(AudioState::Idle);
        info!("Audio capture stopped cleanly. State: IDLE");
        Ok(())
    }

    pub(crate) fn flush_utterance_samples(
        buf: &mut Vec<f32>,
        last_completed: &mut Option<Vec<i16>>,
        utterance_sink: &Option<mpsc::Sender<AudioUtterance>>,
        min_samples: usize,
        is_interruption: bool,
    ) -> bool {
        let sample_count = buf.len();
        let mut flushed = false;
        if sample_count >= min_samples {
            let i16_samples = f32_to_i16(buf);
            *last_completed = Some(i16_samples.clone());
            if let Some(sink) = utterance_sink {
                let utt = AudioUtterance::from_pcm_with_origin(i16_samples, is_interruption);
                match sink.try_send(utt) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        warn!(
                            "STT queue full; dropped finalized utterance without blocking capture."
                        );
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        warn!("STT queue closed; finalized utterance retained locally only.");
                    }
                }
            }
            info!(
                "Finalized speech utterance (length: {} samples, interruption={})",
                sample_count, is_interruption
            );
            flushed = true;
        }
        buf.zeroize();
        buf.clear();
        flushed
    }

    /// Audio processing pipeline running in dedicated thread:
    /// Raw Samples -> Mono -> RNNoise -> 16kHz Resample -> Pre-Roll / Barge-In / VAD -> Buffer
    fn audio_worker_loop(params: AudioWorkerParams) {
        let AudioWorkerParams {
            raw_rx,
            err_rx,
            sm,
            abort,
            status_tx,
            config,
            barge_in_config,
            playback_ref,
            barge_in_tx,
            barge_in_notify,
            capture_error_notify,
            false_trigger_count,
            last_error,
            source_sample_rate,
            channels,
            utterance_buf,
            last_completed,
            utterance_sink,
            interruption_latched_flag,
        } = params;

        let mut denoiser = AudioDenoiser::new(config.rnnoise_enabled);
        let mut resampler = AudioResampler::new(source_sample_rate, CANONICAL_SAMPLE_RATE);
        let init_bi_cfg = barge_in_config.read().map(|g| *g).unwrap_or_default();
        let mut pipeline = VoiceFramePipeline::new(config.vad_sensitivity, init_bi_cfg);

        let mut vad_accumulator: Vec<f32> = Vec::with_capacity(VAD_FRAME_SIZE * 2);
        let mut last_event_time = Instant::now();
        let mut config_sync_counter: usize = 0;

        while !abort.load(Ordering::SeqCst) {
            if let Ok(err) = err_rx.try_recv() {
                error!("Device stream error received in worker: {}", err);
                *last_error.blocking_write() = Some(err);
                sm.force_state(AudioState::Error);
                let _ = status_tx.send(VoiceTelemetryEvent {
                    state: AudioState::Error,
                    is_speech: false,
                    audio_level_dbfs: -100.0,
                    speech_probability: 0.0,
                    state_changed: true,
                });
                capture_error_notify.notify_one();
                break;
            }

            let raw_chunk = match raw_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                Ok(chunk) => chunk,
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    if !abort.load(Ordering::SeqCst) {
                        error!("Audio input channel disconnected unexpectedly.");
                        *last_error.blocking_write() =
                            Some("Microphone input device disconnected.".to_string());
                        sm.force_state(AudioState::Error);
                        let _ = status_tx.send(VoiceTelemetryEvent {
                            state: AudioState::Error,
                            is_speech: false,
                            audio_level_dbfs: -100.0,
                            speech_probability: 0.0,
                            state_changed: true,
                        });
                        capture_error_notify.notify_one();
                    }
                    break;
                }
            };

            let mono_chunk = downmix_to_mono(&raw_chunk, channels);
            let denoised_chunk = denoiser.process(&mono_chunk);
            let canonical_samples = resampler.process(&denoised_chunk);
            vad_accumulator.extend_from_slice(&canonical_samples);

            while vad_accumulator.len() >= VAD_FRAME_SIZE {
                config_sync_counter += 1;
                if config_sync_counter.is_multiple_of(4) {
                    if let Ok(bi) = barge_in_config.read() {
                        pipeline.update_barge_in_config(*bi);
                    }
                }

                let playback_snapshot = playback_ref
                    .try_read()
                    .ok()
                    .and_then(|opt| opt.as_ref().map(|r| r.snapshot()))
                    .unwrap_or_default();

                let frame = &vad_accumulator[..VAD_FRAME_SIZE];
                let (vad_decision, barge_event, _flushed, false_suppressed) = {
                    let mut u_guard = utterance_buf.blocking_lock();
                    let mut l_guard = last_completed.blocking_lock();
                    pipeline.process_canonical_frame(
                        frame,
                        &sm,
                        &mut u_guard,
                        &mut l_guard,
                        &utterance_sink,
                        playback_snapshot,
                    )
                };

                interruption_latched_flag
                    .store(pipeline.is_interruption_latched(), Ordering::SeqCst);

                if false_suppressed {
                    false_trigger_count.fetch_add(1, Ordering::Relaxed);
                }

                if let Some(evt) = barge_event {
                    let _ = barge_in_tx.send(evt);
                    barge_in_notify.notify_one();
                }

                let should_emit =
                    vad_decision.state_changed || last_event_time.elapsed().as_millis() >= 100;
                if should_emit {
                    let _ = status_tx.send(VoiceTelemetryEvent {
                        state: sm.current(),
                        is_speech: vad_decision.is_speech,
                        audio_level_dbfs: vad_decision.energy_dbfs,
                        speech_probability: vad_decision.speech_probability,
                        state_changed: vad_decision.state_changed,
                    });
                    last_event_time = Instant::now();
                }

                vad_accumulator.drain(..VAD_FRAME_SIZE);
            }
        }

        pipeline.clear_buffers();
        vad_accumulator.zeroize();
        info!("NexoraAudioWorker loop terminated cleanly.");
    }

    /// Retrieves and consumes the last finalized speech utterance as 16kHz 16-bit PCM.
    pub async fn get_last_utterance(&self) -> Option<Vec<i16>> {
        let mut guard = self.last_completed_utterance.lock().await;
        guard.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::barge_in::BargeInEnvironmentMode;

    fn sine_frame(freq_hz: f32, amp: f32) -> Vec<f32> {
        (0..VAD_FRAME_SIZE)
            .map(|i| (i as f32 * freq_hz * 2.0 * std::f32::consts::PI / 16000.0).sin() * amp)
            .collect()
    }

    #[test]
    fn test_pre_roll_preserves_opening_words_and_utterance_bounded() {
        let sm = AudioStateMachine::new();
        sm.transition(AudioState::DeviceInitializing).unwrap();
        sm.transition(AudioState::Listening).unwrap();

        let mut pipeline = VoiceFramePipeline::new(0.5, BargeInConfig::default());
        let mut utterance_buf = Vec::new();
        let mut last_completed = None;
        let (tx, mut rx) = mpsc::channel(4);
        let sink = Some(tx);

        // Pre-onset ambient frames before VAD stabilizes
        let quiet = vec![0.0f32; VAD_FRAME_SIZE];
        for _ in 0..4 {
            pipeline.process_canonical_frame(
                &quiet,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                PlaybackReferenceSnapshot::default(),
            );
        }

        // First onset speech frames (initial word syllables!)
        let speech = sine_frame(180.0, 0.35);
        for _ in 0..5 {
            pipeline.process_canonical_frame(
                &speech,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                PlaybackReferenceSnapshot::default(),
            );
        }

        assert_eq!(sm.current(), AudioState::SpeechDetected);
        // Should contain pre-roll + onset frames (> 5 frames worth of samples)
        assert!(
            utterance_buf.len() >= 6 * VAD_FRAME_SIZE,
            "Expected pre-roll frames to avoid clipping opening speech (got {} samples)",
            utterance_buf.len()
        );

        // Finish speech via silence hangover (>=15 frames)
        for _ in 0..18 {
            pipeline.process_canonical_frame(
                &quiet,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                PlaybackReferenceSnapshot::default(),
            );
        }
        assert_eq!(sm.current(), AudioState::Listening);
        assert!(
            utterance_buf.is_empty(),
            "Utterance buffer must clear and zeroize after flush"
        );
        let utt = rx
            .try_recv()
            .expect("Finalized utterance must reach STT sink");
        assert!(!utt.is_interruption);
        assert!(utt.samples_i16.len() >= 6 * VAD_FRAME_SIZE);
    }

    #[test]
    fn test_barge_in_suppresses_echo_then_captures_interruption_end_to_end() {
        let sm = AudioStateMachine::new();
        sm.transition(AudioState::DeviceInitializing).unwrap();
        sm.transition(AudioState::Listening).unwrap();

        let mut pipeline = VoiceFramePipeline::new(
            0.5,
            BargeInConfig {
                enabled: true,
                sensitivity: 0.55,
                environment_mode: BargeInEnvironmentMode::Speaker,
                ..Default::default()
            },
        );
        let mut utterance_buf = Vec::new();
        let mut last_completed = None;
        let (tx, mut rx) = mpsc::channel(4);
        let sink = Some(tx);

        // Active TTS speaker playing (-18 dBFS), moderate speaker bleed into mic (-38 dBFS)
        let playing = PlaybackReferenceSnapshot {
            is_playing: true,
            rms_dbfs: -18.0,
            ms_since_last_active: 0,
        };
        let bleed = sine_frame(220.0, 0.018);
        for _ in 0..12 {
            let (_vad, bi, flushed, _supp) = pipeline.process_canonical_frame(
                &bleed,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                playing,
            );
            assert!(bi.is_none());
            assert!(!flushed);
        }
        assert!(
            rx.try_recv().is_err(),
            "Speaker bleed must never leak into STT"
        );
        assert!(utterance_buf.is_empty());

        // Now genuine human speech interrupts loudly (-12 dBFS)
        let human_voice = sine_frame(165.0, 0.35);
        let mut triggered = false;
        for _ in 0..12 {
            let (_vad, bi, _flushed, _) = pipeline.process_canonical_frame(
                &human_voice,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                playing,
            );
            if bi.is_some() {
                triggered = true;
                break;
            }
        }
        assert!(
            triggered,
            "Human interruption speech must fire BargeInEvent"
        );
        assert_eq!(sm.current(), AudioState::SpeechDetected);

        // TTS stops (playback becomes inactive cleanly without post-playback suppression killing user voice)
        let after_stop = PlaybackReferenceSnapshot::default();
        for _ in 0..4 {
            pipeline.process_canonical_frame(
                &human_voice,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                after_stop,
            );
        }

        let quiet = vec![0.0f32; VAD_FRAME_SIZE];
        for _ in 0..18 {
            pipeline.process_canonical_frame(
                &quiet,
                &sm,
                &mut utterance_buf,
                &mut last_completed,
                &sink,
                after_stop,
            );
        }

        let utt = rx
            .try_recv()
            .expect("Interrupted user utterance must flush to STT");
        assert!(utt.is_interruption);
        assert!(utt.samples_i16.len() >= 10 * VAD_FRAME_SIZE);
    }
}
