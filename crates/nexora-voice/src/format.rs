use serde::{Deserialize, Serialize};

pub const CANONICAL_SAMPLE_RATE: u32 = 16_000;
pub const CANONICAL_CHANNELS: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSpec {
    pub sample_rate: u32,
    pub channels: u16,
}

impl Default for AudioSpec {
    fn default() -> Self {
        Self {
            sample_rate: CANONICAL_SAMPLE_RATE,
            channels: CANONICAL_CHANNELS,
        }
    }
}

/// Downmixes multi-channel interleaved audio into a single mono channel.
/// For stereo: `(Left + Right) * 0.5`.
/// For N channels: averages all channels per frame.
pub fn downmix_to_mono(interleaved_samples: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return interleaved_samples.to_vec();
    }

    let ch = channels as usize;
    let frame_count = interleaved_samples.len() / ch;
    let mut mono = Vec::with_capacity(frame_count);

    for frame_idx in 0..frame_count {
        let base = frame_idx * ch;
        let mut sum = 0.0f32;
        for c in 0..ch {
            sum += interleaved_samples[base + c];
        }
        mono.push(sum / (ch as f32));
    }

    mono
}

/// Converts normalized f32 audio samples [-1.0, 1.0] to 16-bit signed integer PCM.
pub fn f32_to_i16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|&s| {
            let clamped = s.clamp(-1.0, 1.0);
            if clamped >= 0.0 {
                (clamped * 32767.0) as i16
            } else {
                (clamped * 32768.0) as i16
            }
        })
        .collect()
}

/// Converts 16-bit signed integer PCM samples to normalized f32 [-1.0, 1.0].
pub fn i16_to_f32(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|&s| {
            if s >= 0 {
                (s as f32) / 32767.0
            } else {
                (s as f32) / 32768.0
            }
        })
        .collect()
}

/// Computes the Root Mean Square (RMS) in dBFS (decibels relative to full scale) of an audio buffer.
pub fn calculate_rms_dbfs(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -100.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    let rms = (sum_sq / samples.len() as f32).sqrt();
    if rms < 1e-5 {
        -100.0
    } else {
        (20.0 * rms.log10()).clamp(-100.0, 0.0)
    }
}

/// Streaming audio resampler supporting arbitrary input sample rates to canonical 16,000 Hz.
/// Features exact 3:1 anti-aliasing decimation for 48,000 Hz (standard Windows WASAPI).
pub struct AudioResampler {
    source_rate: u32,
    target_rate: u32,
    ratio: f64,
    fractional_pos: f64,
    last_sample: f32,
}

impl AudioResampler {
    pub fn new(source_rate: u32, target_rate: u32) -> Self {
        Self {
            source_rate,
            target_rate,
            ratio: source_rate as f64 / target_rate as f64,
            fractional_pos: 0.0,
            last_sample: 0.0,
        }
    }

    /// Resamples an input slice of mono f32 samples to the target sample rate.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }

        // Direct identity passthrough if sample rates match
        if self.source_rate == self.target_rate {
            return input.to_vec();
        }

        // Fast-path optimized 3:1 decimation for 48,000 Hz -> 16,000 Hz
        if self.source_rate == 48_000 && self.target_rate == 16_000 {
            let out_len = input.len() / 3;
            let mut out = Vec::with_capacity(out_len);
            for i in 0..out_len {
                let idx = i * 3;
                // 3-point moving average anti-aliasing decimation filter
                let s0 = input[idx];
                let s1 = input[idx + 1];
                let s2 = input[idx + 2];
                let smoothed = (s0 * 0.25) + (s1 * 0.50) + (s2 * 0.25);
                out.push(smoothed);
            }
            return out;
        }

        // High-accuracy fractional linear interpolation resampler
        let estimated_out_len = ((input.len() as f64) / self.ratio).ceil() as usize + 2;
        let mut out = Vec::with_capacity(estimated_out_len);

        while self.fractional_pos < input.len() as f64 {
            let idx = self.fractional_pos.floor() as usize;
            let frac = (self.fractional_pos - idx as f64) as f32;

            let s1 = input[idx];
            let s2 = if idx + 1 < input.len() {
                input[idx + 1]
            } else {
                s1
            };

            let interpolated = s1 + frac * (s2 - s1);
            out.push(interpolated);

            self.fractional_pos += self.ratio;
        }

        // Retain fractional position for seamless streaming continuity across chunks
        self.fractional_pos -= input.len() as f64;
        self.last_sample = *input.last().unwrap_or(&0.0);

        out
    }

    pub fn reset(&mut self) {
        self.fractional_pos = 0.0;
        self.last_sample = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stereo_to_mono_downmixing() {
        let stereo = vec![0.5, 0.5, -0.2, 0.2, 0.8, -0.4];
        let mono = downmix_to_mono(&stereo, 2);
        assert_eq!(mono.len(), 3);
        assert!((mono[0] - 0.5).abs() < 1e-6);
        assert!((mono[1] - 0.0).abs() < 1e-6);
        assert!((mono[2] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn test_f32_i16_roundtrip_precision() {
        let f_in = vec![-1.0, -0.5, 0.0, 0.5, 1.0];
        let i_pcm = f32_to_i16(&f_in);
        let f_out = i16_to_f32(&i_pcm);

        for (a, b) in f_in.iter().zip(f_out.iter()) {
            assert!((a - b).abs() < 0.001);
        }
    }

    #[test]
    fn test_48khz_to_16khz_decimation() {
        let mut resampler = AudioResampler::new(48_000, 16_000);
        let input_48k = vec![1.0; 480]; // 10ms of audio
        let output_16k = resampler.process(&input_48k);
        assert_eq!(output_16k.len(), 160);
        for s in output_16k {
            assert!((s - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn test_44100hz_to_16000hz_resampling() {
        let mut resampler = AudioResampler::new(44_100, 16_000);
        let input_44k = vec![0.5; 4410]; // 100ms of audio
        let output_16k = resampler.process(&input_44k);
        // Expect ~1600 samples
        assert!((output_16k.len() as i32 - 1600).abs() <= 5);
        for s in output_16k {
            assert!((s - 0.5).abs() < 0.01);
        }
    }

    #[test]
    fn test_rms_dbfs_calculation() {
        let silence = vec![0.0; 160];
        assert_eq!(calculate_rms_dbfs(&silence), -100.0);

        let full_scale = vec![1.0; 160];
        let dbfs = calculate_rms_dbfs(&full_scale);
        assert!((dbfs - 0.0).abs() < 0.1);
    }
}
