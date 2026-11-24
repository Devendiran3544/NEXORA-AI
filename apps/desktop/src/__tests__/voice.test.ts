import { describe, it, expect, beforeEach } from 'vitest';
import { IpcClient } from '../services/ipcClient';
import { useAppStore } from '../store/useAppStore';

describe('Voice & Audio Foundation Tests (Phase 3.2)', () => {
  beforeEach(() => {
    // Reset store state
    useAppStore.setState({
      voiceStatus: null,
      voiceDevices: [],
      isVoiceActive: false,
      audioLevelDbfs: -100.0,
      isSpeechDetected: false,
      rnnoiseEnabled: true,
      vadSensitivity: 0.5,
    });
  });

  it('lists audio input devices with hardware attributes', async () => {
    const devices = await IpcClient.listVoiceDevices();
    expect(Array.isArray(devices)).toBe(true);
    expect(devices.length).toBeGreaterThan(0);
    expect(devices[0].name).toBeDefined();
    expect(devices[0].channels).toBeGreaterThan(0);
    expect(devices[0].sample_rate).toBeGreaterThan(0);
  });

  it('starts voice capture and transitions to listening state', async () => {
    const status = await IpcClient.startVoiceCapture();
    expect(status).toBeDefined();
    expect(status.state).toBe('listening');
    expect(status.rnnoise_enabled).toBe(true);
    expect(status.device_name).toBeDefined();
  });

  it('updates RNNoise and VAD configuration parameters', async () => {
    const updated = await IpcClient.updateVoiceConfig(false, 0.75);
    expect(updated.rnnoise_enabled).toBe(false);
    expect(updated.vad_sensitivity).toBe(0.75);
    expect(updated.sample_rate).toBe(16000);
    expect(updated.channels).toBe(1);
  });

  it('stops voice capture and transitions to idle state', async () => {
    const status = await IpcClient.stopVoiceCapture();
    expect(status).toBeDefined();
    expect(status.state).toBe('idle');
    expect(status.is_speech_active).toBe(false);
  });

  it('mutates Zustand store on voice telemetry events', () => {
    const store = useAppStore.getState();
    expect(store.isVoiceActive).toBe(false);

    // Simulate incoming speech detected telemetry event
    store.handleVoiceTelemetry({
      state: 'speech_detected',
      is_speech: true,
      audio_level_dbfs: -24.5,
      speech_probability: 0.92,
      state_changed: true,
    });

    const updated = useAppStore.getState();
    expect(updated.isVoiceActive).toBe(true);
    expect(updated.isSpeechDetected).toBe(true);
    expect(updated.audioLevelDbfs).toBeCloseTo(-24.5, 1);

    // Simulate speech silence hangover transition back to listening
    updated.handleVoiceTelemetry({
      state: 'listening',
      is_speech: false,
      audio_level_dbfs: -55.0,
      speech_probability: 0.05,
      state_changed: true,
    });

    const silenceState = useAppStore.getState();
    expect(silenceState.isVoiceActive).toBe(true);
    expect(silenceState.isSpeechDetected).toBe(false);
    expect(silenceState.audioLevelDbfs).toBeCloseTo(-55.0, 1);
  });

  it('updates store settings via updateVoiceSettings action', async () => {
    await useAppStore.getState().updateVoiceSettings(false, 0.8);
    const state = useAppStore.getState();
    expect(state.rnnoiseEnabled).toBe(false);
    expect(state.vadSensitivity).toBe(0.8);
  });
});
