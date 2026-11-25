use crate::error::{VoiceError, VoiceResult};
use crate::format::{downmix_to_mono, i16_to_f32, AudioResampler};
use async_trait::async_trait;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn};
use zeroize::Zeroize;

/// Maximum PCM buffer size allowed for playback (~180s at 48kHz mono ~= 34 MB f32).
pub const MAX_PLAYBACK_FRAMES: usize = 48_000 * 180;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDeviceInfo {
    pub name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub is_available: bool,
}

#[derive(Debug)]
pub struct PlaybackControl {
    stopped: AtomicBool,
    paused: AtomicBool,
    frames_played: AtomicUsize,
    total_frames: AtomicUsize,
}

impl PlaybackControl {
    pub fn new(total_frames: usize) -> Self {
        Self {
            stopped: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            frames_played: AtomicUsize::new(0),
            total_frames: AtomicUsize::new(total_frames),
        }
    }

    pub fn request_stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn request_pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    pub fn request_resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn set_total_frames(&self, total_frames: usize) {
        self.total_frames.store(total_frames, Ordering::SeqCst);
    }

    pub fn set_frames_played(&self, frames: usize) {
        self.frames_played.store(frames, Ordering::SeqCst);
    }

    pub fn progress_pct(&self) -> f32 {
        let total = self.total_frames.load(Ordering::SeqCst);
        if total == 0 {
            return 0.0;
        }
        let played = self.frames_played.load(Ordering::SeqCst).min(total);
        ((played as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    }
}

/// Zeroizing wrapper for mono playback samples shared immutably with the real-time audio callback.
struct ZeroizingPlaybackBuffer(Vec<f32>);

impl Drop for ZeroizingPlaybackBuffer {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[async_trait]
pub trait TtsPlaybackSink: Send + Sync {
    async fn probe_output_device(&self) -> AudioOutputDeviceInfo;

    async fn play_pcm_i16(
        &self,
        samples: &[i16],
        sample_rate: u32,
        channels: u16,
        volume: u16,
        control: Arc<PlaybackControl>,
    ) -> VoiceResult<()>;
}

/// Converts source PCM i16 audio (any channel count/rate) into target-rate mono f32 frames scaled by volume (0..=100).
pub fn prepare_mono_playback_samples(
    samples: &[i16],
    source_rate: u32,
    source_channels: u16,
    target_rate: u32,
    volume: u16,
) -> VoiceResult<Vec<f32>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    if source_rate == 0 || target_rate == 0 || source_channels == 0 {
        return Err(VoiceError::UnsupportedFormat {
            sample_rate: source_rate,
            channels: source_channels,
        });
    }

    let gain = (volume.min(100) as f32) / 100.0;
    let mut float_samples = i16_to_f32(samples);
    let mut mono = if source_channels > 1 {
        let m = downmix_to_mono(&float_samples, source_channels);
        float_samples.zeroize();
        m
    } else {
        float_samples
    };

    for sample in &mut mono {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }

    let mut resampled = if source_rate != target_rate {
        let mut resampler = AudioResampler::new(source_rate, target_rate);
        let out = resampler.process(&mono);
        mono.zeroize();
        out
    } else {
        mono
    };

    if resampled.len() > MAX_PLAYBACK_FRAMES {
        resampled.zeroize();
        return Err(VoiceError::BufferOverflow {
            max_samples: MAX_PLAYBACK_FRAMES,
        });
    }

    Ok(resampled)
}

#[derive(Debug, Default)]
pub struct CpalPlaybackSink;

impl CpalPlaybackSink {
    pub fn new() -> Self {
        Self
    }

    fn inspect_default_output() -> AudioOutputDeviceInfo {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return AudioOutputDeviceInfo {
                name: "No audio output device".to_string(),
                sample_rate: 0,
                channels: 0,
                is_available: false,
            };
        };

        let name = device
            .name()
            .unwrap_or_else(|_| "Default Output Device".to_string());
        match device.default_output_config() {
            Ok(cfg) => AudioOutputDeviceInfo {
                name,
                sample_rate: cfg.sample_rate().0,
                channels: cfg.channels(),
                is_available: true,
            },
            Err(_) => AudioOutputDeviceInfo {
                name,
                sample_rate: 0,
                channels: 0,
                is_available: false,
            },
        }
    }
}

#[async_trait]
impl TtsPlaybackSink for CpalPlaybackSink {
    async fn probe_output_device(&self) -> AudioOutputDeviceInfo {
        tokio::task::spawn_blocking(Self::inspect_default_output)
            .await
            .unwrap_or_else(|_| AudioOutputDeviceInfo {
                name: "Audio device probe failed".to_string(),
                sample_rate: 0,
                channels: 0,
                is_available: false,
            })
    }

    async fn play_pcm_i16(
        &self,
        samples: &[i16],
        sample_rate: u32,
        channels: u16,
        volume: u16,
        control: Arc<PlaybackControl>,
    ) -> VoiceResult<()> {
        if samples.is_empty() || control.is_stopped() {
            return if control.is_stopped() {
                Err(VoiceError::TtsCancelled)
            } else {
                Ok(())
            };
        }

        let owned_samples = samples.to_vec();
        let join = tokio::task::spawn_blocking(move || -> VoiceResult<()> {
            play_blocking_cpal(owned_samples, sample_rate, channels, volume, control)
        });

        join.await.map_err(|e| {
            VoiceError::TtsEngineError(format!("Playback worker thread panicked: {}", e))
        })?
    }
}

fn play_blocking_cpal(
    mut raw_samples: Vec<i16>,
    source_rate: u32,
    source_channels: u16,
    volume: u16,
    control: Arc<PlaybackControl>,
) -> VoiceResult<()> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| {
        raw_samples.zeroize();
        VoiceError::TtsAudioOutputUnavailable(
            "No active Windows audio output device found.".to_string(),
        )
    })?;

    let supported_cfg = device.default_output_config().map_err(|e| {
        raw_samples.zeroize();
        VoiceError::TtsAudioOutputUnavailable(format!(
            "Failed to query default audio output configuration: {}",
            e
        ))
    })?;

    let target_rate = supported_cfg.sample_rate().0;
    let target_channels = supported_cfg.channels().max(1);
    let sample_format = supported_cfg.sample_format();

    let prepared = prepare_mono_playback_samples(
        &raw_samples,
        source_rate,
        source_channels,
        target_rate,
        volume,
    );
    raw_samples.zeroize();

    let mono_samples = prepared?;
    let total_frames = mono_samples.len();
    if total_frames == 0 {
        return Ok(());
    }
    control.set_total_frames(total_frames);
    control.set_frames_played(0);

    let buffer = Arc::new(ZeroizingPlaybackBuffer(mono_samples));
    let finished = Arc::new(AtomicBool::new(false));
    let stream_error_flag = Arc::new(AtomicBool::new(false));
    let (err_tx, err_rx) = crossbeam_channel::bounded::<String>(2);

    let stream_config: cpal::StreamConfig = supported_cfg.into();

    let control_cb = control.clone();
    let finished_cb = finished.clone();
    let buffer_cb = buffer.clone();
    let err_flag_cb = stream_error_flag.clone();
    let err_fn = move |err: cpal::StreamError| {
        error!("CPAL TTS playback stream error: {}", err);
        err_flag_cb.store(true, Ordering::SeqCst);
        let _ = err_tx.try_send(err.to_string());
    };

    let ch = target_channels as usize;
    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| {
                if control_cb.is_stopped() {
                    data.fill(0.0);
                    finished_cb.store(true, Ordering::SeqCst);
                    return;
                }
                if control_cb.is_paused() {
                    data.fill(0.0);
                    return;
                }
                let src = &buffer_cb.0;
                let mut pos = control_cb.frames_played.load(Ordering::Relaxed);
                for frame in data.chunks_mut(ch) {
                    let s = if pos < src.len() {
                        let v = src[pos];
                        pos += 1;
                        v
                    } else {
                        finished_cb.store(true, Ordering::SeqCst);
                        0.0
                    };
                    frame.fill(s);
                }
                control_cb.frames_played.store(pos, Ordering::Relaxed);
                if pos >= src.len() {
                    finished_cb.store(true, Ordering::SeqCst);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [i16], _| {
                if control_cb.is_stopped() {
                    data.fill(0);
                    finished_cb.store(true, Ordering::SeqCst);
                    return;
                }
                if control_cb.is_paused() {
                    data.fill(0);
                    return;
                }
                let src = &buffer_cb.0;
                let mut pos = control_cb.frames_played.load(Ordering::Relaxed);
                for frame in data.chunks_mut(ch) {
                    let s = if pos < src.len() {
                        let v = src[pos];
                        pos += 1;
                        (v.clamp(-1.0, 1.0) * 32767.0) as i16
                    } else {
                        finished_cb.store(true, Ordering::SeqCst);
                        0
                    };
                    frame.fill(s);
                }
                control_cb.frames_played.store(pos, Ordering::Relaxed);
                if pos >= src.len() {
                    finished_cb.store(true, Ordering::SeqCst);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [u16], _| {
                if control_cb.is_stopped() {
                    data.fill(32768);
                    finished_cb.store(true, Ordering::SeqCst);
                    return;
                }
                if control_cb.is_paused() {
                    data.fill(32768);
                    return;
                }
                let src = &buffer_cb.0;
                let mut pos = control_cb.frames_played.load(Ordering::Relaxed);
                for frame in data.chunks_mut(ch) {
                    let s = if pos < src.len() {
                        let v = src[pos];
                        pos += 1;
                        ((v.clamp(-1.0, 1.0) + 1.0) * 32767.5) as u16
                    } else {
                        finished_cb.store(true, Ordering::SeqCst);
                        32768
                    };
                    frame.fill(s);
                }
                control_cb.frames_played.store(pos, Ordering::Relaxed);
                if pos >= src.len() {
                    finished_cb.store(true, Ordering::SeqCst);
                }
            },
            err_fn,
            None,
        ),
        _other => {
            return Err(VoiceError::UnsupportedFormat {
                sample_rate: target_rate,
                channels: target_channels,
            });
        }
    }
    .map_err(|e| {
        VoiceError::TtsAudioOutputUnavailable(format!("Failed to build audio output stream: {}", e))
    })?;

    stream.play().map_err(|e| {
        VoiceError::TtsAudioOutputUnavailable(format!("Failed to start audio output stream: {}", e))
    })?;

    info!(
        "Started CPAL TTS output playback: {} frames @ {}Hz ({} ch)",
        total_frames, target_rate, target_channels
    );

    let mut was_paused = false;
    loop {
        if control.is_stopped() {
            drop(stream);
            return Err(VoiceError::TtsCancelled);
        }

        if stream_error_flag.load(Ordering::SeqCst) {
            let msg = err_rx
                .try_recv()
                .unwrap_or_else(|_| "Unknown audio output stream error".to_string());
            drop(stream);
            return Err(VoiceError::TtsAudioOutputUnavailable(msg));
        }

        let paused_now = control.is_paused();
        if paused_now != was_paused {
            was_paused = paused_now;
            if paused_now {
                if let Err(e) = stream.pause() {
                    warn!("CPAL stream pause returned warning (falling back to silent cursor hold): {}", e);
                }
            } else if let Err(e) = stream.play() {
                warn!("CPAL stream resume returned error: {}", e);
            }
        }

        if finished.load(Ordering::SeqCst) && !paused_now {
            // Brief tail drain (~75ms) so final buffered WASAPI output samples play out cleanly,
            // while remaining responsive to immediate Stop requests.
            for _ in 0..5 {
                if control.is_stopped() {
                    drop(stream);
                    return Err(VoiceError::TtsCancelled);
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            break;
        }

        std::thread::sleep(Duration::from_millis(15));
    }

    drop(stream);
    Ok(())
}

#[cfg(test)]
pub struct MockPlaybackSink {
    pub available: bool,
    pub device_name: String,
    pub step_duration: Duration,
    pub total_played_utterances: AtomicUsize,
}

#[cfg(test)]
impl MockPlaybackSink {
    pub fn available(step_duration: Duration) -> Self {
        Self {
            available: true,
            device_name: "Mock Output Speaker".to_string(),
            step_duration,
            total_played_utterances: AtomicUsize::new(0),
        }
    }

    pub fn unavailable() -> Self {
        Self {
            available: false,
            device_name: "Unavailable Device".to_string(),
            step_duration: Duration::from_millis(5),
            total_played_utterances: AtomicUsize::new(0),
        }
    }
}

#[cfg(test)]
#[async_trait]
impl TtsPlaybackSink for MockPlaybackSink {
    async fn probe_output_device(&self) -> AudioOutputDeviceInfo {
        AudioOutputDeviceInfo {
            name: self.device_name.clone(),
            sample_rate: if self.available { 48000 } else { 0 },
            channels: if self.available { 2 } else { 0 },
            is_available: self.available,
        }
    }

    async fn play_pcm_i16(
        &self,
        samples: &[i16],
        _sample_rate: u32,
        _channels: u16,
        _volume: u16,
        control: Arc<PlaybackControl>,
    ) -> VoiceResult<()> {
        if !self.available {
            return Err(VoiceError::TtsAudioOutputUnavailable(
                "Mock audio output device is unavailable".to_string(),
            ));
        }
        if samples.is_empty() {
            return Ok(());
        }

        let chunks = 10usize;
        control.set_total_frames(chunks);
        let mut played = 0usize;
        while played < chunks {
            if control.is_stopped() {
                return Err(VoiceError::TtsCancelled);
            }
            if control.is_paused() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            tokio::time::sleep(self.step_duration).await;
            played += 1;
            control.set_frames_played(played);
        }

        self.total_played_utterances.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prepare_mono_playback_samples_resamples_and_scales() {
        // 0.1s sine/constant tone @ 22050Hz -> ~48000Hz mono
        let input = vec![16384i16; 2205];
        let out = prepare_mono_playback_samples(&input, 22050, 1, 48000, 50).unwrap();
        assert!(out.len() > 4700 && out.len() < 4900);
        // 16384 / 32767 ~= 0.5, scaled by 0.5 volume -> ~0.25
        let avg = out.iter().sum::<f32>() / out.len() as f32;
        assert!((avg - 0.25).abs() < 0.05);
    }

    #[test]
    fn test_prepare_mono_playback_samples_downmixes_stereo() {
        // 4 frames stereo: L=+16384, R=-16384 -> mono ~0.0
        let input = vec![16384i16, -16384i16, 16384i16, -16384i16];
        let out = prepare_mono_playback_samples(&input, 22050, 2, 22050, 100).unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0].abs() < 0.001);
        assert!(out[1].abs() < 0.001);
    }

    #[test]
    fn test_prepare_mono_playback_samples_rejects_oversized_buffer() {
        // > 180s when upsampled or directly at 48kHz
        let huge = vec![100i16; MAX_PLAYBACK_FRAMES + 100];
        let err = prepare_mono_playback_samples(&huge, 48000, 1, 48000, 100).unwrap_err();
        assert!(matches!(err, VoiceError::BufferOverflow { .. }));
    }

    #[tokio::test]
    async fn test_mock_playback_pause_resume_and_cancel() {
        let sink = MockPlaybackSink::available(Duration::from_millis(12));
        let control = Arc::new(PlaybackControl::new(10));
        let samples = vec![1000i16; 2205];

        let ctrl_clone = control.clone();
        let handle =
            tokio::spawn(
                async move { sink.play_pcm_i16(&samples, 22050, 1, 100, ctrl_clone).await },
            );

        tokio::time::sleep(Duration::from_millis(25)).await;
        control.request_pause();
        tokio::time::sleep(Duration::from_millis(20)).await;
        let pct_paused = control.progress_pct();
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert_eq!(control.progress_pct(), pct_paused);

        control.request_resume();
        tokio::time::sleep(Duration::from_millis(25)).await;
        control.request_stop();

        let res = handle.await.unwrap();
        assert_eq!(res, Err(VoiceError::TtsCancelled));
    }

    #[tokio::test]
    async fn test_mock_playback_unavailable_device_returns_error() {
        let sink = MockPlaybackSink::unavailable();
        let control = Arc::new(PlaybackControl::new(10));
        let res = sink
            .play_pcm_i16(&[1000i16; 100], 22050, 1, 100, control)
            .await;
        assert!(matches!(res, Err(VoiceError::TtsAudioOutputUnavailable(_))));
    }
}
