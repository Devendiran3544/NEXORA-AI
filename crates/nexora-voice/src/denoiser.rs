use nnnoiseless::DenoiseState;
use tracing::debug;

pub const RNNOISE_FRAME_SIZE: usize = DenoiseState::FRAME_SIZE; // 480 samples

/// Audio noise suppression engine powered by the RNNoise recurrent neural network model.
/// Operates on 480-sample frames (10ms at 48kHz).
pub struct AudioDenoiser {
    state: Option<Box<DenoiseState<'static>>>,
    enabled: bool,
    buffer: Vec<f32>,
}

impl AudioDenoiser {
    pub fn new(enabled: bool) -> Self {
        let state = if enabled {
            Some(DenoiseState::new())
        } else {
            None
        };

        Self {
            state,
            enabled,
            buffer: Vec::with_capacity(RNNOISE_FRAME_SIZE * 2),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if enabled {
            self.state = Some(DenoiseState::new());
            debug!("RNNoise noise suppression enabled");
        } else {
            self.state = None;
            self.buffer.clear();
            debug!("RNNoise noise suppression disabled");
        }
    }

    /// Processes an input slice of mono samples through RNNoise.
    /// If disabled or if not enough samples for a 480-sample frame, samples are buffered or passed through.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if !self.enabled || self.state.is_none() {
            return input.to_vec();
        }

        let denoiser = self.state.as_mut().unwrap();
        self.buffer.extend_from_slice(input);

        let mut output = Vec::with_capacity(input.len());
        let mut out_frame = [0.0f32; RNNOISE_FRAME_SIZE];

        while self.buffer.len() >= RNNOISE_FRAME_SIZE {
            let in_frame = &self.buffer[..RNNOISE_FRAME_SIZE];
            // nnnoiseless expects samples scaled to [-32768, 32767] or standard float
            // Process frame in-place through RNN
            denoiser.process_frame(&mut out_frame, in_frame);
            output.extend_from_slice(&out_frame);
            self.buffer.drain(..RNNOISE_FRAME_SIZE);
        }

        output
    }

    pub fn flush(&mut self) -> Vec<f32> {
        if !self.enabled || self.buffer.is_empty() {
            let rem = self.buffer.clone();
            self.buffer.clear();
            return rem;
        }

        // Pad remaining samples to RNNOISE_FRAME_SIZE
        let rem_len = self.buffer.len();
        let mut padded = vec![0.0f32; RNNOISE_FRAME_SIZE];
        padded[..rem_len].copy_from_slice(&self.buffer);
        self.buffer.clear();

        if let Some(ref mut denoiser) = self.state {
            let mut out_frame = [0.0f32; RNNOISE_FRAME_SIZE];
            denoiser.process_frame(&mut out_frame, &padded);
            out_frame[..rem_len].to_vec()
        } else {
            padded[..rem_len].to_vec()
        }
    }

    pub fn reset(&mut self) {
        if self.enabled {
            self.state = Some(DenoiseState::new());
        }
        self.buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_denoiser_passthrough_when_disabled() {
        let mut denoiser = AudioDenoiser::new(false);
        let input = vec![0.1, 0.2, -0.3, 0.4];
        let output = denoiser.process(&input);
        assert_eq!(input, output);
    }

    #[test]
    fn test_denoiser_processing_frame_size() {
        let mut denoiser = AudioDenoiser::new(true);
        // Feed 1 full frame (480 samples)
        let input = vec![0.05f32; RNNOISE_FRAME_SIZE];
        let output = denoiser.process(&input);
        assert_eq!(output.len(), RNNOISE_FRAME_SIZE);

        // All output samples must be finite numbers
        for s in output {
            assert!(s.is_finite());
        }
    }

    #[test]
    fn test_denoiser_toggle_lifecycle() {
        let mut denoiser = AudioDenoiser::new(false);
        assert!(!denoiser.is_enabled());

        denoiser.set_enabled(true);
        assert!(denoiser.is_enabled());

        let input = vec![0.05f32; RNNOISE_FRAME_SIZE];
        let output = denoiser.process(&input);
        assert_eq!(output.len(), RNNOISE_FRAME_SIZE);

        denoiser.set_enabled(false);
        assert!(!denoiser.is_enabled());
        let passthrough = denoiser.process(&input);
        assert_eq!(passthrough, input);
    }
}
