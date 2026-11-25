use crate::capture::{AudioCaptureStream, AudioDeviceInfo, AudioDeviceManager};
use crate::denoiser::AudioDenoiser;
use crate::error::{VoiceError, VoiceResult};
use crate::format::{downmix_to_mono, f32_to_i16, AudioResampler, CANONICAL_SAMPLE_RATE};
use crate::state::{AudioState, AudioStateMachine};
use crate::stt::AudioUtterance;
use crate::vad::{VadConfig, VoiceActivityDetector, VAD_FRAME_SIZE};
use cpal::traits::DeviceTrait;
use crossbeam_channel::{bounded, Receiver};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};
use tracing::{error, info, warn};
use zeroize::Zeroize;

// Safety ceiling: Maximum 30 seconds of 16kHz mono audio (~1.92 MB RAM)
pub const MAX_UTTERANCE_SAMPLES: usize = 16_000 * 30;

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

struct AudioWorkerParams {
    raw_rx: Receiver<Vec<f32>>,
    err_rx: Receiver<String>,
    sm: Arc<AudioStateMachine>,
    abort: Arc<AtomicBool>,
    status_tx: broadcast::Sender<VoiceTelemetryEvent>,
    config: VoiceConfig,
    source_sample_rate: u32,
    channels: u16,
    utterance_buf: Arc<Mutex<Vec<f32>>>,
    last_completed: Arc<Mutex<Option<Vec<i16>>>>,
    utterance_sink: Option<mpsc::Sender<AudioUtterance>>,
}

pub struct VoiceManager {
    state_machine: Arc<AudioStateMachine>,
    config: RwLock<VoiceConfig>,
    status_tx: broadcast::Sender<VoiceTelemetryEvent>,
    active_stream: Mutex<Option<AudioCaptureStream>>,
    worker_abort: Arc<AtomicBool>,
    worker_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    current_device_name: RwLock<String>,
    last_error: RwLock<Option<String>>,
    utterance_buffer: Arc<Mutex<Vec<f32>>>,
    last_completed_utterance: Arc<Mutex<Option<Vec<i16>>>>,
    utterance_sink: RwLock<Option<mpsc::Sender<AudioUtterance>>>,
}

impl VoiceManager {
    pub fn new(config: VoiceConfig) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            state_machine: Arc::new(AudioStateMachine::new()),
            config: RwLock::new(config),
            status_tx: tx,
            active_stream: Mutex::new(None),
            worker_abort: Arc::new(AtomicBool::new(false)),
            worker_handle: Mutex::new(None),
            current_device_name: RwLock::new("Default".to_string()),
            last_error: RwLock::new(None),
            utterance_buffer: Arc::new(Mutex::new(Vec::with_capacity(16_000 * 5))),
            last_completed_utterance: Arc::new(Mutex::new(None)),
            utterance_sink: RwLock::new(None),
        }
    }
}

impl Default for VoiceManager {
    fn default() -> Self {
        Self::new(VoiceConfig::default())
    }
}

impl VoiceManager {
    /// Connects a non-blocking bounded STT utterance queue sender to receive finalized speech segments.
    pub async fn set_utterance_sink(&self, sink: Option<mpsc::Sender<AudioUtterance>>) {
        let mut guard = self.utterance_sink.write().await;
        *guard = sink;
    }

    pub fn subscribe(&self) -> broadcast::Receiver<VoiceTelemetryEvent> {
        self.status_tx.subscribe()
    }

    pub fn subscribe_telemetry(&self) -> broadcast::Receiver<VoiceTelemetryEvent> {
        self.status_tx.subscribe()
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
            source_sample_rate: stream_config.sample_rate().0,
            channels: stream_config.channels(),
            utterance_buf: self.utterance_buffer.clone(),
            last_completed: self.last_completed_utterance.clone(),
            utterance_sink: sink_clone,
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
        let mut stream_guard = self.active_stream.lock().await;
        *stream_guard = None;

        // Join worker thread
        let mut worker_guard = self.worker_handle.lock().await;
        if let Some(h) = worker_guard.take() {
            let _ = h.join();
        }

        // Flush any buffered active utterance accumulated prior to manual Stop (Push-to-Talk flow)
        {
            let mut u_guard = self.utterance_buffer.lock().await;
            let mut l_guard = self.last_completed_utterance.lock().await;
            let sink = self.utterance_sink.read().await;
            Self::flush_utterance_samples(&mut u_guard, &mut l_guard, &sink, VAD_FRAME_SIZE * 4);
        }

        let _ = self.state_machine.transition(AudioState::Idle);
        info!("Audio capture stopped cleanly. State: IDLE");
        Ok(())
    }

    fn flush_utterance_samples(
        buf: &mut Vec<f32>,
        last_completed: &mut Option<Vec<i16>>,
        utterance_sink: &Option<mpsc::Sender<AudioUtterance>>,
        min_samples: usize,
    ) {
        let sample_count = buf.len();
        if sample_count >= min_samples {
            let i16_samples = f32_to_i16(buf);
            *last_completed = Some(i16_samples.clone());
            if let Some(sink) = utterance_sink {
                let utt = AudioUtterance::from_canonical_pcm(i16_samples);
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
                "Finalized speech utterance (length: {} samples)",
                sample_count
            );
        }
        buf.zeroize();
        buf.clear();
    }

    /// Audio processing pipeline running in dedicated high-priority thread:
    /// Raw Samples -> Stereo-to-Mono -> RNNoise -> Resample to 16kHz -> VAD -> Buffer
    fn audio_worker_loop(params: AudioWorkerParams) {
        let AudioWorkerParams {
            raw_rx,
            err_rx,
            sm,
            abort,
            status_tx,
            config,
            source_sample_rate,
            channels,
            utterance_buf,
            last_completed,
            utterance_sink,
        } = params;

        let mut denoiser = AudioDenoiser::new(config.rnnoise_enabled);
        let mut resampler = AudioResampler::new(source_sample_rate, CANONICAL_SAMPLE_RATE);
        let mut vad = VoiceActivityDetector::new(VadConfig {
            sensitivity: config.vad_sensitivity,
            min_speech_frames: 3,
            silence_hangover_frames: 15,
        });

        let mut vad_accumulator: Vec<f32> = Vec::with_capacity(VAD_FRAME_SIZE * 2);
        let mut last_event_time = Instant::now();

        while !abort.load(Ordering::SeqCst) {
            // Check for hardware stream errors
            if let Ok(err) = err_rx.try_recv() {
                error!("Device stream error received in worker: {}", err);
                sm.force_state(AudioState::Error);
                break;
            }

            // Read next raw audio chunk with timeout
            let raw_chunk = match raw_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(chunk) => chunk,
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            };

            // 1. Channel Downmixing (Stereo/Multichannel -> Mono)
            let mono_chunk = downmix_to_mono(&raw_chunk, channels);

            // 2. Noise Suppression (RNNoise at native rate)
            let denoised_chunk = denoiser.process(&mono_chunk);

            // 3. Resampling to Canonical 16,000 Hz
            let canonical_samples = resampler.process(&denoised_chunk);

            // Accumulate for 30ms VAD frames (480 samples @ 16kHz)
            vad_accumulator.extend_from_slice(&canonical_samples);

            while vad_accumulator.len() >= VAD_FRAME_SIZE {
                let frame = &vad_accumulator[..VAD_FRAME_SIZE];

                // 4. Voice Activity Detection
                let vad_decision = vad.process_frame(frame);
                let current_dbfs = vad_decision.energy_dbfs;

                // 5. State Machine Update
                let cur = sm.current();
                if vad_decision.is_speech && cur == AudioState::Listening {
                    let _ = sm.transition(AudioState::SpeechDetected);
                } else if !vad_decision.is_speech && cur == AudioState::SpeechDetected {
                    let _ = sm.transition(AudioState::Listening);

                    // Finalize speech utterance for downstream STT
                    let mut u_guard = utterance_buf.blocking_lock();
                    let mut l_guard = last_completed.blocking_lock();
                    Self::flush_utterance_samples(
                        &mut u_guard,
                        &mut l_guard,
                        &utterance_sink,
                        VAD_FRAME_SIZE,
                    );
                }

                // If speech active, accumulate into bounded utterance buffer
                if sm.current() == AudioState::SpeechDetected {
                    let mut u_guard = utterance_buf.blocking_lock();
                    if u_guard.len() + VAD_FRAME_SIZE <= MAX_UTTERANCE_SAMPLES {
                        u_guard.extend_from_slice(frame);
                    } else {
                        warn!("Utterance buffer safety ceiling reached (30s). Stopping speech ingestion.");
                    }
                }

                // 6. Rate-limited UI Telemetry Emission (~10 Hz or on state change)
                let should_emit =
                    vad_decision.state_changed || last_event_time.elapsed().as_millis() >= 100;
                if should_emit {
                    let _ = status_tx.send(VoiceTelemetryEvent {
                        state: sm.current(),
                        is_speech: vad_decision.is_speech,
                        audio_level_dbfs: current_dbfs,
                        speech_probability: vad_decision.speech_probability,
                        state_changed: vad_decision.state_changed,
                    });
                    last_event_time = Instant::now();
                }

                vad_accumulator.drain(..VAD_FRAME_SIZE);
            }
        }

        info!("NexoraAudioWorker loop terminated.");
    }

    /// Retrieves and consumes the last finalized speech utterance as 16kHz 16-bit PCM.
    pub async fn get_last_utterance(&self) -> Option<Vec<i16>> {
        let mut guard = self.last_completed_utterance.lock().await;
        guard.take()
    }
}
