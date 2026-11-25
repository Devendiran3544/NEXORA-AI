import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, it, expect, beforeEach, vi } from 'vitest';
import { IpcClient } from '../services/ipcClient';
import { useAppStore } from '../store/useAppStore';
import { HudView } from '../components/HudView';
import { SettingsView } from '../components/SettingsView';

describe('Barge-In & Voice Conversation Infrastructure Tests (Phase 3.5)', () => {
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
      isVoiceActive: false,
      isSpeechDetected: false,
      audioLevelDbfs: -100,
      lastTranscript: null,
      ttsStatus: null,
      ttsSpeakingProgress: 0,
      conversationStatus: null,
      conversationNotice: null,
      interruptionBannerMs: null,
      lastInterruptionText: null,
    });
  });

  it('starts and stops continuous barge-in voice conversation via IPC fallback cleanly', async () => {
    const started = await IpcClient.startConversation();
    expect(started.state).toBe('listening');
    expect(started.is_active).toBe(true);
    expect(started.barge_in_enabled).toBe(true);
    expect(started.environment_mode).toBe('headset');

    const stopped = await IpcClient.stopConversation();
    expect(stopped.state).toBe('idle');
    expect(stopped.is_active).toBe(false);
  });

  it('clamps barge-in sensitivity and toggles headset vs speaker acoustic protection mode', async () => {
    const updated = await IpcClient.updateBargeInConfig({
      enabled: true,
      sensitivity: 1.5,
      environmentMode: 'speaker',
    });
    expect(updated.barge_in_sensitivity).toBe(1);
    expect(updated.environment_mode).toBe('speaker');
  });

  it('handles conversation store start, manual interrupt, telemetry states, and stop lifecycle', async () => {
    const store = useAppStore.getState();
    await store.startConversation();
    expect(useAppStore.getState().conversationStatus?.state).toBe('listening');
    expect(useAppStore.getState().isVoiceActive).toBe(true);

    // Simulate interruption_detected telemetry event from Rust coordinator
    store.handleConversationTelemetry({
      type: 'interruption_detected',
      tts_cancel_latency_ms: 38,
      confidence: 0.91,
      status: {
        state: 'interrupted',
        is_active: true,
        audio_state: 'speech_detected',
        tts_state: 'idle',
        stt_state: 'ready',
        barge_in_enabled: true,
        barge_in_sensitivity: 0.55,
        environment_mode: 'headset',
        interruption_count: 1,
        false_trigger_suppressed_count: 2,
        last_interruption_latency_ms: 38,
        last_interruption_text: null,
        last_transcript: null,
        last_error: null,
        listening_resumed: true,
        stt_timeout_ms: 20000,
      },
    });
    expect(useAppStore.getState().conversationStatus?.state).toBe('interrupted');
    expect(useAppStore.getState().interruptionBannerMs).toBe(38);
    expect(useAppStore.getState().conversationNotice).toContain('38ms');

    // Simulate interrupted speech decoded cleanly without triggering autonomous LLM chat
    store.handleConversationTelemetry({
      type: 'speech_processed',
      was_interruption: true,
      result: {
        utterance_id: 'utt-barge-1',
        text: 'Switch to Tamil offline voice.',
        language: 'en',
        detected_language_probability: 0.97,
        duration_ms: 1450,
        inference_ms: 240,
        real_time_factor: 0.165,
        model_id: 'whisper-base-q5_1',
        is_local: true,
        is_blank_or_noise: false,
        segments: [],
        timestamp_utc: new Date().toISOString(),
      },
      status: {
        state: 'listening',
        is_active: true,
        audio_state: 'listening',
        tts_state: 'idle',
        stt_state: 'ready',
        barge_in_enabled: true,
        barge_in_sensitivity: 0.55,
        environment_mode: 'headset',
        interruption_count: 1,
        false_trigger_suppressed_count: 2,
        last_interruption_latency_ms: 38,
        last_interruption_text: 'Switch to Tamil offline voice.',
        last_transcript: null,
        last_error: null,
        listening_resumed: true,
        stt_timeout_ms: 20000,
      },
    });

    const st = useAppStore.getState();
    expect(st.lastInterruptionText).toBe('Switch to Tamil offline voice.');
    expect(st.conversationStatus?.state).toBe('listening');
    expect(st.messages.length).toBe(0);
    expect(st.isThinking).toBe(false);

    await st.stopConversation();
    expect(useAppStore.getState().conversationStatus?.state).toBe('idle');
    expect(useAppStore.getState().isVoiceActive).toBe(false);
  });

  it('handles Recovering telemetry transition gracefully', () => {
    const store = useAppStore.getState();
    store.handleConversationTelemetry({
      type: 'recovered',
      message: 'Audio input re-acquired cleanly.',
      status: {
        state: 'listening',
        is_active: true,
        audio_state: 'listening',
        tts_state: 'idle',
        stt_state: 'ready',
        barge_in_enabled: true,
        barge_in_sensitivity: 0.55,
        environment_mode: 'headset',
        interruption_count: 1,
        false_trigger_suppressed_count: 0,
        last_interruption_latency_ms: 38,
        last_interruption_text: null,
        last_transcript: null,
        last_error: null,
        listening_resumed: true,
        stt_timeout_ms: 20000,
      },
    });
    expect(useAppStore.getState().conversationNotice).toContain('re-acquired cleanly');
  });

  it('renders HUD and Settings components cleanly with Phase 3.5 barge-in controls', () => {
    const hudHtml = renderToStaticMarkup(React.createElement(HudView));
    expect(hudHtml).toContain('BARGE-IN');
    expect(hudHtml).toContain('CONV:');

    const settingsHtml = renderToStaticMarkup(React.createElement(SettingsView));
    expect(settingsHtml).toBeTruthy();
  });
});
