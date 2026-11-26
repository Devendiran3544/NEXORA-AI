import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { IpcClient } from '../services/ipcClient';
import { useAppStore } from '../store/useAppStore';
import { WorkspaceView } from '../components/WorkspaceView';
import { ChatView } from '../components/ChatView';
import { HudView } from '../components/HudView';

describe('NEXORA Assistant Core, Phase 3.6 Auto Voice, Productivity & Windows Integration Tests', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useAppStore.setState({
      config: {
        version: '0.2.0',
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
      activeConversationId: 'conv-test',
      messages: [],
      isThinking: false,
      streamingMessage: null,
      streamingConversationId: null,
      tasks: [],
      memories: [],
      approvedRoots: [],
      actions: [],
      pendingConfirmations: [],
      windowsOverview: null,
      appCatalog: [],
      volumeState: null,
      conversationStatus: null,
    });
  });

  it('handles Phase 3.6 assistant_reply_ready telemetry without duplicating voice turns', () => {
    const baseStatus = {
      state: 'speaking' as const,
      is_active: true,
      audio_state: 'listening' as const,
      tts_state: 'speaking' as const,
      stt_state: 'ready' as const,
      barge_in_enabled: true,
      barge_in_sensitivity: 0.55,
      environment_mode: 'headset' as const,
      interruption_count: 0,
      false_trigger_suppressed_count: 0,
      last_transcript: null,
      listening_resumed: false,
      stt_timeout_ms: 20000,
      auto_voice_reply: true,
      active_conversation_id: 'conv-voice-99',
      last_ai_reply: 'You have one pending task.',
      voice_turn_count: 1,
    };

    const evt = {
      type: 'assistant_reply_ready' as const,
      transcript: {
        utterance_id: 'utt-1',
        text: 'Check my tasks',
        language: 'en',
        detected_language_probability: 0.96,
        duration_ms: 1200,
        inference_ms: 180,
        real_time_factor: 0.15,
        model_id: 'whisper-base-q5_1',
        is_local: true,
        is_blank_or_noise: false,
        segments: [],
        timestamp_utc: new Date().toISOString(),
      },
      reply: {
        conversation_id: 'conv-voice-99',
        user_message_id: 'usr-v1',
        assistant_message_id: 'ast-v1',
        reply_text: 'You have one pending task.',
        spoken_text: 'You have one pending task.',
        should_speak: true,
        language: 'english' as const,
        provider_id: 'local_sidecar',
        model: 'Qwen2.5-1.5B',
        is_local: true,
        action_executed: 'list_tasks',
      },
      status: baseStatus,
    };

    useAppStore.getState().handleConversationTelemetry(evt);
    useAppStore.getState().handleConversationTelemetry(evt);

    const st = useAppStore.getState();
    expect(st.messages).toHaveLength(2);
    expect(st.messages[0].id).toBe('usr-v1');
    expect(st.messages[0].source).toBe('voice');
    expect(st.messages[1].id).toBe('ast-v1');
    expect(st.messages[1].actionExecuted).toBe('list_tasks');
  });

  it('accumulates streaming chunks for matching active conversation and clears cleanly on stop', () => {
    useAppStore.setState({
      isThinking: true,
      streamingMessage: '',
      streamingConversationId: 'conv-test',
    });

    const store = useAppStore.getState();
    store.handleAiStreamChunk({
      conversationId: 'conv-test',
      chunkId: 'c1',
      delta: 'Hello ',
      isFinal: false,
    });
    store.handleAiStreamChunk({
      conversationId: 'other-conv',
      chunkId: 'c2',
      delta: 'WRONG ',
      isFinal: false,
    });
    store.handleAiStreamChunk({
      conversationId: 'conv-test',
      chunkId: 'c3',
      delta: 'Nexora',
      isFinal: false,
    });

    expect(useAppStore.getState().streamingMessage).toBe('Hello Nexora');

    store.stopGeneration();
    expect(useAppStore.getState().isThinking).toBe(false);
    expect(useAppStore.getState().streamingMessage).toBeNull();
  });

  it('toggles voice auto-reply mode and manages tasks, memories, roots, volume, and confirmations', async () => {
    const store = useAppStore.getState();

    await store.setVoiceAutoReply(false);
    expect(useAppStore.getState().conversationStatus?.auto_voice_reply).toBe(false);
    await store.setVoiceAutoReply(true);
    expect(useAppStore.getState().conversationStatus?.auto_voice_reply).toBe(true);

    await store.createTask('Finish Phase 3.6 tests', { priority: 'high' });
    const createdTask = useAppStore.getState().tasks[0];
    expect(createdTask.title).toBe('Finish Phase 3.6 tests');

    await store.toggleTaskStatus(createdTask);
    expect(useAppStore.getState().tasks[0].status).toBe('completed');

    await store.deleteTask(createdTask.task_id);
    expect(useAppStore.getState().tasks).toHaveLength(0);

    await store.addMemory('I prefer local Qwen models', { category: 'preference' });
    const mem = useAppStore.getState().memories[0];
    expect(mem.content).toBe('I prefer local Qwen models');
    await store.deleteMemory(mem.memory_id);
    expect(useAppStore.getState().memories).toHaveLength(0);

    await store.addApprovedRoot('C:\\Projects\\Docs', 'Docs');
    expect(useAppStore.getState().approvedRoots[0].label).toBe('Docs');
    await store.removeApprovedRoot(useAppStore.getState().approvedRoots[0].root_id);
    expect(useAppStore.getState().approvedRoots).toHaveLength(0);

    await store.controlVolume('set', 35);
    expect(useAppStore.getState().volumeState?.percent).toBe(35);

    useAppStore.setState({
      pendingConfirmations: [
        {
          action_id: 'conf-42',
          intent_kind: 'safe_system_op',
          description: 'Lock Windows workstation immediately?',
          target: 'LockWorkStation',
          created_at_utc: new Date().toISOString(),
        },
      ],
    });
    expect(useAppStore.getState().pendingConfirmations).toHaveLength(1);
    await store.resolveConfirmation(true, 'conf-42');
    expect(useAppStore.getState().pendingConfirmations).toHaveLength(0);
    expect(useAppStore.getState().actions[0].status).toBe('completed');

    const ks = await IpcClient.searchKnowledge('local');
    expect(ks.query).toBe('local');
  });

  it('renders WorkspaceView, ChatView, and HudView components cleanly', () => {
    const workspaceHtml = renderToStaticMarkup(React.createElement(WorkspaceView));
    expect(workspaceHtml).toContain('Productivity &amp; Windows Workspace');
    expect(workspaceHtml).toContain('Windows Master Audio');
    expect(workspaceHtml).toContain('Allowlisted App Launcher');
    expect(workspaceHtml).toContain('AES-256-GCM');
    expect(workspaceHtml).toContain('Knowledge Search &amp; Action Log');

    const chatHtml = renderToStaticMarkup(React.createElement(ChatView));
    expect(chatHtml).toContain('Voice Loop');
    expect(chatHtml).toContain('Auto-Reply');

    const hudHtml = renderToStaticMarkup(React.createElement(HudView));
    expect(hudHtml).toContain('BARGE-IN');
    expect(hudHtml).toContain('AUTO');
    expect(hudHtml).toContain('CONV:');
  });
});
