use serde::{Deserialize, Serialize};

pub const VAD_FRAME_SIZE: usize = 480; // 30ms at 16,000 Hz

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VadConfig {
    /// VAD Sensitivity between 0.0 (strict, requires louder voice) and 1.0 (sensitive, triggers on soft voice).
    pub sensitivity: f32,
    /// Minimum consecutive active speech frames required to declare speech start (default: 3 frames = 90ms).
    pub min_speech_frames: usize,
    /// Silence hangover frames before declaring speech end (default: 15 frames = 450ms).
    pub silence_hangover_frames: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            sensitivity: 0.5,
            min_speech_frames: 3,
            silence_hangover_frames: 15,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VadDecision {
    pub is_speech: bool,
    pub speech_probability: f32,
    pub energy_dbfs: f32,
    pub state_changed: bool,
}

/// Robust, lightweight Voice Activity Detector combining RMS energy tracking,
/// zero-crossing rate analysis, and adaptive noise floor estimation with temporal hysteresis.
pub struct VoiceActivityDetector {
    config: VadConfig,
    noise_floor_dbfs: f32,
    is_active: bool,
    consecutive_speech_frames: usize,
    consecutive_silence_frames: usize,
}

impl VoiceActivityDetector {
    pub fn new(config: VadConfig) -> Self {
        Self {
            config,
            noise_floor_dbfs: -60.0,
            is_active: false,
            consecutive_speech_frames: 0,
            consecutive_silence_frames: 0,
        }
    }

    pub fn config(&self) -> &VadConfig {
        &self.config
    }

    pub fn set_sensitivity(&mut self, sensitivity: f32) {
        self.config.sensitivity = sensitivity.clamp(0.0, 1.0);
    }

    /// Evaluates a 30ms frame (480 samples @ 16kHz) of mono PCM audio.
    pub fn process_frame(&mut self, frame: &[f32]) -> VadDecision {
        if frame.is_empty() {
            return VadDecision {
                is_speech: self.is_active,
                speech_probability: 0.0,
                energy_dbfs: -100.0,
                state_changed: false,
            };
        }

        // 1. RMS Energy in dBFS
        let sum_sq: f32 = frame.iter().map(|s| s * s).sum();
        let rms = (sum_sq / frame.len() as f32).sqrt();
        let energy_dbfs = if rms < 1e-5 {
            -100.0
        } else {
            (20.0 * rms.log10()).clamp(-100.0, 0.0)
        };

        // 2. Zero Crossing Rate (ZCR)
        let mut zero_crossings = 0usize;
        for i in 1..frame.len() {
            if (frame[i] >= 0.0 && frame[i - 1] < 0.0) || (frame[i] < 0.0 && frame[i - 1] >= 0.0) {
                zero_crossings += 1;
            }
        }
        let zcr = zero_crossings as f32 / frame.len() as f32;

        // 3. Adaptive Noise Floor Tracking (leaky minimum tracking)
        if !self.is_active && energy_dbfs > -95.0 {
            if energy_dbfs < self.noise_floor_dbfs {
                // Quick drop to lower floor
                self.noise_floor_dbfs = 0.90 * self.noise_floor_dbfs + 0.10 * energy_dbfs;
            } else {
                // Slow creep upwards to adapt to ambient changes
                self.noise_floor_dbfs = 0.998 * self.noise_floor_dbfs + 0.002 * energy_dbfs;
            }
        }
        self.noise_floor_dbfs = self.noise_floor_dbfs.clamp(-80.0, -35.0);

        // 4. Sensitivity-weighted Speech Threshold
        // At sensitivity 1.0: threshold is 8 dB above noise floor.
        // At sensitivity 0.0: threshold is 24 dB above noise floor.
        let dynamic_margin = 24.0 - (self.config.sensitivity * 16.0);
        let speech_threshold = self.noise_floor_dbfs + dynamic_margin;

        // 5. Probability calculation
        // Human voice typically has ZCR < 0.35 with energy above speech_threshold
        let snr = energy_dbfs - speech_threshold;
        let mut prob = (snr / 12.0 + 0.5).clamp(0.0, 1.0);

        // Penalize excessively high zero-crossing rates (pure high-frequency noise / hiss)
        if zcr > 0.40 {
            prob *= 0.6;
        }

        let instantaneous_speech = prob >= 0.50;

        // 6. Temporal Hysteresis & State Stabilization
        let prev_state = self.is_active;

        if instantaneous_speech {
            self.consecutive_speech_frames += 1;
            self.consecutive_silence_frames = 0;

            if !self.is_active && self.consecutive_speech_frames >= self.config.min_speech_frames {
                self.is_active = true;
            }
        } else {
            self.consecutive_silence_frames += 1;
            self.consecutive_speech_frames = 0;

            if self.is_active
                && self.consecutive_silence_frames >= self.config.silence_hangover_frames
            {
                self.is_active = false;
            }
        }

        VadDecision {
            is_speech: self.is_active,
            speech_probability: prob,
            energy_dbfs,
            state_changed: prev_state != self.is_active,
        }
    }

    pub fn is_speech_active(&self) -> bool {
        self.is_active
    }

    pub fn reset(&mut self) {
        self.is_active = false;
        self.consecutive_speech_frames = 0;
        self.consecutive_silence_frames = 0;
        self.noise_floor_dbfs = -60.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_silence_does_not_trigger_vad() {
        let mut vad = VoiceActivityDetector::new(VadConfig::default());
        let silence = vec![0.0f32; VAD_FRAME_SIZE];

        for _ in 0..10 {
            let dec = vad.process_frame(&silence);
            assert!(!dec.is_speech);
            assert!(!vad.is_speech_active());
        }
    }

    #[test]
    fn test_speech_onset_and_minimum_duration_stabilization() {
        let mut vad = VoiceActivityDetector::new(VadConfig {
            min_speech_frames: 3,
            ..Default::default()
        });

        // Synthetic voiced speech frame (150 Hz sine wave @ 16kHz)
        let mut speech_frame = vec![0.0f32; VAD_FRAME_SIZE];
        for (i, sample) in speech_frame.iter_mut().enumerate() {
            *sample = (i as f32 * 150.0 * 2.0 * std::f32::consts::PI / 16000.0).sin() * 0.4;
        }

        // Frame 1: Speech detected internally, but not yet past 3-frame threshold
        let dec1 = vad.process_frame(&speech_frame);
        assert!(!dec1.is_speech);

        // Frame 2: Still accumulating
        let dec2 = vad.process_frame(&speech_frame);
        assert!(!dec2.is_speech);

        // Frame 3: Hits 3-frame threshold -> Speech active!
        let dec3 = vad.process_frame(&speech_frame);
        assert!(dec3.is_speech);
        assert!(dec3.state_changed);
        assert!(vad.is_speech_active());
    }

    #[test]
    fn test_silence_hangover_prevents_premature_toggling() {
        let mut vad = VoiceActivityDetector::new(VadConfig {
            min_speech_frames: 1,
            silence_hangover_frames: 5,
            ..Default::default()
        });

        let mut speech_frame = vec![0.0f32; VAD_FRAME_SIZE];
        for (i, sample) in speech_frame.iter_mut().enumerate() {
            *sample = (i as f32 * 200.0 * 2.0 * std::f32::consts::PI / 16000.0).sin() * 0.5;
        }

        // Trigger speech
        let dec = vad.process_frame(&speech_frame);
        assert!(dec.is_speech);

        // Feed 4 frames of silence (less than 5-frame hangover)
        let silence = vec![0.0f32; VAD_FRAME_SIZE];
        for _ in 0..4 {
            let s_dec = vad.process_frame(&silence);
            assert!(s_dec.is_speech, "Speech must remain active during hangover");
        }

        // 5th silence frame: Hangover reached, transitions to inactive
        let final_dec = vad.process_frame(&silence);
        assert!(!final_dec.is_speech);
        assert!(final_dec.state_changed);
    }
}
