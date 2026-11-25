import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, it, expect, beforeEach, vi } from 'vitest';
import { IpcClient } from '../services/ipcClient';
import { useAppStore } from '../store/useAppStore';
import { HudView } from '../components/HudView';
import { SettingsView } from '../components/SettingsView';

describe('Offline Speech-to-Text (STT) IPC, Store & UI Tests (Phase 3.3)', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useAppStore.setState({
      config: {
        version: '0.1.0',
        uiMode: 'fluent_desktop',
        theme: 'dark',
        telemetryEnabled: true,
        offlineOnlyMode: false,
        activeProviderId: 'local_sidecar',
        maxCpuInferenceThreads: 3,
        memoryCeilingMb: 2048,
        autoUnloadAiMinutes: 5,
      },
      routingMode: 'local_only',
      messages: [],
      isThinking: false,
      isVoiceActive: false,
      isSpeechDetected: false,
      audioLevelDbfs: -100,
      sttStatus: null,
      sttModels: [],
      sttLanguage: 'auto',
      sttDownloadProgress: {},
      lastTranscript: null,
      sttError: null,
    });
  });

  it('lists quantized multilingual STT models with SHA-256 verification metadata', async () => {
    const models = await IpcClient.listSttModels();
    expect(models.length).toBe(3);
    const base = models.find((m) => m.id === 'whisper-base-q5_1');
    expect(base).toBeDefined();
    expect(base?.quantization).toBe('Q5_1');
    expect(base?.sha256.length).toBe(64);
    expect(base?.supported_languages).toContain('en');
    expect(base?.supported_languages).toContain('ta');
  });

  it('handles STT model load, unload, and config language switching lifecycle', async () => {
    const store = useAppStore.getState();
    await store.loadSttModels();
    expect(useAppStore.getState().sttModels.length).toBe(3);

    await store.loadSttModel('whisper-base-q5_1');
    expect(useAppStore.getState().sttStatus?.state).toBe('ready');
    expect(useAppStore.getState().sttStatus?.active_model_id).toBe('whisper-base-q5_1');
    expect(useAppStore.getState().sttStatus?.ram_used_mb).toBeGreaterThan(0);

    await store.updateSttLanguage('tamil');
    expect(useAppStore.getState().sttLanguage).toBe('tamil');

    await store.unloadSttModel();
    expect(useAppStore.getState().sttStatus?.state).toBe('unloaded');
    expect(useAppStore.getState().sttStatus?.active_model_id).toBeNull();
  });

  it('tracks user-initiated download progress and error failures cleanly', async () => {
    const store = useAppStore.getState();
    await store.downloadSttModel('whisper-base-q5_1');
    expect(useAppStore.getState().sttDownloadProgress['whisper-base-q5_1']?.status).toBe('completed');
    expect(useAppStore.getState().sttDownloadProgress['whisper-base-q5_1']?.percent).toBe(100);

    // Simulate failed model load (e.g. missing file or memory headroom rejection)
    vi.spyOn(IpcClient, 'loadSttModel').mockRejectedValueOnce(
      new Error('[STT_LOAD_ERROR] Model file corrupted or incomplete')
    );

    await expect(useAppStore.getState().loadSttModel('whisper-tiny-q5_1')).rejects.toThrow(
      'corrupted'
    );
    expect(useAppStore.getState().sttError).toContain('corrupted');
  });

  it('handles incoming stt-telemetry transcription results without auto-sending AI chat', () => {
    const store = useAppStore.getState();
    store.handleSttTelemetry({
      status: {
        state: 'ready',
        active_model_id: 'whisper-base-q5_1',
        language: 'english',
        threads: 2,
        ram_used_mb: 168.2,
        binary_available: true,
        queue_depth: 0,
        last_error: null,
      },
      result: {
        utterance_id: 'utt-123',
        text: 'Open local analytics summary.',
        language: 'english',
        detected_language_probability: 0.97,
        duration_ms: 2100,
        inference_ms: 420,
        real_time_factor: 0.2,
        model_id: 'whisper-base-q5_1',
        is_local: true,
        is_blank_or_noise: false,
        segments: [],
        timestamp_utc: new Date().toISOString(),
      },
    });

    const state = useAppStore.getState();
    expect(state.lastTranscript?.text).toBe('Open local analytics summary.');
    // Ensure strict Phase 3.3 boundary: no automated AI conversation triggered
    expect(state.messages.length).toBe(0);
    expect(state.isThinking).toBe(false);
  });

  it('renders HUD view with STT status indicator, privacy isolation, and language selector', () => {
    const html = renderToStaticMarkup(React.createElement(HudView));
    expect(html).toContain('STT: UNLOADED');
    expect(html).toContain('LOCAL AUDIO ISOLATION');
    expect(html).toContain('aria-label="STT Language"');
    expect(html).toContain('>AUTO</option>');
    expect(html).toContain('>EN</option>');
    expect(html).toContain('>TA</option>');
    expect(html).toContain('MIC');
  });

  it('tracks STT errors and clears transcript cleanly in Zustand store', () => {
    const store = useAppStore.getState();
    store.handleSttTelemetry({
      status: {
        state: 'error',
        active_model_id: null,
        language: 'tamil',
        threads: 2,
        ram_used_mb: 0,
        binary_available: true,
        queue_depth: 0,
        last_error: 'whisper.cpp runtime binary missing',
      },
      result: null,
    });

    expect(useAppStore.getState().sttStatus?.state).toBe('error');
    expect(useAppStore.getState().sttLanguage).toBe('tamil');
    expect(useAppStore.getState().sttError).toContain('binary missing');

    store.clearTranscript();
    expect(useAppStore.getState().lastTranscript).toBeNull();
    expect(useAppStore.getState().sttError).toBeNull();
  });

  it('renders Settings view cleanly without SSR crashes', () => {
    const html = renderToStaticMarkup(React.createElement(SettingsView));
    expect(html).toBeTruthy();
    expect(html.length).toBeGreaterThan(10);
  });
});
