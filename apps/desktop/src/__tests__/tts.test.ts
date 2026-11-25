import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, it, expect, beforeEach, vi } from 'vitest';
import { IpcClient } from '../services/ipcClient';
import { useAppStore } from '../store/useAppStore';
import { HudView } from '../components/HudView';
import { ChatView } from '../components/ChatView';
import { SettingsView } from '../components/SettingsView';

describe('Offline Text-to-Speech (TTS) IPC, Store & UI Tests (Phase 3.4)', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useAppStore.setState({
      config: {
        version: '0.1.0',
        uiMode: 'fluent_desktop',
        theme: 'dark',
        telemetryEnabled: true,
        offlineOnlyMode: true,
        activeProviderId: 'local_sidecar',
        maxCpuInferenceThreads: 3,
        memoryCeilingMb: 2048,
        autoUnloadAiMinutes: 5,
      },
      routingMode: 'local_only',
      messages: [],
      isThinking: false,
      ttsStatus: null,
      ttsVoices: [],
      ttsConfig: {
        enabled: true,
        voice_id: null,
        language: 'auto',
        rate: 0,
        volume: 90,
      },
      ttsSpeakingProgress: 0,
      ttsError: null,
    });
  });

  it('enumerates Windows OneCore offline voices including English and Tamil', async () => {
    const voices = await IpcClient.listTtsVoices();
    expect(voices.length).toBeGreaterThanOrEqual(2);
    expect(voices.some((v) => v.is_english && v.engine === 'Windows OneCore')).toBe(true);
    expect(voices.some((v) => v.is_tamil && v.name.includes('Valluvar'))).toBe(true);
  });

  it('auto-routes English and Tamil scripts offline and rejects empty input', async () => {
    const en = await IpcClient.speakTts({ text: 'NEXORA diagnostics passed.' });
    expect(en.resolved_language).toBe('en-US');
    expect(en.resolved_voice_name).toContain('David');

    const ta = await IpcClient.speakTts({ text: 'வணக்கம், இது ஆஃப்லைன் சோதனை.' });
    expect(ta.resolved_language).toBe('ta-IN');
    expect(ta.resolved_voice_name).toContain('Valluvar');

    await expect(IpcClient.speakTts({ text: '   \n ' })).rejects.toThrow('empty');
  });

  it('clamps TTS rate and volume settings safely', async () => {
    const saved = await IpcClient.updateTtsConfig({
      enabled: true,
      language: 'tamil',
      rate: 99,
      volume: 250,
    });
    expect(saved.rate).toBe(5);
    expect(saved.volume).toBe(100);
    expect(saved.language).toBe('tamil');
  });

  it('manages store pause, resume, stop, config updates, and error recovery', async () => {
    const store = useAppStore.getState();
    await store.loadTtsVoices();
    expect(useAppStore.getState().ttsVoices.length).toBeGreaterThanOrEqual(2);

    await store.speakText('Testing offline voice store controls.');
    expect(useAppStore.getState().ttsError).toBeNull();

    await store.pauseSpeech();
    expect(useAppStore.getState().ttsStatus?.state).toBe('paused');

    await store.resumeSpeech();
    expect(useAppStore.getState().ttsStatus?.state).toBe('speaking');

    await store.stopSpeech();
    expect(useAppStore.getState().ttsStatus?.state).toBe('idle');
    expect(useAppStore.getState().ttsSpeakingProgress).toBe(0);

    vi.spyOn(IpcClient, 'speakTts').mockRejectedValueOnce(
      new Error('[TTS_SPEAK_ERROR] No audio output device')
    );
    await expect(useAppStore.getState().speakText('Fail test')).rejects.toThrow('No audio output');
    expect(useAppStore.getState().ttsError).toContain('No audio output');

    useAppStore.getState().clearTtsError();
    expect(useAppStore.getState().ttsError).toBeNull();
  });

  it('updates live state from tts-telemetry events cleanly', () => {
    const store = useAppStore.getState();
    store.handleTtsTelemetry({
      type: 'playback_progress',
      utterance_id: 'utt-99',
      progress_pct: 64.5,
      state: 'speaking',
    });

    // Inject full state snapshot and check completion transition
    store.handleTtsTelemetry({
      type: 'state_changed',
      status: {
        state: 'speaking',
        enabled: true,
        active_utterance_id: 'utt-99',
        active_voice_id: 'david',
        active_voice_name: 'Microsoft David',
        active_language: 'en-US',
        queued_count: 1,
        max_queue_capacity: 8,
        progress_pct: 64.5,
        playback_device_name: 'Speakers',
        output_available: true,
        english_voice_available: true,
        tamil_voice_available: true,
        installed_voice_count: 6,
        config: { enabled: true, voice_id: null, language: 'auto', rate: 0, volume: 90 },
        last_error: null,
        last_synthesis_ms: 48,
        last_audio_duration_ms: 2000,
      },
    });
    expect(useAppStore.getState().ttsStatus?.state).toBe('speaking');
    expect(useAppStore.getState().ttsStatus?.queued_count).toBe(1);

    store.handleTtsTelemetry({
      type: 'playback_completed',
      utterance_id: 'utt-99',
      voice_id: 'david',
      duration_ms: 2000,
      synthesis_ms: 48,
    });
    expect(useAppStore.getState().ttsStatus?.state).toBe('idle');
    expect(useAppStore.getState().ttsSpeakingProgress).toBe(0);
  });

  it('strictly prohibits automatic AI reply TTS playback when sending messages', async () => {
    const speakSpy = vi.spyOn(IpcClient, 'speakTts');
    await useAppStore.getState().sendMessage('Hello local model');
    expect(useAppStore.getState().messages.length).toBeGreaterThanOrEqual(2);
    expect(speakSpy).not.toHaveBeenCalled();
  });

  it('renders HUD, Chat, and Settings views cleanly with manual TTS controls', () => {
    const hudHtml = renderToStaticMarkup(React.createElement(HudView));
    expect(hudHtml).toContain('TTS:');
    expect(hudHtml).toContain('Speak');

    const chatHtml = renderToStaticMarkup(React.createElement(ChatView));
    expect(chatHtml).toContain('Speak');

    const settingsHtml = renderToStaticMarkup(React.createElement(SettingsView));
    expect(settingsHtml).toBeTruthy();
  });
});
