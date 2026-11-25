use crate::error::{VoiceError, VoiceResult};
use crate::format::{downmix_to_mono, i16_to_f32, AudioResampler};
use async_trait::async_trait;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackReferenceSnapshot {
    pub is_playing: bool,
    pub rms_dbfs: f32,
    pub ms_since_last_active: u64,
}

impl Default for PlaybackReferenceSnapshot {
    fn default() -> Self {
        Self {
            is_playing: false,
            rms_dbfs: -100.0,
            ms_since_last_active: u64::MAX,
        }
    }
}

/// Lock-free atomic shared state exposing active TTS playback status and real-time output
/// RMS envelope to the microphone monitoring / barge-in pipeline.
#[derive(Debug)]
pub struct PlaybackReferenceState {
    epoch: Instant,
    is_playing: AtomicBool,
    rms_dbfs_x10: AtomicI32,
    last_active_ms: AtomicU64,
}

impl PlaybackReferenceState {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            is_playing: AtomicBool::new(false),
            rms_dbfs_x10: AtomicI32::new(-1000),
            last_active_ms: AtomicU64::new(0),
        }
    }

    pub fn mark_active(&self, rms_dbfs: f32) {
        let now_ms = (self.epoch.elapsed().as_millis() as u64).max(1);
        let scaled = (rms_dbfs.clamp(-100.0, 0.0) * 10.0) as i32;
        self.rms_dbfs_x10.store(scaled, Ordering::Relaxed);
        self.last_active_ms.store(now_ms, Ordering::Relaxed);
        self.is_playing.store(true, Ordering::SeqCst);
    }

    pub fn mark_inactive(&self) {
        if self.is_playing.swap(false, Ordering::SeqCst) {
            let now_ms = (self.epoch.elapsed().as_millis() as u64).max(1);
            self.last_active_ms.store(now_ms, Ordering::Relaxed);
        }
        self.rms_dbfs_x10.store(-1000, Ordering::Relaxed);
    }

    /// Resets activity and last-active timestamp immediately (e.g., on confirmed human interruption)
    /// so post-playback echo-tail gating does not discard ongoing user barge-in words.
    pub fn clear_for_interruption(&self) {
        self.is_playing.store(false, Ordering::SeqCst);
        self.rms_dbfs_x10.store(-1000, Ordering::Relaxed);
        self.last_active_ms.store(0, Ordering::SeqCst);
    }

    pub fn snapshot(&self) -> PlaybackReferenceSnapshot {
        let is_playing = self.is_playing.load(Ordering::SeqCst);
        let rms_dbfs = self.rms_dbfs_x10.load(Ordering::Relaxed) as f32 / 10.0;
        let last_ms = self.last_active_ms.load(Ordering::Relaxed);
        let ms_since_last_active = if is_playing {
            0
        } else if last_ms == 0 {
            u64::MAX
        } else {
            let now_ms = (self.epoch.elapsed().as_millis() as u64).max(1);
            now_ms.saturating_sub(last_ms)
        };
        PlaybackReferenceSnapshot {
            is_playing,
            rms_dbfs,
            ms_since_last_active,
        }
    }
}

impl Default for PlaybackReferenceState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub struct PlaybackControl {
    stopped: AtomicBool,
    paused: AtomicBool,
    frames_played: AtomicUsize,
    total_frames: AtomicUsize,
    reference: Option<Arc<PlaybackReferenceState>>,
}

impl PlaybackControl {
    pub fn new(total_frames: usize) -> Self {
        Self {
            stopped: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            frames_played: AtomicUsize::new(0),
            total_frames: AtomicUsize::new(total_frames),
            reference: None,
        }
    }

    pub fn with_reference(total_frames: usize, reference: Arc<PlaybackReferenceState>) -> Self {
        Self {
            stopped: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            frames_played: AtomicUsize::new(0),
            total_frames: AtomicUsize::new(total_frames),
            reference: Some(reference),
        }
    }

    pub fn request_stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(ref r) = self.reference {
            r.mark_inactive();
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn request_pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
        if let Some(ref r) = self.reference {
            r.mark_inactive();
        }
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

    pub fn record_reference_rms(&self, rms_dbfs: f32) {
        if let Some(ref r) = self.reference {
            if !self.is_stopped() && !self.is_paused() {
                r.mark_active(rms_dbfs);
            }
        }
    }

    pub fn mark_reference_inactive(&self) {
        if let Some(ref r) = self.reference {
            r.mark_inactive();
        }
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
    raw_samples: Vec<i16>,
    source_rate: u32,
    source_channels: u16,
    volume: u16,
    control: Arc<PlaybackControl>,
) -> VoiceResult<()> {
    let (done_tx, done_rx) = crossbeam_channel::bounded::<VoiceResult<()>>(1);
    let handle = std::thread::Builder::new()
        .name("nexora-cpal-play".to_string())
        .spawn(move || {
            play_cpal_owned_thread(
                raw_samples,
                source_rate,
                source_channels,
                volume,
                control,
                &done_tx,
            );
        })
        .map_err(|e| {
            VoiceError::TtsAudioOutputUnavailable(format!(
                "Failed spawning CPAL playback worker thread: {}",
                e
            ))
        })?;

    match done_rx.recv() {
        Ok(res) => res,
        Err(_) => {
            let _ = handle.join();
            Err(VoiceError::TtsAudioOutputUnavailable(
                "CPAL playback worker terminated unexpectedly.".to_string(),
            ))
        }
    }
}

fn play_cpal_owned_thread(
    mut raw_samples: Vec<i16>,
    source_rate: u32,
    source_channels: u16,
    volume: u16,
    control: Arc<PlaybackControl>,
    done_tx: &crossbeam_channel::Sender<VoiceResult<()>>,
) {
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        raw_samples.zeroize();
        let _ = done_tx.send(Err(VoiceError::TtsAudioOutputUnavailable(
            "No active Windows audio output device found.".to_string(),
        )));
        return;
    };

    let supported_cfg = match device.default_output_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            raw_samples.zeroize();
            let _ = done_tx.send(Err(VoiceError::TtsAudioOutputUnavailable(format!(
                "Failed to query default audio output configuration: {}",
                e
            ))));
            return;
        }
    };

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

    let mono_samples = match prepared {
        Ok(s) => s,
        Err(e) => {
            let _ = done_tx.send(Err(e));
            return;
        }
    };
    let total_frames = mono_samples.len();
    if total_frames == 0 {
        let _ = done_tx.send(Ok(()));
        return;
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
    let stream_res = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| {
                fill_output_buffer(
                    &control_cb,
                    &finished_cb,
                    &buffer_cb.0,
                    ch,
                    data,
                    0.0,
                    |v| v,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [i16], _| {
                fill_output_buffer(&control_cb, &finished_cb, &buffer_cb.0, ch, data, 0, |v| {
                    (v.clamp(-1.0, 1.0) * 32767.0) as i16
                });
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [u16], _| {
                fill_output_buffer(
                    &control_cb,
                    &finished_cb,
                    &buffer_cb.0,
                    ch,
                    data,
                    32768u16,
                    |v| ((v.clamp(-1.0, 1.0) + 1.0) * 32767.5) as u16,
                );
            },
            err_fn,
            None,
        ),
        _other => {
            let _ = done_tx.send(Err(VoiceError::UnsupportedFormat {
                sample_rate: target_rate,
                channels: target_channels,
            }));
            return;
        }
    };

    let stream = match stream_res {
        Ok(s) => s,
        Err(e) => {
            let _ = done_tx.send(Err(VoiceError::TtsAudioOutputUnavailable(format!(
                "Failed to build audio output stream: {}",
                e
            ))));
            return;
        }
    };

    if let Err(e) = stream.play() {
        let _ = done_tx.send(Err(VoiceError::TtsAudioOutputUnavailable(format!(
            "Failed to start audio output stream: {}",
            e
        ))));
        return;
    }

    info!(
        "Started CPAL TTS output playback: {} frames @ {}Hz ({} ch)",
        total_frames, target_rate, target_channels
    );

    let mut was_paused = false;
    loop {
        if control.is_stopped() {
            control.mark_reference_inactive();
            // Fill callback already zeros audio buffers on is_stopped(); notify caller immediately
            // before cold WASAPI pause/teardown COM calls on the owning audio thread.
            let _ = done_tx.send(Err(VoiceError::TtsCancelled));
            let _ = stream.pause();
            drop(stream);
            return;
        }

        if stream_error_flag.load(Ordering::SeqCst) {
            control.mark_reference_inactive();
            let msg = err_rx
                .try_recv()
                .unwrap_or_else(|_| "Unknown audio output stream error".to_string());
            let _ = done_tx.send(Err(VoiceError::TtsAudioOutputUnavailable(msg)));
            drop(stream);
            return;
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
            control.mark_reference_inactive();
            // Brief tail drain (~50ms) so final buffered WASAPI output samples play out cleanly,
            // while remaining responsive (< 5ms) to immediate Stop requests.
            for _ in 0..10 {
                if control.is_stopped() {
                    let _ = done_tx.send(Err(VoiceError::TtsCancelled));
                    let _ = stream.pause();
                    drop(stream);
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(stream);
            let _ = done_tx.send(Ok(()));
            return;
        }

        std::thread::sleep(Duration::from_millis(2));
    }
}

#[inline]
fn fill_output_buffer<T: Copy, F>(
    control_cb: &PlaybackControl,
    finished_cb: &AtomicBool,
    src: &[f32],
    ch: usize,
    data: &mut [T],
    silence: T,
    mut encode: F,
) where
    F: FnMut(f32) -> T,
{
    if control_cb.is_stopped() {
        data.fill(silence);
        control_cb.mark_reference_inactive();
        finished_cb.store(true, Ordering::SeqCst);
        return;
    }
    if control_cb.is_paused() {
        data.fill(silence);
        control_cb.mark_reference_inactive();
        return;
    }

    let mut pos = control_cb.frames_played.load(Ordering::Relaxed);
    let mut sum_sq = 0.0f32;
    let mut active_frames = 0usize;

    for frame in data.chunks_mut(ch) {
        let out_val = if pos < src.len() {
            let v = src[pos];
            pos += 1;
            sum_sq += v * v;
            active_frames += 1;
            encode(v)
        } else {
            finished_cb.store(true, Ordering::SeqCst);
            silence
        };
        frame.fill(out_val);
    }

    control_cb.frames_played.store(pos, Ordering::Relaxed);
    if active_frames > 0 {
        let rms = (sum_sq / active_frames as f32).sqrt();
        let dbfs = if rms < 1e-5 {
            -100.0
        } else {
            (20.0 * rms.log10()).clamp(-100.0, 0.0)
        };
        control_cb.record_reference_rms(dbfs);
    } else {
        control_cb.mark_reference_inactive();
    }
    if pos >= src.len() {
        finished_cb.store(true, Ordering::SeqCst);
    }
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
            control.record_reference_rms(-22.0);
        }

        control.mark_reference_inactive();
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
