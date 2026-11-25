use crate::barge_in::{BargeInConfig, BargeInEnvironmentMode};
use crate::error::{VoiceError, VoiceResult};
use crate::manager::{VoiceFramePipeline, VoiceManager};
use crate::state::AudioState;
use crate::stt::{
    AudioUtterance, SttManager, SttState, SttTranscriptionResult, MAX_STT_QUEUE_CAPACITY,
};
use crate::tts::{TtsManager, TtsSpeakAccepted, TtsSpeakRequest, TtsState, TtsTelemetryEvent};
use nexora_ai::ResourceManager;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};
use tracing::{info, warn};

pub const DEFAULT_CONVERSATION_STT_TIMEOUT_MS: u64 = 45_000;
const RECENT_UTTERANCE_CACHE_CAP: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConversationState {
    #[default]
    Idle,
    Listening,
    ProcessingSpeech,
    Speaking,
    Interrupted,
    Recovering,
}

impl ConversationState {
    fn to_u8(self) -> u8 {
        match self {
            ConversationState::Idle => 0,
            ConversationState::Listening => 1,
            ConversationState::ProcessingSpeech => 2,
            ConversationState::Speaking => 3,
            ConversationState::Interrupted => 4,
            ConversationState::Recovering => 5,
        }
    }

    fn from_u8(val: u8) -> Self {
        match val {
            0 => ConversationState::Idle,
            1 => ConversationState::Listening,
            2 => ConversationState::ProcessingSpeech,
            3 => ConversationState::Speaking,
            4 => ConversationState::Interrupted,
            _ => ConversationState::Recovering,
        }
    }

    pub fn can_transition_to(self, target: ConversationState) -> bool {
        if self == target {
            return true;
        }
        matches!(
            (self, target),
            // Idle starts listening or standalone speaking
            (ConversationState::Idle, ConversationState::Listening)
                | (ConversationState::Idle, ConversationState::Speaking)
                | (ConversationState::Idle, ConversationState::Recovering)
                // Listening -> Speech processing, TTS speaking, interruption, or clean stop
                | (ConversationState::Listening, ConversationState::ProcessingSpeech)
                | (ConversationState::Listening, ConversationState::Speaking)
                | (ConversationState::Listening, ConversationState::Interrupted)
                | (ConversationState::Listening, ConversationState::Idle)
                | (ConversationState::Listening, ConversationState::Recovering)
                // ProcessingSpeech -> returns to listening, idle, speaking, or recovering
                | (ConversationState::ProcessingSpeech, ConversationState::Listening)
                | (ConversationState::ProcessingSpeech, ConversationState::Speaking)
                | (ConversationState::ProcessingSpeech, ConversationState::Idle)
                | (ConversationState::ProcessingSpeech, ConversationState::Recovering)
                // Speaking -> interrupted by user, completed back to listening/idle, or error recovery
                | (ConversationState::Speaking, ConversationState::Interrupted)
                | (ConversationState::Speaking, ConversationState::Listening)
                | (ConversationState::Speaking, ConversationState::Idle)
                | (ConversationState::Speaking, ConversationState::Recovering)
                // Interrupted -> resumes listening to complete speech, processes utterance, or recovers/stops
                | (ConversationState::Interrupted, ConversationState::Listening)
                | (ConversationState::Interrupted, ConversationState::ProcessingSpeech)
                | (ConversationState::Interrupted, ConversationState::Idle)
                | (ConversationState::Interrupted, ConversationState::Recovering)
                // Recovering -> safely resumes listening or rests cleanly in Idle
                | (ConversationState::Recovering, ConversationState::Listening)
                | (ConversationState::Recovering, ConversationState::Idle)
        )
    }
}

pub struct ConversationStateMachine {
    state: AtomicU8,
}

impl ConversationStateMachine {
    pub fn new() -> Self {
        Self {
            state: AtomicU8::new(ConversationState::Idle.to_u8()),
        }
    }

    pub fn current(&self) -> ConversationState {
        ConversationState::from_u8(self.state.load(Ordering::SeqCst))
    }

    pub fn transition(&self, target: ConversationState) -> VoiceResult<()> {
        let current = self.current();
        if current == target {
            return Ok(());
        }
        if !current.can_transition_to(target) {
            warn!(
                "Invalid conversation state transition rejected: {:?} -> {:?}",
                current, target
            );
            return Err(VoiceError::InvalidConversationTransition {
                from: format!("{:?}", current),
                to: format!("{:?}", target),
            });
        }
        self.state.store(target.to_u8(), Ordering::SeqCst);
        info!("Conversation state: {:?} -> {:?}", current, target);
        Ok(())
    }

    pub fn force(&self, target: ConversationState) {
        let prev = self.current();
        self.state.store(target.to_u8(), Ordering::SeqCst);
        warn!("Conversation state forced: {:?} -> {:?}", prev, target);
    }
}

impl Default for ConversationStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationStatus {
    pub state: ConversationState,
    pub is_active: bool,
    pub audio_state: AudioState,
    pub tts_state: TtsState,
    pub stt_state: SttState,
    pub barge_in_enabled: bool,
    pub barge_in_sensitivity: f32,
    pub environment_mode: BargeInEnvironmentMode,
    pub interruption_count: u64,
    pub false_trigger_suppressed_count: u64,
    pub last_interruption_latency_ms: Option<u64>,
    pub last_interruption_text: Option<String>,
    pub last_transcript: Option<SttTranscriptionResult>,
    pub last_error: Option<String>,
    pub listening_resumed: bool,
    pub stt_timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConversationTelemetryEvent {
    StateChanged {
        status: ConversationStatus,
        reason: String,
    },
    InterruptionDetected {
        tts_cancel_latency_ms: u64,
        confidence: f32,
        status: ConversationStatus,
    },
    SpeechProcessed {
        result: SttTranscriptionResult,
        was_interruption: bool,
        status: ConversationStatus,
    },
    Recovered {
        message: String,
        status: ConversationStatus,
    },
    Error {
        message: String,
        status: ConversationStatus,
    },
}

#[derive(Default)]
struct ConversationMetrics {
    interruption_count: u64,
    last_interruption_latency_ms: Option<u64>,
    last_interruption_text: Option<String>,
    last_transcript: Option<SttTranscriptionResult>,
    last_error: Option<String>,
    listening_resumed: bool,
}

pub struct ConversationManager {
    voice_manager: Arc<VoiceManager>,
    tts_manager: Arc<TtsManager>,
    stt_manager: Arc<SttManager>,
    resource_manager: Arc<ResourceManager>,
    state_machine: Arc<ConversationStateMachine>,
    session_active: Arc<AtomicBool>,
    interruption_in_progress: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    stt_timeout_ms: AtomicU64,
    metrics: Arc<RwLock<ConversationMetrics>>,
    recent_utterance_ids: Arc<Mutex<VecDeque<String>>>,
    utterance_tx: Mutex<Option<mpsc::Sender<AudioUtterance>>>,
    workers_started: Mutex<bool>,
    worker_handles: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    shutdown_flag: Arc<AtomicBool>,
    telemetry_tx: broadcast::Sender<ConversationTelemetryEvent>,
}

impl ConversationManager {
    pub fn new(
        voice_manager: Arc<VoiceManager>,
        tts_manager: Arc<TtsManager>,
        stt_manager: Arc<SttManager>,
        resource_manager: Arc<ResourceManager>,
    ) -> Self {
        Self::with_stt_timeout(
            voice_manager,
            tts_manager,
            stt_manager,
            resource_manager,
            Duration::from_millis(DEFAULT_CONVERSATION_STT_TIMEOUT_MS),
        )
    }

    pub fn with_stt_timeout(
        voice_manager: Arc<VoiceManager>,
        tts_manager: Arc<TtsManager>,
        stt_manager: Arc<SttManager>,
        resource_manager: Arc<ResourceManager>,
        stt_timeout: Duration,
    ) -> Self {
        let (telemetry_tx, _) = broadcast::channel(64);
        Self {
            voice_manager,
            tts_manager,
            stt_manager,
            resource_manager,
            state_machine: Arc::new(ConversationStateMachine::new()),
            session_active: Arc::new(AtomicBool::new(false)),
            interruption_in_progress: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            stt_timeout_ms: AtomicU64::new(stt_timeout.as_millis().max(50) as u64),
            metrics: Arc::new(RwLock::new(ConversationMetrics::default())),
            recent_utterance_ids: Arc::new(Mutex::new(VecDeque::with_capacity(
                RECENT_UTTERANCE_CACHE_CAP,
            ))),
            utterance_tx: Mutex::new(None),
            workers_started: Mutex::new(false),
            worker_handles: Mutex::new(Vec::new()),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            telemetry_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ConversationTelemetryEvent> {
        self.telemetry_tx.subscribe()
    }

    pub fn current_state(&self) -> ConversationState {
        self.state_machine.current()
    }

    pub fn is_session_active(&self) -> bool {
        self.session_active.load(Ordering::SeqCst)
    }

    pub fn set_stt_timeout(&self, timeout: Duration) {
        self.stt_timeout_ms
            .store(timeout.as_millis().max(50) as u64, Ordering::SeqCst);
    }

    /// Hooks shared playback reference & bounded utterance queue onto VoiceManager
    /// and starts the async coordinator tasks exactly once.
    pub async fn ensure_started(self: &Arc<Self>) -> mpsc::Sender<AudioUtterance> {
        // Connect TTS playback reference directly to VoiceManager for echo/barge-in gating
        self.voice_manager
            .set_playback_reference(Some(self.tts_manager.playback_reference()))
            .await;

        let mut started = self.workers_started.lock().await;
        if *started {
            if let Some(ref existing) = *self.utterance_tx.lock().await {
                if !existing.is_closed() {
                    return existing.clone();
                }
            }
        }

        self.shutdown_flag.store(false, Ordering::SeqCst);
        let (utt_tx, utt_rx) = mpsc::channel::<AudioUtterance>(MAX_STT_QUEUE_CAPACITY);
        {
            let mut guard = self.utterance_tx.lock().await;
            *guard = Some(utt_tx.clone());
        }
        self.voice_manager
            .set_utterance_sink(Some(utt_tx.clone()))
            .await;

        let mut handles = self.worker_handles.lock().await;
        for h in handles.drain(..) {
            h.abort();
        }

        // 1. Instant barge-in listener -> rapid TTS cancellation
        let mgr_bi = Arc::clone(self);
        handles.push(tokio::spawn(async move {
            mgr_bi.barge_in_loop().await;
        }));

        // 2. Bounded sequential utterance -> offline STT processing loop
        let mgr_utt = Arc::clone(self);
        handles.push(tokio::spawn(async move {
            mgr_utt.utterance_processing_loop(utt_rx).await;
        }));

        // 3. TTS status & capture hardware disconnect recovery watcher
        let mgr_mon = Arc::clone(self);
        handles.push(tokio::spawn(async move {
            mgr_mon.lifecycle_monitor_loop().await;
        }));

        *started = true;
        utt_tx
    }

    pub async fn status(&self) -> ConversationStatus {
        let tts_st = self.tts_manager.get_status().await;
        let stt_st = self.stt_manager.status().await;
        let audio_st = self.voice_manager.current_state();
        let bi_cfg = self.voice_manager.barge_in_config();
        let false_count = self.voice_manager.false_trigger_suppressed_count();
        let m = self.metrics.read().await;

        ConversationStatus {
            state: self.state_machine.current(),
            is_active: self.session_active.load(Ordering::SeqCst),
            audio_state: audio_st,
            tts_state: tts_st.state,
            stt_state: stt_st.state,
            barge_in_enabled: bi_cfg.enabled,
            barge_in_sensitivity: bi_cfg.sensitivity,
            environment_mode: bi_cfg.environment_mode,
            interruption_count: m.interruption_count,
            false_trigger_suppressed_count: false_count,
            last_interruption_latency_ms: m.last_interruption_latency_ms,
            last_interruption_text: m.last_interruption_text.clone(),
            last_transcript: m.last_transcript.clone(),
            last_error: m.last_error.clone(),
            listening_resumed: m.listening_resumed,
            stt_timeout_ms: self.stt_timeout_ms.load(Ordering::Relaxed),
        }
    }

    async fn emit_state_changed(&self, reason: impl Into<String>) {
        let st = self.status().await;
        let _ = self
            .telemetry_tx
            .send(ConversationTelemetryEvent::StateChanged {
                status: st,
                reason: reason.into(),
            });
    }

    /// Starts full-session barge-in capable Listening mode using the existing mic pipeline.
    pub async fn start_conversation(
        self: &Arc<Self>,
        device_name: Option<String>,
    ) -> VoiceResult<ConversationStatus> {
        let _ = self.ensure_started().await;

        if self.voice_manager.current_state() == AudioState::Idle {
            if let Err(e) = self.voice_manager.start_capture(device_name).await {
                let msg = e.to_string();
                self.metrics.write().await.last_error = Some(msg.clone());
                self.state_machine.force(ConversationState::Idle);
                let st = self.status().await;
                let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                    message: msg,
                    status: st,
                });
                return Err(e);
            }
        } else if self.voice_manager.current_state() == AudioState::Error {
            let _ = self.voice_manager.stop_capture().await;
            self.voice_manager.start_capture(device_name).await?;
        }

        self.session_active.store(true, Ordering::SeqCst);
        {
            let mut m = self.metrics.write().await;
            m.last_error = None;
            m.listening_resumed = true;
        }

        let tts_st = self.tts_manager.get_status().await;
        if matches!(tts_st.state, TtsState::Speaking | TtsState::Synthesizing) {
            let _ = self.state_machine.transition(ConversationState::Speaking);
        } else {
            let _ = self.state_machine.transition(ConversationState::Listening);
        }

        self.emit_state_changed("Conversation listening started")
            .await;
        Ok(self.status().await)
    }

    /// Stops voice conversation safely, cancelling any TTS playback, STT decoding, and mic threads.
    pub async fn stop_conversation(&self) -> VoiceResult<ConversationStatus> {
        self.session_active.store(false, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);

        let _ = self.stt_manager.cancel_transcription().await;
        let _ = self.tts_manager.stop().await;
        let _ = self.voice_manager.stop_capture().await;

        {
            let mut m = self.metrics.write().await;
            m.listening_resumed = false;
        }
        self.state_machine.force(ConversationState::Idle);
        self.emit_state_changed("Conversation stopped").await;
        Ok(self.status().await)
    }

    /// Initiates offline TTS playback cleanly within conversation state tracking.
    /// Does NOT automatically activate the microphone when conversation session is Idle.
    pub async fn speak(self: &Arc<Self>, req: TtsSpeakRequest) -> VoiceResult<TtsSpeakAccepted> {
        let _ = self.ensure_started().await;
        let accepted = self.tts_manager.speak(req).await?;
        let _ = self.state_machine.transition(ConversationState::Speaking);
        {
            self.metrics.write().await.listening_resumed = false;
        }
        self.emit_state_changed("TTS speaking started").await;
        Ok(accepted)
    }

    /// Manually interrupts active TTS playback immediately (same path as voice barge-in cancellation).
    pub async fn interrupt_now(self: &Arc<Self>) -> VoiceResult<ConversationStatus> {
        let _ = self.ensure_started().await;
        self.execute_interruption_cancellation(1.0, false).await;
        Ok(self.status().await)
    }

    pub async fn update_barge_in_config(&self, cfg: BargeInConfig) -> ConversationStatus {
        self.voice_manager.update_barge_in_config(cfg);
        self.emit_state_changed("Barge-in sensitivity/config updated")
            .await;
        self.status().await
    }

    pub async fn clear_error(&self) -> ConversationStatus {
        self.metrics.write().await.last_error = None;
        self.emit_state_changed("Cleared conversation notice").await;
        self.status().await
    }

    pub async fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        let _ = self.stop_conversation().await;
        {
            let mut tx = self.utterance_tx.lock().await;
            *tx = None;
        }
        self.voice_manager.set_utterance_sink(None).await;
        let mut handles = self.worker_handles.lock().await;
        for h in handles.drain(..) {
            h.abort();
        }
        *self.workers_started.lock().await = false;
    }

    async fn execute_interruption_cancellation(&self, confidence: f32, emit_interrupt_event: bool) {
        if self
            .interruption_in_progress
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let t0 = Instant::now();
        // 1. Immediately clear playback echo-tail mask so ongoing user words are captured intact
        self.tts_manager
            .playback_reference()
            .clear_for_interruption();

        let _ = self
            .state_machine
            .transition(ConversationState::Interrupted);

        // 2. Immediately cancel TTS playback & clear pending queue so old speech cannot restart
        let stop_res = self.tts_manager.stop().await;
        let cancel_latency_ms = t0.elapsed().as_millis() as u64;

        {
            let mut m = self.metrics.write().await;
            m.interruption_count += 1;
            m.last_interruption_latency_ms = Some(cancel_latency_ms);
            if let Err(ref e) = stop_res {
                m.last_error = Some(e.to_string());
            } else {
                m.last_error = None;
            }
            m.listening_resumed = self.session_active.load(Ordering::SeqCst);
        }

        if emit_interrupt_event {
            let st = self.status().await;
            let _ = self
                .telemetry_tx
                .send(ConversationTelemetryEvent::InterruptionDetected {
                    tts_cancel_latency_ms: cancel_latency_ms,
                    confidence,
                    status: st,
                });
        }

        // 3. Return cleanly to Listening if active session (or Idle if session inactive)
        if self.session_active.load(Ordering::SeqCst) {
            let _ = self.state_machine.transition(ConversationState::Listening);
            self.emit_state_changed("TTS interrupted; listening for user command")
                .await;
        } else {
            let _ = self.state_machine.transition(ConversationState::Idle);
            self.emit_state_changed("TTS interrupted").await;
        }

        self.interruption_in_progress.store(false, Ordering::SeqCst);
        info!(
            "TTS interruption completed in {}ms (confidence={:.2})",
            cancel_latency_ms, confidence
        );
    }

    async fn barge_in_loop(self: Arc<Self>) {
        let notifier = self.voice_manager.barge_in_notifier();
        let mut bi_rx = self.voice_manager.subscribe_barge_in();

        loop {
            if self.shutdown_flag.load(Ordering::SeqCst) {
                break;
            }
            tokio::select! {
                _ = notifier.notified() => {}
                recv = bi_rx.recv() => {
                    if recv.is_err() && self.shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                }
            }

            if self.shutdown_flag.load(Ordering::SeqCst) {
                break;
            }

            let cur = self.state_machine.current();
            let tts_active = matches!(
                self.tts_manager.get_status().await.state,
                TtsState::Speaking | TtsState::Synthesizing | TtsState::Paused
            );

            if cur == ConversationState::Speaking || tts_active {
                let conf = match bi_rx.try_recv() {
                    Ok(ev) => ev.confidence,
                    Err(_) => 0.85,
                };
                self.execute_interruption_cancellation(conf, true).await;
            }
        }
    }

    /// Processes a single utterance (either pushed by VAD or injected directly in tests) through
    /// offline STT with deduplication, cancellation safety, and timeout recovery.
    pub async fn process_captured_utterance(
        &self,
        utterance: AudioUtterance,
    ) -> VoiceResult<Option<SttTranscriptionResult>> {
        // Deduplication gate ensures an interrupted utterance is never transcribed twice
        {
            let mut cache = self.recent_utterance_ids.lock().await;
            if cache.iter().any(|id| id == &utterance.utterance_id) {
                warn!("Duplicate utterance '{}' skipped.", utterance.utterance_id);
                return Ok(None);
            }
            if cache.len() >= RECENT_UTTERANCE_CACHE_CAP {
                cache.pop_front();
            }
            cache.push_back(utterance.utterance_id.clone());
        }

        // If TTS somehow remained active right as an interruption utterance arrived, stop it immediately
        if utterance.is_interruption
            && matches!(
                self.tts_manager.get_status().await.state,
                TtsState::Speaking | TtsState::Synthesizing
            )
        {
            self.execute_interruption_cancellation(0.9, true).await;
        }

        let gen = self.generation.load(Ordering::SeqCst);
        let timeout_dur = Duration::from_millis(self.stt_timeout_ms.load(Ordering::Relaxed));

        let _ = self
            .state_machine
            .transition(ConversationState::ProcessingSpeech);
        self.emit_state_changed("Transcribing user speech offline")
            .await;

        let stt_future = self.stt_manager.transcribe_utterance(&utterance);
        let outcome = tokio::time::timeout(timeout_dur, stt_future).await;

        // If user stopped or shut down while STT ran, cancel silently without overwriting Idle
        if self.shutdown_flag.load(Ordering::SeqCst)
            || gen != self.generation.load(Ordering::SeqCst)
        {
            let _ = self.stt_manager.cancel_transcription().await;
            self.state_machine.force(ConversationState::Idle);
            return Err(VoiceError::SttCancelled);
        }

        match outcome {
            Ok(Ok(result)) => {
                {
                    let mut m = self.metrics.write().await;
                    m.last_transcript = Some(result.clone());
                    m.last_error = None;
                    if utterance.is_interruption
                        && !result.is_blank_or_noise
                        && !result.text.is_empty()
                    {
                        m.last_interruption_text = Some(result.text.clone());
                    }
                    m.listening_resumed = self.session_active.load(Ordering::SeqCst);
                }

                if self.session_active.load(Ordering::SeqCst) {
                    let _ = self.state_machine.transition(ConversationState::Listening);
                } else {
                    let _ = self.state_machine.transition(ConversationState::Idle);
                }

                let status = self.status().await;
                let _ = self
                    .telemetry_tx
                    .send(ConversationTelemetryEvent::SpeechProcessed {
                        result: result.clone(),
                        was_interruption: utterance.is_interruption,
                        status: status.clone(),
                    });
                self.emit_state_changed("Listening resumed").await;
                Ok(Some(result))
            }
            Ok(Err(VoiceError::SttCancelled)) => {
                self.return_to_post_recovery_state().await;
                Err(VoiceError::SttCancelled)
            }
            Ok(Err(e)) => {
                let err_msg = e.to_string();
                let _ = self.state_machine.transition(ConversationState::Recovering);
                {
                    let mut m = self.metrics.write().await;
                    m.last_error = Some(err_msg.clone());
                }
                let err_st = self.status().await;
                let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                    message: err_msg.clone(),
                    status: err_st,
                });
                self.return_to_post_recovery_state().await;
                Err(e)
            }
            Err(_elapsed) => {
                // STT timeout exceeded -> cancel orphan request cleanly and recover
                let _ = self.stt_manager.cancel_transcription().await;
                let elapsed_ms = timeout_dur.as_millis() as u64;
                let err = VoiceError::SttTimeout(elapsed_ms);
                let _ = self.state_machine.transition(ConversationState::Recovering);
                {
                    let mut m = self.metrics.write().await;
                    m.last_error = Some(err.to_string());
                }
                let status = self.status().await;
                let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                    message: err.to_string(),
                    status,
                });
                self.return_to_post_recovery_state().await;
                Err(err)
            }
        }
    }

    async fn return_to_post_recovery_state(&self) {
        if self.session_active.load(Ordering::SeqCst)
            && self.voice_manager.current_state().is_active()
        {
            {
                self.metrics.write().await.listening_resumed = true;
            }
            let _ = self.state_machine.transition(ConversationState::Listening);
            let st = self.status().await;
            let _ = self
                .telemetry_tx
                .send(ConversationTelemetryEvent::Recovered {
                    message: "Listening resumed after speech processing notice.".to_string(),
                    status: st,
                });
        } else {
            self.session_active.store(false, Ordering::SeqCst);
            let _ = self.state_machine.transition(ConversationState::Idle);
            self.emit_state_changed("Returned cleanly to Idle").await;
        }
    }

    async fn utterance_processing_loop(
        self: Arc<Self>,
        mut utt_rx: mpsc::Receiver<AudioUtterance>,
    ) {
        while let Some(utterance) = utt_rx.recv().await {
            if self.shutdown_flag.load(Ordering::SeqCst) {
                break;
            }
            // Enforce lightweight RAM headroom awareness via ResourceManager before decoding
            let ceiling = self.resource_manager.get_memory_ceiling();
            let used = self.resource_manager.get_total_allocated_ram_mb();
            if used > ceiling + 256 {
                warn!(
                    "Resource ceiling exceeded ({} MB > {} MB) during voice utterance processing; recovering safely",
                    used, ceiling
                );
                let _ = self.state_machine.transition(ConversationState::Recovering);
                let msg = format!(
                    "Memory ceiling reached ({} MB allocated vs {} MB ceiling); skipped STT decode.",
                    used, ceiling
                );
                self.metrics.write().await.last_error = Some(msg.clone());
                let st = self.status().await;
                let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                    message: msg,
                    status: st,
                });
                self.return_to_post_recovery_state().await;
                continue;
            }

            let _ = self.process_captured_utterance(utterance).await;
        }
    }

    async fn lifecycle_monitor_loop(self: Arc<Self>) {
        let mut tts_rx = self.tts_manager.subscribe();
        let cap_err_notify = self.voice_manager.capture_error_notifier();

        loop {
            if self.shutdown_flag.load(Ordering::SeqCst) {
                break;
            }

            tokio::select! {
                _ = cap_err_notify.notified() => {
                    if self.shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    self.handle_capture_disconnect_recovery().await;
                }
                tts_ev = tts_rx.recv() => {
                    if self.shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    match tts_ev {
                        Ok(TtsTelemetryEvent::StateChanged { status }) => {
                            let cur = self.state_machine.current();
                            if matches!(status.state, TtsState::Speaking | TtsState::Synthesizing)
                                && matches!(cur, ConversationState::Idle | ConversationState::Listening)
                            {
                                let _ = self.state_machine.transition(ConversationState::Speaking);
                                self.metrics.write().await.listening_resumed = false;
                                self.emit_state_changed("TTS speaking started").await;
                            } else if status.state == TtsState::Idle
                                && cur == ConversationState::Speaking
                                && status.queued_count == 0
                            {
                                if self.session_active.load(Ordering::SeqCst)
                                    && self.voice_manager.current_state().is_active()
                                {
                                    self.metrics.write().await.listening_resumed = true;
                                    let _ = self.state_machine.transition(ConversationState::Listening);
                                    self.emit_state_changed("TTS finished; listening resumed").await;
                                } else {
                                    let _ = self.state_machine.transition(ConversationState::Idle);
                                    self.emit_state_changed("TTS playback finished").await;
                                }
                            }
                        }
                        Ok(TtsTelemetryEvent::PlaybackCompleted { .. }) => {
                            if self.state_machine.current() == ConversationState::Speaking {
                                let tts_st = self.tts_manager.get_status().await;
                                if tts_st.queued_count == 0 {
                                    if self.session_active.load(Ordering::SeqCst) {
                                        self.metrics.write().await.listening_resumed = true;
                                        let _ = self.state_machine.transition(ConversationState::Listening);
                                        self.emit_state_changed("Playback finished; listening resumed").await;
                                    } else {
                                        let _ = self.state_machine.transition(ConversationState::Idle);
                                        self.emit_state_changed("Playback finished").await;
                                    }
                                }
                            }
                        }
                        Ok(TtsTelemetryEvent::Error { message, .. }) => {
                            let _ = self.state_machine.transition(ConversationState::Recovering);
                            self.metrics.write().await.last_error = Some(message.clone());
                            let st = self.status().await;
                            let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                                message,
                                status: st,
                            });
                            self.return_to_post_recovery_state().await;
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    }

    async fn handle_capture_disconnect_recovery(&self) {
        let _ = self.state_machine.transition(ConversationState::Recovering);
        let _ = self.tts_manager.stop().await;
        let _ = self.voice_manager.stop_capture().await;

        {
            let mut m = self.metrics.write().await;
            m.last_error =
                Some("Microphone disconnected; attempting safe device recovery...".into());
        }
        self.emit_state_changed("Recovering from microphone disconnect")
            .await;

        tokio::time::sleep(Duration::from_millis(250)).await;

        if self.session_active.load(Ordering::SeqCst)
            && self.voice_manager.start_capture(None).await.is_ok()
        {
            {
                let mut m = self.metrics.write().await;
                m.last_error = None;
                m.listening_resumed = true;
            }
            let _ = self.state_machine.transition(ConversationState::Listening);
            let st = self.status().await;
            let _ = self
                .telemetry_tx
                .send(ConversationTelemetryEvent::Recovered {
                    message: "Audio input re-acquired cleanly.".to_string(),
                    status: st,
                });
        } else {
            self.session_active.store(false, Ordering::SeqCst);
            {
                let mut m = self.metrics.write().await;
                m.last_error = Some(
                    "Audio input unavailable after disconnect; voice capture reset cleanly.".into(),
                );
                m.listening_resumed = false;
            }
            let _ = self.state_machine.transition(ConversationState::Idle);
            let st = self.status().await;
            let _ = self.telemetry_tx.send(ConversationTelemetryEvent::Error {
                message: "Microphone disconnected; returned safely to Idle.".to_string(),
                status: st,
            });
        }
    }
}

/// Also keeps `VoiceFramePipeline` directly accessible for deterministic offline/synthetic testing.
#[allow(dead_code)]
fn _assert_pipeline_sync(_p: &VoiceFramePipeline) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stt::{sanitize_whisper_text, SttInferenceBackend, SttLanguage, SttSegment};
    use crate::stt_model::SttModelManager;
    use crate::tts::{SynthesizedAudio, TtsSynthesisBackend, TtsVoiceInfo};
    use crate::tts_playback::MockPlaybackSink;
    use async_trait::async_trait;
    use std::path::Path;
    use tokio::sync::watch;

    struct SlowMockStt {
        delay_ms: AtomicU64,
        calls: AtomicU64,
        text: String,
    }

    #[async_trait]
    impl SttInferenceBackend for SlowMockStt {
        fn is_binary_available(&self) -> bool {
            true
        }
        async fn is_loaded(&self) -> bool {
            true
        }
        async fn active_model_id(&self) -> Option<String> {
            Some("whisper-base-q5_1".to_string())
        }
        async fn measure_ram_mb(&self) -> f64 {
            160.0
        }
        async fn load_model(
            &self,
            _: &Path,
            _: &str,
            _: usize,
            _: usize,
            _: bool,
        ) -> VoiceResult<()> {
            Ok(())
        }
        async fn unload_model(&self) -> VoiceResult<()> {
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
            let d = self.delay_ms.load(Ordering::SeqCst);
            if d > 0 {
                tokio::select! {
                    _ = cancel_rx.changed() => return Err(VoiceError::SttCancelled),
                    _ = tokio::time::sleep(Duration::from_millis(d)) => {}
                }
            }
            let segs = vec![SttSegment {
                id: 0,
                text: self.text.clone(),
                start_sec: 0.0,
                end_sec: 1.0,
                no_speech_prob: 0.02,
            }];
            let (cleaned, blank) = sanitize_whisper_text(&self.text, &segs);
            Ok(SttTranscriptionResult {
                utterance_id: utterance_id.to_string(),
                text: cleaned,
                language: language.as_whisper_code().to_string(),
                detected_language_probability: Some(0.95),
                duration_ms,
                inference_ms: d,
                real_time_factor: 0.1,
                model_id: "whisper-base-q5_1".to_string(),
                is_local: true,
                is_blank_or_noise: blank,
                segments: segs,
                timestamp_utc: chrono::Utc::now().to_rfc3339(),
            })
        }
    }

    struct MockTtsBackend;

    #[async_trait]
    impl TtsSynthesisBackend for MockTtsBackend {
        async fn list_voices(&self) -> VoiceResult<Vec<TtsVoiceInfo>> {
            Ok(vec![TtsVoiceInfo {
                id: "mock-en".to_string(),
                name: "Mock English".to_string(),
                language: "en-US".to_string(),
                gender: "Male".to_string(),
                vendor: "Microsoft".to_string(),
                engine: "Mock OneCore".to_string(),
                is_english: true,
                is_tamil: false,
            }])
        }
        async fn synthesize_to_pcm(
            &self,
            text: &str,
            _voice_id: &str,
            _rate: i32,
        ) -> VoiceResult<SynthesizedAudio> {
            Ok(SynthesizedAudio {
                samples: vec![4000i16; text.len().max(10) * 100],
                sample_rate: 22_050,
                channels: 1,
                duration_ms: 800,
                synthesis_ms: 5,
            })
        }
    }

    fn build_harness(
        stt_delay_ms: u64,
        stt_text: &str,
        tts_step_ms: u64,
    ) -> (
        Arc<ConversationManager>,
        Arc<SlowMockStt>,
        Arc<MockPlaybackSink>,
    ) {
        let rm = Arc::new(ResourceManager::new(4096, 3));
        let vm = Arc::new(VoiceManager::default());
        let mm = Arc::new(SttModelManager::new(Some(
            std::env::temp_dir().join(format!("nexora_conv_{}", uuid::Uuid::new_v4())),
        )));
        let stt_backend = Arc::new(SlowMockStt {
            delay_ms: AtomicU64::new(stt_delay_ms),
            calls: AtomicU64::new(0),
            text: stt_text.to_string(),
        });
        let stt = Arc::new(SttManager::with_backend(
            mm,
            rm.clone(),
            stt_backend.clone(),
        ));
        let playback = Arc::new(MockPlaybackSink::available(Duration::from_millis(
            tts_step_ms,
        )));
        let tts = Arc::new(TtsManager::with_backends(
            Arc::new(MockTtsBackend),
            playback.clone(),
            rm.clone(),
        ));
        let conv = Arc::new(ConversationManager::new(vm, tts, stt, rm));
        (conv, stt_backend, playback)
    }

    #[test]
    fn test_conversation_state_machine_transitions() {
        let sm = ConversationStateMachine::new();
        assert_eq!(sm.current(), ConversationState::Idle);
        assert!(sm.transition(ConversationState::Listening).is_ok());
        assert!(sm.transition(ConversationState::Speaking).is_ok());
        assert!(sm.transition(ConversationState::Interrupted).is_ok());
        assert!(sm.transition(ConversationState::Listening).is_ok());
        assert!(sm.transition(ConversationState::ProcessingSpeech).is_ok());
        assert!(sm.transition(ConversationState::Listening).is_ok());
        assert!(sm.transition(ConversationState::Recovering).is_ok());
        assert!(sm.transition(ConversationState::Idle).is_ok());

        // Disallow impossible transition Idle -> Interrupted or ProcessingSpeech directly
        assert!(sm.transition(ConversationState::Interrupted).is_err());
        assert!(sm.transition(ConversationState::ProcessingSpeech).is_err());
    }

    #[tokio::test]
    async fn test_barge_in_cancels_tts_rapidly_and_prevents_restart_and_duplication() {
        let (conv, stt_backend, _pb) = build_harness(15, "Stop speaking now", 25);
        conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Listening);

        // Enqueue 2 utterances on TTS (active + queued)
        conv.speak(TtsSpeakRequest {
            text: "First long spoken sentence from NEXORA.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();
        conv.speak(TtsSpeakRequest {
            text: "Second queued sentence must never play after barge-in.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        // Wait until Speaking starts
        for _ in 0..40 {
            if conv.tts_manager.get_status().await.state == TtsState::Speaking {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Simulate real-time barge-in notification from VoiceManager
        conv.voice_manager.barge_in_notifier().notify_one();

        for _ in 0..40 {
            let st = conv.status().await;
            if st.interruption_count == 1 && st.tts_state == TtsState::Idle {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let st = conv.status().await;
        assert_eq!(st.interruption_count, 1);
        assert_eq!(st.tts_state, TtsState::Idle);
        assert_eq!(conv.tts_manager.get_status().await.queued_count, 0);
        assert!(
            st.last_interruption_latency_ms.unwrap_or(999) < 300,
            "TTS cancel latency exceeded 300ms target: {:?}",
            st.last_interruption_latency_ms
        );

        // Verify utterance captured from interruption passes through STT exactly once (non-duplicated)
        let utt = AudioUtterance::from_interruption_pcm(vec![400i16; 4800]);
        let utt_clone = utt.clone();
        let res1 = conv.process_captured_utterance(utt).await.unwrap();
        assert_eq!(res1.unwrap().text, "Stop speaking now");

        let dup = conv.process_captured_utterance(utt_clone).await.unwrap();
        assert!(dup.is_none(), "Duplicate utterance ID must be rejected");
        assert_eq!(stt_backend.calls.load(Ordering::SeqCst), 1);

        let final_st = conv.status().await;
        assert_eq!(final_st.state, ConversationState::Listening);
        assert_eq!(
            final_st.last_interruption_text.as_deref(),
            Some("Stop speaking now")
        );
        assert!(final_st.listening_resumed);

        conv.shutdown().await;
    }

    #[tokio::test]
    async fn test_repeated_rapid_interruptions_and_cancellation_races() {
        let (conv, _stt, _pb) = build_harness(10, "Interrupted again", 20);
        conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);

        for round in 0..4 {
            conv.state_machine.force(ConversationState::Listening);
            conv.speak(TtsSpeakRequest {
                text: format!("Repeated TTS sentence {}", round),
                voice_id: None,
                language: None,
                interrupt: false,
            })
            .await
            .unwrap();

            // Trigger immediate racing interruption (including concurrent stop & interrupt calls)
            let c1 = conv.clone();
            let c2 = conv.clone();
            let (r1, r2) = tokio::join!(c1.interrupt_now(), c2.interrupt_now());
            assert!(r1.is_ok() && r2.is_ok());

            assert_eq!(conv.tts_manager.get_status().await.state, TtsState::Idle);
        }

        assert!(conv.status().await.interruption_count >= 4);
        conv.shutdown().await;
    }

    #[tokio::test]
    async fn test_stt_timeout_cancels_cleanly_and_recovers() {
        let (conv, _stt, _pb) = build_harness(2500, "Too slow", 10);
        conv.set_stt_timeout(Duration::from_millis(80));
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Listening);

        let utt = AudioUtterance::from_interruption_pcm(vec![300i16; 3200]);
        let res = conv.process_captured_utterance(utt).await;
        assert!(matches!(res, Err(VoiceError::SttTimeout(_))));

        // Should have cleanly recovered out of ProcessingSpeech and back to Idle (since mock mic wasn't active)
        let st = conv.status().await;
        assert!(matches!(
            st.state,
            ConversationState::Idle | ConversationState::Listening
        ));
        assert!(st.last_error.as_deref().unwrap_or("").contains("timed out"));

        conv.shutdown().await;
    }

    #[tokio::test]
    async fn test_shutdown_while_speaking_and_listening_cleans_all_state() {
        let (conv, _stt, _pb) = build_harness(500, "Cancel mid decode", 25);
        conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Listening);

        conv.speak(TtsSpeakRequest {
            text: "Speaking during abrupt shutdown test.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        tokio::time::sleep(Duration::from_millis(20)).await;
        conv.shutdown().await;

        assert_eq!(conv.current_state(), ConversationState::Idle);
        assert_eq!(conv.tts_manager.get_status().await.state, TtsState::Idle);
        assert_eq!(conv.voice_manager.current_state(), AudioState::Idle);
    }

    #[tokio::test]
    async fn test_resource_limit_enforced_during_utterance_loop() {
        let (conv, stt_backend, _pb) = build_harness(10, "Should skip decode", 10);
        conv.resource_manager.set_memory_ceiling(512);
        conv.resource_manager.record_model_loaded(900); // > 512 + 256 -> rejects STT trigger safely

        let tx = conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Listening);

        tx.send(AudioUtterance::from_interruption_pcm(vec![200i16; 3200]))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;

        assert_eq!(stt_backend.calls.load(Ordering::SeqCst), 0);
        assert!(conv
            .status()
            .await
            .last_error
            .as_deref()
            .unwrap_or("")
            .contains("Memory ceiling"));

        conv.shutdown().await;
    }

    #[tokio::test]
    async fn test_shutdown_while_listening_and_mid_stt_cancels_cleanly() {
        let (conv, _stt, _pb) = build_harness(800, "Never finishes", 10);
        conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Listening);

        let c_clone = conv.clone();
        let utt = AudioUtterance::from_interruption_pcm(vec![350i16; 4800]);
        let decode_handle =
            tokio::spawn(async move { c_clone.process_captured_utterance(utt).await });

        // Wait until STT processing enters ProcessingSpeech
        for _ in 0..30 {
            if conv.current_state() == ConversationState::ProcessingSpeech {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(conv.current_state(), ConversationState::ProcessingSpeech);

        // Shutdown while processing speech/listening
        conv.shutdown().await;
        let res = decode_handle.await.unwrap();
        assert!(matches!(res, Err(VoiceError::SttCancelled)));
        assert_eq!(conv.current_state(), ConversationState::Idle);
        assert!(!conv.is_session_active());
    }

    #[tokio::test]
    async fn test_device_disconnect_triggers_recovering_state_and_safe_reset() {
        let (conv, _stt, _pb) = build_harness(10, "ok", 25);
        let mut rx = conv.subscribe();
        conv.ensure_started().await;
        conv.session_active.store(true, Ordering::SeqCst);
        conv.state_machine.force(ConversationState::Speaking);

        // Enqueue TTS so speaker/TTS must stop cleanly on mic failure recovery
        conv.speak(TtsSpeakRequest {
            text: "Playing before disconnect.".to_string(),
            voice_id: None,
            language: None,
            interrupt: false,
        })
        .await
        .unwrap();

        // Allow background lifecycle task to subscribe before triggering simulated disconnect
        tokio::task::yield_now().await;
        // Simulate hardware capture disconnect notification from AudioWorker
        conv.voice_manager.capture_error_notifier().notify_one();

        // Observe Recovering transition followed by clean Listening (if device present) or Idle
        let mut saw_recovering = false;
        for _ in 0..40 {
            if let Ok(Ok(ConversationTelemetryEvent::StateChanged { status, .. })) =
                tokio::time::timeout(Duration::from_millis(50), rx.recv()).await
            {
                if status.state == ConversationState::Recovering {
                    saw_recovering = true;
                    break;
                }
            }
        }
        assert!(
            saw_recovering,
            "Must enter Recovering state on device disconnect"
        );

        // Wait for bounded recovery attempt to finish without hanging or leaving TTS active
        tokio::time::sleep(Duration::from_millis(450)).await;
        assert_eq!(conv.tts_manager.get_status().await.state, TtsState::Idle);
        assert!(matches!(
            conv.current_state(),
            ConversationState::Idle | ConversationState::Listening
        ));

        conv.shutdown().await;
    }
}
