use crate::tts_playback::PlaybackReferenceSnapshot;
use crate::vad::VadDecision;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BargeInEnvironmentMode {
    /// Optimized for USB/wired headsets where playback bleed into the mic is heavily attenuated.
    #[default]
    Headset,
    /// Stricter playback-envelope masking & longer echo tail suppression for open speakers.
    /// Note: this uses playback-aware gating/masking rather than full adaptive NLMS AEC.
    Speaker,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BargeInConfig {
    pub enabled: bool,
    /// Interruption sensitivity in [0.0, 1.0]. Higher = easier/faster trigger, lower = stricter noise rejection.
    pub sensitivity: f32,
    pub environment_mode: BargeInEnvironmentMode,
    /// Duration (ms) after playback stops during which residual speaker echo is masked.
    pub echo_tail_suppression_ms: u64,
    /// Cooldown (ms) after a confirmed interruption before another trigger can fire.
    pub post_interrupt_cooldown_ms: u64,
}

impl Default for BargeInConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sensitivity: 0.55,
            environment_mode: BargeInEnvironmentMode::Headset,
            echo_tail_suppression_ms: 200,
            post_interrupt_cooldown_ms: 600,
        }
    }
}

impl BargeInConfig {
    pub fn sanitized(mut self) -> Self {
        self.sensitivity = self.sensitivity.clamp(0.0, 1.0);
        self.echo_tail_suppression_ms = self.echo_tail_suppression_ms.clamp(80, 1200);
        self.post_interrupt_cooldown_ms = self.post_interrupt_cooldown_ms.clamp(200, 3000);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BargeInEvent {
    pub epoch_ms: u64,
    pub confidence: f32,
    pub energy_dbfs: f32,
    pub zcr: f32,
    pub playback_was_active: bool,
    pub confirmed_frames: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BargeInFrameDecision {
    pub interruption_triggered: bool,
    pub false_trigger_suppressed: bool,
    pub suppress_vad_to_stt: bool,
    pub impulse_rejected: bool,
    pub confidence: f32,
    pub speech_streak: usize,
    pub energy_dbfs: f32,
    pub threshold_dbfs: f32,
}

/// Playback-aware human speech interruption detector operating on 30ms denoised canonical PCM frames.
/// Combines sustained temporal confirmation, vocal zero-crossing rate gating, impulsive click rejection,
/// stationary ambient noise floor isolation, and playback-envelope masking to block false barge-in triggers.
pub struct BargeInDetector {
    config: BargeInConfig,
    epoch: Instant,
    ambient_floor_dbfs: f32,
    speech_streak: usize,
    prev_energy_dbfs: f32,
    cooldown_until: Option<Instant>,
}

impl BargeInDetector {
    pub fn new(config: BargeInConfig) -> Self {
        Self {
            config: config.sanitized(),
            epoch: Instant::now(),
            ambient_floor_dbfs: -62.0,
            speech_streak: 0,
            prev_energy_dbfs: -100.0,
            cooldown_until: None,
        }
    }

    pub fn config(&self) -> BargeInConfig {
        self.config
    }

    pub fn update_config(&mut self, config: BargeInConfig) {
        self.config = config.sanitized();
    }

    pub fn reset(&mut self) {
        self.speech_streak = 0;
        self.prev_energy_dbfs = -100.0;
        self.cooldown_until = None;
    }

    pub fn required_confirmation_frames(&self) -> usize {
        let s = self.config.sensitivity.clamp(0.0, 1.0);
        match self.config.environment_mode {
            // 4..7 frames = 120..210 ms @ 30ms/frame (well within <300ms target including stop)
            BargeInEnvironmentMode::Headset => (7.0 - 3.0 * s).round().clamp(4.0, 7.0) as usize,
            // 6..9 frames = 180..270 ms to reject open-speaker bursts cleanly
            BargeInEnvironmentMode::Speaker => (9.0 - 3.0 * s).round().clamp(6.0, 9.0) as usize,
        }
    }

    pub fn effective_echo_tail_ms(&self) -> u64 {
        match self.config.environment_mode {
            BargeInEnvironmentMode::Headset => self.config.echo_tail_suppression_ms.clamp(80, 1000),
            BargeInEnvironmentMode::Speaker => self
                .config
                .echo_tail_suppression_ms
                .max(300)
                .clamp(300, 1200),
        }
    }

    /// Evaluates one 30ms mono PCM frame against VAD output and live TTS playback reference envelope.
    pub fn evaluate_frame(
        &mut self,
        frame: &[f32],
        vad_decision: &VadDecision,
        playback: PlaybackReferenceSnapshot,
    ) -> BargeInFrameDecision {
        let playback_or_tail =
            playback.is_playing || playback.ms_since_last_active < self.effective_echo_tail_ms();

        if frame.is_empty() {
            self.speech_streak = 0;
            return BargeInFrameDecision {
                interruption_triggered: false,
                false_trigger_suppressed: false,
                suppress_vad_to_stt: playback_or_tail,
                impulse_rejected: false,
                confidence: 0.0,
                speech_streak: 0,
                energy_dbfs: -100.0,
                threshold_dbfs: -50.0,
            };
        }

        let (rms, peak_abs, zcr) = analyze_frame_features(frame);
        let energy_dbfs = if rms < 1e-5 {
            -100.0
        } else {
            (20.0 * rms.log10()).clamp(-100.0, 0.0)
        };
        let crest_factor = peak_abs / rms.max(1e-6);

        // Adapt ambient stationary floor ONLY during genuine quiet non-playback periods so fan/AC
        // noise is tracked without speaker bleed or user speech raising the floor.
        if !playback_or_tail && !vad_decision.is_speech && energy_dbfs > -95.0 {
            if energy_dbfs < self.ambient_floor_dbfs {
                self.ambient_floor_dbfs = 0.85 * self.ambient_floor_dbfs + 0.15 * energy_dbfs;
            } else if energy_dbfs < -35.0 {
                self.ambient_floor_dbfs = 0.995 * self.ambient_floor_dbfs + 0.005 * energy_dbfs;
            }
            self.ambient_floor_dbfs = self.ambient_floor_dbfs.clamp(-80.0, -38.0);
        }

        let s = self.config.sensitivity.clamp(0.0, 1.0);
        let snr_margin_db = match self.config.environment_mode {
            BargeInEnvironmentMode::Headset => 18.0 - s * 8.0,
            BargeInEnvironmentMode::Speaker => 21.0 - s * 7.0,
        };
        let min_abs_dbfs = match self.config.environment_mode {
            BargeInEnvironmentMode::Headset => -48.0,
            BargeInEnvironmentMode::Speaker => -40.0,
        };

        let mut threshold_dbfs = (self.ambient_floor_dbfs + snr_margin_db).max(min_abs_dbfs);

        // Apply playback-aware masking floor while audio is playing or within echo reverberation tail.
        if playback_or_tail && playback.rms_dbfs > -55.0 {
            let playback_masked_floor = match self.config.environment_mode {
                BargeInEnvironmentMode::Headset => playback.rms_dbfs - 28.0,
                BargeInEnvironmentMode::Speaker => playback.rms_dbfs - 14.0 + (4.0 - 3.0 * s),
            };
            threshold_dbfs = threshold_dbfs
                .max(playback_masked_floor)
                .clamp(-50.0, -14.0);
        }

        let in_cooldown = self
            .cooldown_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);

        if in_cooldown || !self.config.enabled || !playback_or_tail {
            self.speech_streak = 0;
            self.prev_energy_dbfs = energy_dbfs;
            return BargeInFrameDecision {
                interruption_triggered: false,
                false_trigger_suppressed: false,
                suppress_vad_to_stt: playback_or_tail,
                impulse_rejected: false,
                confidence: 0.0,
                speech_streak: 0,
                energy_dbfs,
                threshold_dbfs,
            };
        }

        // Distinguish sustained vocal articulation from impulsive keyboard clicks / taps / hiss
        let zcr_voiced = (0.008..=0.35).contains(&zcr);
        let sudden_jump = (energy_dbfs - self.prev_energy_dbfs) > 18.0 && self.speech_streak == 0;
        let is_impulse = crest_factor >= 7.5 || (sudden_jump && crest_factor >= 4.8);
        let above_threshold = energy_dbfs >= threshold_dbfs;
        let vad_support = vad_decision.speech_probability >= (0.55 - s * 0.20)
            || energy_dbfs >= threshold_dbfs + 3.0;

        self.prev_energy_dbfs = energy_dbfs;

        if is_impulse && above_threshold {
            // Single-frame impulse transient rejected cleanly
            self.speech_streak = 0;
            return BargeInFrameDecision {
                interruption_triggered: false,
                false_trigger_suppressed: true,
                suppress_vad_to_stt: true,
                impulse_rejected: true,
                confidence: 0.0,
                speech_streak: 0,
                energy_dbfs,
                threshold_dbfs,
            };
        }

        if above_threshold && zcr_voiced && vad_support {
            self.speech_streak += 1;
        } else {
            // Do not allow isolated clicks separated by silence to accumulate
            let suppressed = self.speech_streak > 0 || energy_dbfs > self.ambient_floor_dbfs + 8.0;
            self.speech_streak = 0;
            return BargeInFrameDecision {
                interruption_triggered: false,
                false_trigger_suppressed: suppressed,
                suppress_vad_to_stt: true,
                impulse_rejected: false,
                confidence: 0.0,
                speech_streak: 0,
                energy_dbfs,
                threshold_dbfs,
            };
        }

        let required = self.required_confirmation_frames();
        let confidence = ((self.speech_streak as f32 / required as f32) * 0.7
            + ((energy_dbfs - threshold_dbfs).clamp(0.0, 20.0) / 20.0) * 0.3)
            .clamp(0.0, 1.0);

        if self.speech_streak >= required {
            let confirmed = self.speech_streak;
            self.speech_streak = 0;
            self.cooldown_until = Some(
                Instant::now() + Duration::from_millis(self.config.post_interrupt_cooldown_ms),
            );

            return BargeInFrameDecision {
                interruption_triggered: true,
                false_trigger_suppressed: false,
                suppress_vad_to_stt: false,
                impulse_rejected: false,
                confidence,
                speech_streak: confirmed,
                energy_dbfs,
                threshold_dbfs,
            };
        }

        BargeInFrameDecision {
            interruption_triggered: false,
            false_trigger_suppressed: false,
            suppress_vad_to_stt: true,
            impulse_rejected: false,
            confidence,
            speech_streak: self.speech_streak,
            energy_dbfs,
            threshold_dbfs,
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
}

fn analyze_frame_features(frame: &[f32]) -> (f32, f32, f32) {
    let mut sum_sq = 0.0f32;
    let mut peak = 0.0f32;
    let mut zero_crossings = 0usize;

    for (idx, &s) in frame.iter().enumerate() {
        sum_sq += s * s;
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        if idx > 0 {
            let prev = frame[idx - 1];
            if (s >= 0.0 && prev < 0.0) || (s < 0.0 && prev >= 0.0) {
                zero_crossings += 1;
            }
        }
    }

    let rms = (sum_sq / frame.len() as f32).sqrt();
    let zcr = zero_crossings as f32 / frame.len() as f32;
    (rms, peak, zcr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::VAD_FRAME_SIZE;

    fn voiced_frame(freq_hz: f32, amp: f32) -> Vec<f32> {
        (0..VAD_FRAME_SIZE)
            .map(|i| (i as f32 * freq_hz * 2.0 * std::f32::consts::PI / 16000.0).sin() * amp)
            .collect()
    }

    fn active_vad(dbfs: f32) -> VadDecision {
        VadDecision {
            is_speech: true,
            speech_probability: 0.9,
            energy_dbfs: dbfs,
            state_changed: false,
        }
    }

    #[test]
    fn test_short_impulse_click_and_high_zcr_noise_rejected_during_playback() {
        let mut detector = BargeInDetector::new(BargeInConfig::default());
        let playing = PlaybackReferenceSnapshot {
            is_playing: true,
            rms_dbfs: -20.0,
            ms_since_last_active: 0,
        };

        // 1. Sharp mechanical keyboard click (single sample spike -> high crest factor > 7.5)
        let mut click = vec![0.001f32; VAD_FRAME_SIZE];
        click[24] = 0.85;
        click[25] = -0.60;
        for _ in 0..8 {
            let d = detector.evaluate_frame(&click, &active_vad(-18.0), playing);
            assert!(
                !d.interruption_triggered,
                "Keyboard click impulse must be rejected"
            );
            assert!(d.impulse_rejected);
        }

        // 2. High-frequency hiss/static burst (every sample alternates sign -> zcr ~ 1.0)
        let hiss: Vec<f32> = (0..VAD_FRAME_SIZE)
            .map(|i| if i % 2 == 0 { 0.25 } else { -0.25 })
            .collect();
        for _ in 0..8 {
            let d = detector.evaluate_frame(&hiss, &active_vad(-12.0), playing);
            assert!(
                !d.interruption_triggered,
                "High-ZCR hiss must not trigger barge-in"
            );
        }
    }

    #[test]
    fn test_stationary_fan_noise_and_speaker_bleed_rejected() {
        let mut detector = BargeInDetector::new(BargeInConfig {
            environment_mode: BargeInEnvironmentMode::Speaker,
            sensitivity: 0.5,
            ..Default::default()
        });

        // Teach ambient fan floor during silence (~ -44 dBFS)
        let fan = voiced_frame(120.0, 0.0085);
        let quiet_vad = VadDecision {
            is_speech: false,
            speech_probability: 0.1,
            energy_dbfs: -44.0,
            state_changed: false,
        };
        let idle_ref = PlaybackReferenceSnapshot::default();
        for _ in 0..35 {
            detector.evaluate_frame(&fan, &quiet_vad, idle_ref);
        }

        // Active loud TTS output (-18 dBFS) producing moderate speaker bleed (-38 dBFS) into mic
        let speaker_ref = PlaybackReferenceSnapshot {
            is_playing: true,
            rms_dbfs: -18.0,
            ms_since_last_active: 0,
        };
        let bleed = voiced_frame(210.0, 0.018);
        for _ in 0..15 {
            let d = detector.evaluate_frame(&bleed, &active_vad(-38.0), speaker_ref);
            assert!(
                !d.interruption_triggered,
                "Moderate speaker bleed ({:.1} dBFS vs thresh {:.1}) must not interrupt",
                d.energy_dbfs, d.threshold_dbfs
            );
            assert!(d.suppress_vad_to_stt);
        }
    }

    #[test]
    fn test_genuine_human_speech_triggers_barge_in_under_300ms_budget() {
        let mut detector = BargeInDetector::new(BargeInConfig {
            sensitivity: 0.6,
            environment_mode: BargeInEnvironmentMode::Headset,
            ..Default::default()
        });
        let playing = PlaybackReferenceSnapshot {
            is_playing: true,
            rms_dbfs: -20.0,
            ms_since_last_active: 0,
        };

        // Sustained human speech (~ -15 dBFS, 180 Hz formant wave)
        let speech = voiced_frame(180.0, 0.25);
        let mut triggered_at_frame = None;
        for f in 1..=10 {
            let d = detector.evaluate_frame(&speech, &active_vad(-15.0), playing);
            if d.interruption_triggered {
                triggered_at_frame = Some(f);
                assert!(d.confidence > 0.7);
                break;
            }
        }
        let frames = triggered_at_frame.expect("Sustained speech during TTS must trigger barge-in");
        assert!(
            frames * 30 <= 240,
            "Headset confirmation should occur within 240ms (got {}ms)",
            frames * 30
        );

        // Verify immediate post-interrupt cooldown prevents duplicate double-firing
        let immediate_next = detector.evaluate_frame(&speech, &active_vad(-15.0), playing);
        assert!(!immediate_next.interruption_triggered);
    }

    #[test]
    fn test_two_isolated_short_bursts_do_not_accumulate_into_false_interrupt() {
        let mut detector = BargeInDetector::new(BargeInConfig::default());
        let playing = PlaybackReferenceSnapshot {
            is_playing: true,
            rms_dbfs: -22.0,
            ms_since_last_active: 0,
        };
        let speech_short = voiced_frame(180.0, 0.30);
        let silence = vec![0.0f32; VAD_FRAME_SIZE];

        for _ in 0..3 {
            detector.evaluate_frame(&speech_short, &active_vad(-14.0), playing);
        }
        // Single silence gap resets streak cleanly
        let gap = detector.evaluate_frame(&silence, &active_vad(-90.0), playing);
        assert_eq!(gap.speech_streak, 0);

        for _ in 0..3 {
            let d = detector.evaluate_frame(&speech_short, &active_vad(-14.0), playing);
            assert!(!d.interruption_triggered);
        }
    }
}
