use crate::error::{VoiceError, VoiceResult};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, SupportedStreamConfig};
use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::{error, info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

pub struct AudioCaptureStream {
    abort: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

// Safety: The dedicated thread encapsulates the cpal::Stream and WASAPI COM pointers.
// The AudioCaptureStream struct only holds thread control primitives.
unsafe impl Send for AudioCaptureStream {}
unsafe impl Sync for AudioCaptureStream {}

impl AudioCaptureStream {
    pub fn is_running(&self) -> bool {
        !self.abort.load(Ordering::SeqCst)
    }

    pub fn stop(&mut self) {
        self.abort.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AudioCaptureStream {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct AudioDeviceManager;

impl AudioDeviceManager {
    /// Enumerates all available system input devices.
    pub fn list_input_devices() -> Vec<AudioDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_input_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();

        let mut devices = Vec::new();
        if let Ok(input_devices) = host.input_devices() {
            for device in input_devices {
                if let Ok(name) = device.name() {
                    let is_default = !default_name.is_empty() && name == default_name;
                    let (sample_rate, channels) = device
                        .default_input_config()
                        .map(|c| (c.sample_rate().0, c.channels()))
                        .unwrap_or((48000, 2));

                    devices.push(AudioDeviceInfo {
                        id: name.clone(),
                        name: name.clone(),
                        is_default,
                        sample_rate,
                        channels,
                    });
                }
            }
        }
        devices
    }

    /// Selects an input device by name, or falls back to the system default input device.
    pub fn get_input_device(device_name: Option<&str>) -> VoiceResult<Device> {
        let host = cpal::default_host();

        if let Some(target) = device_name {
            if let Ok(mut input_devices) = host.input_devices() {
                if let Some(found) = input_devices.find(|d| {
                    d.name()
                        .map(|n| n.eq_ignore_ascii_case(target))
                        .unwrap_or(false)
                }) {
                    return Ok(found);
                }
            }
            warn!(
                "Requested audio device '{}' not found, attempting fallback to default",
                target
            );
        }

        host.default_input_device().ok_or_else(|| {
            VoiceError::DeviceError("No default audio input device found on the system".to_string())
        })
    }

    /// Initializes and starts a live microphone capture stream on a dedicated thread.
    /// Captured raw interleaved samples are normalized to f32 [-1.0, 1.0] and transmitted
    /// via a lock-free crossbeam channel to the audio worker thread.
    pub fn start_capture_stream(
        device: &Device,
        raw_tx: Sender<Vec<f32>>,
        err_tx: Sender<String>,
    ) -> VoiceResult<(AudioCaptureStream, SupportedStreamConfig)> {
        let config = device.default_input_config().map_err(|e| {
            VoiceError::DeviceError(format!(
                "Failed to query device default input format: {}",
                e
            ))
        })?;

        info!(
            "Initializing WASAPI audio input: SampleRate={}, Channels={}, Format={:?}",
            config.sample_rate().0,
            config.channels(),
            config.sample_format()
        );

        let abort = Arc::new(AtomicBool::new(false));
        let abort_clone = abort.clone();
        let err_tx_clone = err_tx.clone();
        let (init_tx, init_rx) = crossbeam_channel::bounded::<VoiceResult<()>>(1);

        let device_name = device.name().ok();
        let config_clone = config.clone();

        let handle = std::thread::Builder::new()
            .name("nexora-wasapi-capture".to_string())
            .spawn(move || {
                let dev = match AudioDeviceManager::get_input_device(device_name.as_deref()) {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };

                let err_fn = move |err: cpal::StreamError| {
                    error!("Audio input stream error: {}", err);
                    let _ = err_tx_clone.send(err.to_string());
                };

                let stream_res = match config_clone.sample_format() {
                    SampleFormat::F32 => dev.build_input_stream(
                        &config_clone.clone().into(),
                        move |data: &[f32], _: &cpal::InputCallbackInfo| {
                            let _ = raw_tx.send(data.to_vec());
                        },
                        err_fn,
                        None,
                    ),
                    SampleFormat::I16 => dev.build_input_stream(
                        &config_clone.clone().into(),
                        move |data: &[i16], _: &cpal::InputCallbackInfo| {
                            let float_samples: Vec<f32> = data
                                .iter()
                                .map(|&s| {
                                    if s >= 0 {
                                        s as f32 / 32767.0
                                    } else {
                                        s as f32 / 32768.0
                                    }
                                })
                                .collect();
                            let _ = raw_tx.send(float_samples);
                        },
                        err_fn,
                        None,
                    ),
                    SampleFormat::U16 => dev.build_input_stream(
                        &config_clone.clone().into(),
                        move |data: &[u16], _: &cpal::InputCallbackInfo| {
                            let float_samples: Vec<f32> = data
                                .iter()
                                .map(|&s| (s as f32 - 32768.0) / 32768.0)
                                .collect();
                            let _ = raw_tx.send(float_samples);
                        },
                        err_fn,
                        None,
                    ),
                    _other => {
                        let _ = init_tx.send(Err(VoiceError::UnsupportedFormat {
                            sample_rate: config_clone.sample_rate().0,
                            channels: config_clone.channels(),
                        }));
                        return;
                    }
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = init_tx.send(Err(VoiceError::StreamError(e.to_string())));
                        return;
                    }
                };

                if let Err(e) = stream.play() {
                    let _ = init_tx.send(Err(VoiceError::StreamError(e.to_string())));
                    return;
                }

                let _ = init_tx.send(Ok(()));

                while !abort_clone.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }

                info!("WASAPI capture thread exiting cleanly.");
            })
            .map_err(|e| {
                VoiceError::StreamError(format!("Failed to spawn capture thread: {}", e))
            })?;

        match init_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok((
                AudioCaptureStream {
                    abort,
                    handle: Some(handle),
                },
                config,
            )),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(VoiceError::StreamError(
                "Audio stream initialization timed out".to_string(),
            )),
        }
    }
}
