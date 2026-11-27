import {
  AppCatalogEntry,
  AppConfig,
  ApprovedRoot,
  AssistantActionRecord,
  AssistantTask,
  AudioDeviceInfo,
  BargeInEnvironmentMode,
  ChatMessage,
  ConversationStatus,
  ConversationSummary,
  CredentialStatus,
  DocumentSummaryResult,
  FileSearchMatch,
  IpcResponse,
  KnowledgeSearchResult,
  MemoryEntry,
  ModelMetadata,
  ModuleSummary,
  PendingConfirmation,
  ProviderHealth,
  ResourceSnapshot,
  RoutingMode,
  StorageUsageReport,
  SttConfig,
  SttDownloadProgress,
  SttModelMetadata,
  SttStatus,
  SttTranscriptionResult,
  SystemHealth,
  TtsConfig,
  TtsLanguage,
  TtsSpeakAccepted,
  TtsStatus,
  TtsVoiceInfo,
  VoiceConfig,
  VoiceStatus,
  VolumeState,
  WindowsSystemOverview,
} from '@nexora/shared-types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

const isTauriContext = (): boolean => {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__);
};

/**
 * Robust IPC bridge connecting React UI to the native Rust systems core.
 */
export function normalizeSystemHealth(raw: Record<string, unknown>): SystemHealth {
  const cpu = (raw.cpu ?? {}) as Record<string, unknown>;
  const memory = (raw.memory ?? {}) as Record<string, unknown>;
  return {
    status: (raw.status as SystemHealth['status']) ?? 'healthy',
    cpu: {
      usagePct: Number(cpu.usagePct ?? cpu.usage_pct ?? 0),
      coreCount: Number(cpu.coreCount ?? cpu.core_count ?? 4),
      logicalProcessors: Number(cpu.logicalProcessors ?? cpu.logical_processors ?? 4),
      frequencyMhz:
        cpu.frequencyMhz !== undefined
          ? Number(cpu.frequencyMhz)
          : cpu.frequency_mhz !== undefined
            ? Number(cpu.frequency_mhz)
            : undefined,
    },
    memory: {
      totalMb: Number(memory.totalMb ?? memory.total_mb ?? 0),
      usedMb: Number(memory.usedMb ?? memory.used_mb ?? 0),
      freeMb: Number(memory.freeMb ?? memory.free_mb ?? 0),
      pressurePct: Number(memory.pressurePct ?? memory.pressure_pct ?? 0),
    },
    uptimeSeconds: Number(raw.uptimeSeconds ?? raw.uptime_seconds ?? 0),
    activeModulesCount: Number(raw.activeModulesCount ?? raw.active_modules_count ?? 0),
    localAiReady: Boolean(raw.localAiReady ?? raw.local_ai_ready ?? false),
    timestampUtc: String(raw.timestampUtc ?? raw.timestamp_utc ?? new Date().toISOString()),
  };
}

export function normalizeAppConfig(raw: Record<string, unknown>): AppConfig {
  return {
    version: String(raw.version ?? '0.1.0'),
    uiMode: ((raw.uiMode ?? raw.ui_mode ?? 'fluent_desktop') as AppConfig['uiMode']),
    theme: ((raw.theme ?? 'dark') as AppConfig['theme']),
    telemetryEnabled: Boolean(raw.telemetryEnabled ?? raw.telemetry_enabled ?? true),
    offlineOnlyMode: Boolean(raw.offlineOnlyMode ?? raw.offline_only_mode ?? false),
    activeProviderId: String(raw.activeProviderId ?? raw.active_provider_id ?? 'local_sidecar'),
    maxCpuInferenceThreads: Number(
      raw.maxCpuInferenceThreads ?? raw.max_cpu_inference_threads ?? 3
    ),
    memoryCeilingMb: Number(raw.memoryCeilingMb ?? raw.memory_ceiling_mb ?? 2048),
    autoUnloadAiMinutes: Number(raw.autoUnloadAiMinutes ?? raw.auto_unload_ai_minutes ?? 5),
  };
}

export function toRustAppConfig(config: AppConfig): Record<string, unknown> {
  return {
    version: config.version,
    ui_mode: config.uiMode,
    theme: config.theme,
    telemetry_enabled: config.telemetryEnabled,
    offline_only_mode: config.offlineOnlyMode,
    active_provider_id: config.activeProviderId,
    max_cpu_inference_threads: config.maxCpuInferenceThreads,
    memory_ceiling_mb: config.memoryCeilingMb,
    auto_unload_ai_minutes: config.autoUnloadAiMinutes,
  };
}

export function normalizeModules(list: Record<string, unknown>[]): ModuleSummary[] {
  return list.map((item) => {
    const m = (item.manifest ?? {}) as Record<string, unknown>;
    return {
      manifest: {
        id: String(m.id ?? ''),
        name: String(m.name ?? ''),
        version: String(m.version ?? '1.0.0'),
        description: String(m.description ?? ''),
        requiredCapabilities: (m.requiredCapabilities ??
          m.required_capabilities ??
          []) as ModuleSummary['manifest']['requiredCapabilities'],
        minCoreVersion: String(m.minCoreVersion ?? m.min_core_version ?? '0.1.0'),
        iconName: String(m.iconName ?? m.icon_name ?? 'Activity'),
        route: String(m.route ?? '/'),
        sidebar: Boolean(m.sidebar ?? true),
        hasSettings: Boolean(m.hasSettings ?? m.has_settings ?? false),
      },
      state: (item.state as ModuleSummary['state']) ?? 'registered',
      memoryUsageBytes: Number(item.memoryUsageBytes ?? item.memory_usage_bytes ?? 0),
      lastActiveUtc: String(item.lastActiveUtc ?? item.last_active_utc ?? ''),
      errorDetail: (item.errorDetail ?? item.error_detail) as string | undefined,
    };
  });
}

export function normalizeCredentialStatus(raw: Record<string, unknown>): CredentialStatus {
  return {
    providerId: String(raw.providerId ?? raw.provider_id ?? ''),
    hasKey: Boolean(raw.hasKey ?? raw.has_key ?? false),
    lastUpdatedUtc: (raw.lastUpdatedUtc ?? raw.last_updated_utc) as string | undefined,
  };
}

export class IpcClient {
  private static async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    if (isTauriContext()) {
      const { invoke } = await import('@tauri-apps/api/core');
      const response = await invoke<IpcResponse<T>>(command, args);
      if (!response.success && response.error) {
        throw new Error(`[${response.error.code}] ${response.error.message}`);
      }
      return response.data as T;
    }

    // Graceful browser / development fallback
    return this.fallbackHandler<T>(command, args);
  }

  // --- Core & System Telemetry ---

  public static async getSystemHealth(): Promise<SystemHealth> {
    const raw = await this.invoke<Record<string, unknown>>('get_system_health');
    return normalizeSystemHealth(raw);
  }

  public static async getAppConfig(): Promise<AppConfig> {
    const raw = await this.invoke<Record<string, unknown>>('get_app_config');
    return normalizeAppConfig(raw);
  }

  public static async saveAppConfig(config: AppConfig): Promise<void> {
    const payload = isTauriContext() ? toRustAppConfig(config) : config;
    return this.invoke<void>('save_app_config', { config: payload });
  }

  public static async listModules(): Promise<ModuleSummary[]> {
    const raw = await this.invoke<Record<string, unknown>[]>('list_modules');
    return normalizeModules(raw);
  }

  public static async toggleModule(moduleId: string, enable: boolean): Promise<void> {
    return this.invoke<void>('toggle_module', { moduleId, enable });
  }

  // --- Security & Windows Credential Manager ---

  public static async storeCredential(providerId: string, apiKey: string): Promise<void> {
    return this.invoke<void>('store_credential', { providerId, apiKey });
  }

  public static async checkCredentialStatus(providerId: string): Promise<CredentialStatus> {
    const raw = await this.invoke<Record<string, unknown>>('check_credential_status', {
      providerId,
    });
    return normalizeCredentialStatus(raw);
  }

  // --- AI Orchestration & Chat ---

  public static async sendAiPrompt(
    prompt: string,
    model?: string,
    conversationId?: string
  ): Promise<ChatMessage> {
    return this.invoke<ChatMessage>('send_ai_prompt', {
      prompt,
      model,
      conversationId: conversationId || null,
    });
  }

  // --- Conversation Management ---

  public static async listConversations(): Promise<ConversationSummary[]> {
    return this.invoke<ConversationSummary[]>('list_conversations');
  }

  public static async createConversation(title: string, model?: string): Promise<string> {
    return this.invoke<string>('create_conversation', { title, model });
  }

  public static async deleteConversation(conversationId: string): Promise<void> {
    return this.invoke<void>('delete_conversation', { conversationId });
  }

  public static async renameConversation(
    conversationId: string,
    newTitle: string
  ): Promise<void> {
    return this.invoke<void>('rename_conversation', { conversationId, newTitle });
  }

  public static async getConversationMessages(conversationId: string): Promise<ChatMessage[]> {
    return this.invoke<ChatMessage[]>('get_conversation_messages', { conversationId });
  }

  public static async exportConversation(
    conversationId: string,
    format: 'json' | 'markdown'
  ): Promise<string> {
    return this.invoke<string>('export_conversation', { conversationId, format });
  }

  // --- Model Manager ---

  public static async listModels(): Promise<ModelMetadata[]> {
    return this.invoke<ModelMetadata[]>('list_models');
  }

  public static async setActiveModel(modelId: string): Promise<void> {
    return this.invoke<void>('set_active_model', { modelId });
  }

  public static async removeModel(modelId: string): Promise<void> {
    return this.invoke<void>('remove_model', { modelId });
  }

  public static async getStorageUsage(): Promise<StorageUsageReport> {
    return this.invoke<StorageUsageReport>('get_storage_usage');
  }

  // --- Routing & Resource Management ---

  public static async getRoutingMode(): Promise<RoutingMode> {
    return this.invoke<RoutingMode>('get_routing_mode');
  }

  public static async setRoutingMode(mode: RoutingMode): Promise<void> {
    return this.invoke<void>('set_routing_mode', { mode });
  }

  public static async checkProvidersHealth(): Promise<ProviderHealth[]> {
    return this.invoke<ProviderHealth[]>('check_providers_health');
  }

  public static async getResourceSnapshot(): Promise<ResourceSnapshot> {
    return this.invoke<ResourceSnapshot>('get_resource_snapshot');
  }

  public static async startLocalSidecar(): Promise<void> {
    return this.invoke<void>('start_local_sidecar');
  }

  public static async stopLocalSidecar(): Promise<void> {
    return this.invoke<void>('stop_local_sidecar');
  }

  // --- Voice & Audio Management (Phase 3.2) ---

  public static async startVoiceCapture(deviceName?: string): Promise<VoiceStatus> {
    return this.invoke<VoiceStatus>('voice_start_capture', { deviceName: deviceName || null });
  }

  public static async stopVoiceCapture(): Promise<VoiceStatus> {
    return this.invoke<VoiceStatus>('voice_stop_capture');
  }

  public static async getVoiceStatus(): Promise<VoiceStatus> {
    return this.invoke<VoiceStatus>('voice_get_status');
  }

  public static async listVoiceDevices(): Promise<AudioDeviceInfo[]> {
    return this.invoke<AudioDeviceInfo[]>('voice_list_devices');
  }

  public static async updateVoiceConfig(
    rnnoiseEnabled?: boolean,
    vadSensitivity?: number
  ): Promise<VoiceConfig> {
    return this.invoke<VoiceConfig>('voice_update_config', {
      rnnoiseEnabled: rnnoiseEnabled !== undefined ? rnnoiseEnabled : null,
      vadSensitivity: vadSensitivity !== undefined ? vadSensitivity : null,
    });
  }

  // --- Offline Speech-to-Text (STT) Management (Phase 3.3) ---

  public static async listSttModels(): Promise<SttModelMetadata[]> {
    return this.invoke<SttModelMetadata[]>('stt_list_models');
  }

  public static async getSttStatus(): Promise<SttStatus> {
    return this.invoke<SttStatus>('stt_get_status');
  }

  public static async loadSttModel(modelId: string): Promise<SttStatus> {
    return this.invoke<SttStatus>('stt_load_model', { modelId });
  }

  public static async unloadSttModel(): Promise<SttStatus> {
    return this.invoke<SttStatus>('stt_unload_model');
  }

  public static async downloadSttModel(modelId: string): Promise<string> {
    return this.invoke<string>('stt_download_model', { modelId });
  }

  public static async cancelSttDownload(modelId: string): Promise<void> {
    return this.invoke<void>('stt_cancel_download', { modelId });
  }

  public static async getSttDownloadProgress(modelId: string): Promise<SttDownloadProgress | null> {
    return this.invoke<SttDownloadProgress | null>('stt_get_download_progress', { modelId });
  }

  public static async removeSttModel(modelId: string): Promise<void> {
    return this.invoke<void>('stt_remove_model', { modelId });
  }

  public static async updateSttConfig(opts: {
    language?: string;
    modelId?: string;
    suppressNonSpeech?: boolean;
    maxThreads?: number;
  }): Promise<SttConfig> {
    return this.invoke<SttConfig>('stt_update_config', {
      language: opts.language ?? null,
      modelId: opts.modelId ?? null,
      suppressNonSpeech: opts.suppressNonSpeech ?? null,
      maxThreads: opts.maxThreads ?? null,
    });
  }

  public static async transcribeLastUtterance(): Promise<SttTranscriptionResult> {
    return this.invoke<SttTranscriptionResult>('stt_transcribe_last_utterance');
  }

  public static async cancelSttTranscription(): Promise<boolean> {
    return this.invoke<boolean>('stt_cancel_transcription');
  }

  // --- Offline Text-to-Speech (TTS) Management (Phase 3.4) ---

  public static async listTtsVoices(): Promise<TtsVoiceInfo[]> {
    return this.invoke<TtsVoiceInfo[]>('tts_list_voices');
  }

  public static async getTtsStatus(): Promise<TtsStatus> {
    return this.invoke<TtsStatus>('tts_get_status');
  }

  public static async speakTts(opts: {
    text: string;
    voiceId?: string | null;
    language?: TtsLanguage;
    interrupt?: boolean;
  }): Promise<TtsSpeakAccepted> {
    return this.invoke<TtsSpeakAccepted>('tts_speak', {
      text: opts.text,
      voiceId: opts.voiceId ?? null,
      language: opts.language ?? null,
      interrupt: opts.interrupt ?? false,
    });
  }

  public static async stopTts(): Promise<TtsStatus> {
    return this.invoke<TtsStatus>('tts_stop');
  }

  public static async pauseTts(): Promise<TtsStatus> {
    return this.invoke<TtsStatus>('tts_pause');
  }

  public static async resumeTts(): Promise<TtsStatus> {
    return this.invoke<TtsStatus>('tts_resume');
  }

  public static async clearTtsQueue(): Promise<number> {
    return this.invoke<number>('tts_clear_queue');
  }

  public static async updateTtsConfig(opts: {
    enabled?: boolean;
    voiceId?: string | null;
    clearVoiceOverride?: boolean;
    language?: TtsLanguage;
    rate?: number;
    volume?: number;
  }): Promise<TtsConfig> {
    return this.invoke<TtsConfig>('tts_update_config', {
      enabled: opts.enabled ?? null,
      voiceId: opts.voiceId ?? null,
      clearVoiceOverride: opts.clearVoiceOverride ?? null,
      language: opts.language ?? null,
      rate: opts.rate ?? null,
      volume: opts.volume ?? null,
    });
  }

  // --- Voice Conversation & Barge-In Infrastructure (Phase 3.5) ---

  public static async startConversation(deviceName?: string): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_start', {
      deviceName: deviceName || null,
    });
  }

  public static async stopConversation(): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_stop');
  }

  public static async getConversationStatus(): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_get_status');
  }

  public static async interruptConversation(): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_interrupt');
  }

  public static async updateBargeInConfig(opts: {
    enabled?: boolean;
    sensitivity?: number;
    environmentMode?: BargeInEnvironmentMode;
    echoTailSuppressionMs?: number;
  }): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_update_barge_in_config', {
      enabled: opts.enabled ?? null,
      sensitivity: opts.sensitivity ?? null,
      environmentMode: opts.environmentMode ?? null,
      echoTailSuppressionMs: opts.echoTailSuppressionMs ?? null,
    });
  }

  public static async clearConversationError(): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('conversation_clear_error');
  }

  // --- Assistant Core, Streaming, Productivity & Windows Integration ---

  public static async cancelAiGeneration(): Promise<boolean> {
    return this.invoke<boolean>('cancel_ai_generation');
  }

  public static async setVoiceAutoReply(enabled: boolean): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('assistant_set_voice_auto_reply', { enabled });
  }

  public static async setActiveAssistantConversation(
    conversationId?: string | null
  ): Promise<ConversationStatus> {
    return this.invoke<ConversationStatus>('assistant_set_active_conversation', {
      conversationId: conversationId ?? null,
    });
  }

  public static async listTasks(status?: string): Promise<AssistantTask[]> {
    return this.invoke<AssistantTask[]>('assistant_list_tasks', { status: status ?? null });
  }

  public static async createTask(
    title: string,
    opts?: { notes?: string; priority?: string; dueAt?: string | null }
  ): Promise<AssistantTask> {
    return this.invoke<AssistantTask>('assistant_create_task', {
      title,
      notes: opts?.notes ?? null,
      priority: opts?.priority ?? null,
      dueAt: opts?.dueAt ?? null,
    });
  }

  public static async updateTaskStatus(taskId: string, status: string): Promise<AssistantTask> {
    return this.invoke<AssistantTask>('assistant_update_task_status', { taskId, status });
  }

  public static async deleteTask(taskId: string): Promise<void> {
    return this.invoke<void>('assistant_delete_task', { taskId });
  }

  public static async listMemories(query?: string, limit?: number): Promise<MemoryEntry[]> {
    return this.invoke<MemoryEntry[]>('assistant_list_memories', {
      query: query ?? null,
      limit: limit ?? null,
    });
  }

  public static async addMemory(
    content: string,
    opts?: { category?: string; title?: string; tags?: string }
  ): Promise<MemoryEntry> {
    return this.invoke<MemoryEntry>('assistant_add_memory', {
      category: opts?.category ?? null,
      title: opts?.title ?? null,
      content,
      tags: opts?.tags ?? null,
    });
  }

  public static async deleteMemory(memoryId: string): Promise<void> {
    return this.invoke<void>('assistant_delete_memory', { memoryId });
  }

  public static async listApprovedRoots(): Promise<ApprovedRoot[]> {
    return this.invoke<ApprovedRoot[]>('assistant_list_approved_roots');
  }

  public static async addApprovedRoot(path: string, label?: string): Promise<ApprovedRoot> {
    return this.invoke<ApprovedRoot>('assistant_add_approved_root', {
      path,
      label: label ?? null,
    });
  }

  public static async removeApprovedRoot(rootId: string): Promise<void> {
    return this.invoke<void>('assistant_remove_approved_root', { rootId });
  }

  public static async searchApprovedFiles(
    query: string,
    limit?: number
  ): Promise<FileSearchMatch[]> {
    return this.invoke<FileSearchMatch[]>('assistant_search_files', {
      query,
      limit: limit ?? null,
    });
  }

  public static async summarizeApprovedFile(path: string): Promise<DocumentSummaryResult> {
    return this.invoke<DocumentSummaryResult>('assistant_summarize_file', { path });
  }

  public static async openApprovedPath(target: string): Promise<string> {
    return this.invoke<string>('assistant_open_approved_path', { target });
  }

  public static async getWindowsOverview(): Promise<WindowsSystemOverview> {
    return this.invoke<WindowsSystemOverview>('assistant_get_windows_overview');
  }

  public static async listAppCatalog(): Promise<AppCatalogEntry[]> {
    return this.invoke<AppCatalogEntry[]>('assistant_list_app_catalog');
  }

  public static async launchApp(appIdOrQuery: string): Promise<AppCatalogEntry> {
    return this.invoke<AppCatalogEntry>('assistant_launch_app', { appIdOrQuery });
  }

  public static async controlVolume(
    action: 'get' | 'set' | 'up' | 'down' | 'mute' | 'unmute',
    value?: number
  ): Promise<VolumeState> {
    return this.invoke<VolumeState>('assistant_control_volume', {
      action,
      value: value ?? null,
    });
  }

  public static async listPendingConfirmations(): Promise<PendingConfirmation[]> {
    return this.invoke<PendingConfirmation[]>('assistant_list_pending_confirmations');
  }

  public static async resolveConfirmation(
    approve: boolean,
    actionId?: string | null
  ): Promise<AssistantActionRecord> {
    return this.invoke<AssistantActionRecord>('assistant_resolve_confirmation', {
      actionId: actionId ?? null,
      approve,
    });
  }

  public static async listAssistantActions(limit?: number): Promise<AssistantActionRecord[]> {
    return this.invoke<AssistantActionRecord[]>('assistant_list_actions', {
      limit: limit ?? null,
    });
  }

  public static async searchKnowledge(query: string): Promise<KnowledgeSearchResult> {
    return this.invoke<KnowledgeSearchResult>('assistant_search_knowledge', { query });
  }

  private static fallbackState: {
    tasks: AssistantTask[];
    memories: MemoryEntry[];
    roots: ApprovedRoot[];
    actions: AssistantActionRecord[];
    pending: PendingConfirmation[];
    volume: VolumeState;
    autoVoiceReply: boolean;
  } = {
    tasks: [
      {
        task_id: 'tsk-sim-1',
        title: 'Verify offline Whisper + Qwen2.5 latency budget',
        notes: 'Keep Ryzen 3 3300U CPU threads <= 3.',
        status: 'pending',
        priority: 'high',
        due_at: null,
        source: 'assistant',
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      },
    ],
    memories: [
      {
        memory_id: 'mem-sim-1',
        category: 'preference',
        title: 'Offline privacy preference',
        content: 'Prefer local offline execution when sensitive notes are queried.',
        tags: 'privacy,offline',
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      },
    ],
    roots: [],
    actions: [],
    pending: [],
    volume: { percent: 64, muted: false, supported: true },
    autoVoiceReply: true,
  };

  // --- Dev Fallback Simulation ---

  private static fallbackHandler<T>(command: string, args?: Record<string, unknown>): T {
    switch (command) {
      case 'get_system_health':
        return {
          status: 'healthy',
          cpu: { usagePct: 9.2, coreCount: 4, logicalProcessors: 4 },
          memory: { totalMb: 9910, usedMb: 3450, freeMb: 6460, pressurePct: 34.8 },
          uptimeSeconds: 360,
          activeModulesCount: 3,
          localAiReady: true,
          timestampUtc: new Date().toISOString(),
        } as unknown as T;

      case 'get_app_config':
        return {
          version: '0.1.0',
          uiMode: 'fluent_desktop',
          theme: 'dark',
          telemetryEnabled: true,
          offlineOnlyMode: false,
          activeProviderId: 'local_sidecar',
          maxCpuInferenceThreads: 3,
          memoryCeilingMb: 1500,
          autoUnloadAiMinutes: 5,
        } as unknown as T;

      case 'list_modules':
        return [
          {
            manifest: {
              id: 'nexora.system.intelligence',
              name: 'System Intelligence',
              version: '1.0.0',
              description: 'Monitors memory, CPU thread load, and Windows performance metrics.',
              requiredCapabilities: ['SystemTelemetryRead', 'StorageRead'],
              minCoreVersion: '0.1.0',
              iconName: 'Activity',
              route: '/modules/system',
              sidebar: true,
              hasSettings: true,
            },
            state: 'active',
            memoryUsageBytes: 4200000,
            lastActiveUtc: new Date().toISOString(),
          },
          {
            manifest: {
              id: 'nexora.digital.memory',
              name: 'Digital Memory',
              version: '1.0.0',
              description: 'Locally indexed semantic memory and conversation graph.',
              requiredCapabilities: ['StorageRead', 'StorageWrite'],
              minCoreVersion: '0.1.0',
              iconName: 'Database',
              route: '/modules/memory',
              sidebar: true,
              hasSettings: false,
            },
            state: 'active',
            memoryUsageBytes: 12800000,
            lastActiveUtc: new Date().toISOString(),
          },
          {
            manifest: {
              id: 'nexora.voice.intelligence',
              name: 'Voice Intelligence',
              version: '1.0.0',
              description: 'Real-time noise cancellation and speech processing.',
              requiredCapabilities: ['VoiceAudioIo', 'AiInferenceLocal'],
              minCoreVersion: '0.1.0',
              iconName: 'Mic',
              route: '/modules/voice',
              sidebar: true,
              hasSettings: true,
            },
            state: 'suspended',
            memoryUsageBytes: 0,
            lastActiveUtc: new Date().toISOString(),
          },
        ] as unknown as T;

      case 'send_ai_prompt': {
        const prompt = (args?.prompt as string) || '';
        return {
          id: 'msg-' + Date.now(),
          conversationId: (args?.conversationId as string) || 'default-conv',
          role: 'assistant',
          content: `[NEXORA Core Engine] Verified query: "${prompt}". Local model ready on AMD Ryzen 3 3300U profile with local privacy guard.`,
          timestampUtc: new Date().toISOString(),
          tokensIn: prompt.split(' ').length + 8,
          tokensOut: 24,
          latencyMs: 135,
          routing: {
            provider: 'local_sidecar',
            model: 'SmolLM2-1.7B-Instruct-Q4',
            reason: 'Local privacy preservation active; general chat intent.',
            isLocal: true,
            privacyEnforced: true,
          },
        } as unknown as T;
      }

      case 'list_conversations':
        return [
          {
            conversation_id: 'conv-default',
            title: 'General AI Assistant',
            provider_id: 'local_sidecar',
            model_name: 'SmolLM2-1.7B-Instruct-Q4',
            created_at: new Date(Date.now() - 3600000).toISOString(),
            updated_at: new Date().toISOString(),
            message_count: 2,
          },
        ] as unknown as T;

      case 'create_conversation':
        return ('conv-' + Date.now()) as unknown as T;

      case 'get_conversation_messages':
        return [
          {
            id: 'msg-init',
            conversationId: (args?.conversationId as string) || 'conv-default',
            role: 'assistant',
            content: 'NEXORA AI core session initialized. Offline-first local engine ready.',
            timestampUtc: new Date().toISOString(),
          },
        ] as unknown as T;

      case 'export_conversation':
        return `# Conversation Export\n\n**Assistant**: NEXORA AI core session initialized.` as unknown as T;

      case 'list_models':
        return [
          {
            id: 'llama-3.2-1b-instruct-q4',
            name: 'Llama 3.2 1B Instruct',
            family: 'llama3',
            parameter_count: '1.2B',
            quantization: 'Q4_K_M',
            format: 'GGUF',
            file_name: 'Llama-3.2-1B-Instruct-Q4_K_M.gguf',
            file_size_bytes: 750000000,
            sha256: '9b6d8b13994c65e8a08d273db5519dbdca6b42b2605cb42a78bfec1544a47690',
            source_url: 'https://huggingface.co/bartowski/Llama-3.2-1B-Instruct-GGUF',
            context_length: 4096,
            ram_required_mb: 1200,
            is_installed: false,
            is_active: false,
            version: '1.0.0',
            description: 'Ultra-lightweight Meta Llama 3.2 1B model. High speed reasoning on low-RAM CPUs.',
          },
          {
            id: 'qwen2.5-1.5b-instruct-q4',
            name: 'Qwen 2.5 1.5B Instruct',
            family: 'qwen2',
            parameter_count: '1.5B',
            quantization: 'Q4_K_M',
            format: 'GGUF',
            file_name: 'qwen2.5-1.5b-instruct-q4_k_m.gguf',
            file_size_bytes: 980000000,
            sha256: 'e5e8e3d36bfa58bc9ea04ddca36a31c51aa42ec167cbcefc4cfae3d092d6e3c5',
            source_url: 'https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF',
            context_length: 4096,
            ram_required_mb: 1500,
            is_installed: false,
            is_active: false,
            version: '1.0.0',
            description: 'State of the art multilingual & coding small model from Alibaba Qwen series.',
          },
          {
            id: 'smollm2-1.7b-instruct-q4',
            name: 'SmolLM2 1.7B Instruct',
            family: 'smollm',
            parameter_count: '1.7B',
            quantization: 'Q4_K_M',
            format: 'GGUF',
            file_name: 'SmolLM2-1.7B-Instruct-Q4_K_M.gguf',
            file_size_bytes: 1050000000,
            sha256: 'a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3',
            source_url: 'https://huggingface.co/HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF',
            context_length: 4096,
            ram_required_mb: 1400,
            is_installed: true,
            is_active: true,
            version: '1.0.0',
            description: 'Default offline model. Compact footprint with exceptional instruction-following capability.',
          },
        ] as unknown as T;

      case 'get_storage_usage':
        return {
          total_models_installed: 1,
          storage_used_bytes: 1050000000,
          storage_used_mb: 1001.35,
          storage_directory: 'C:\\Users\\User\\AppData\\Roaming\\com.nexora\\models',
        } as unknown as T;

      case 'get_routing_mode':
        return 'auto_hybrid' as unknown as T;

      case 'check_providers_health':
        return [
          { provider_id: 'local_sidecar', is_available: true, latency_ms: 25, message: 'Sidecar responsive' },
          { provider_id: 'openai', is_available: false, message: 'No API key configured' },
          { provider_id: 'gemini', is_available: false, message: 'No API key configured' },
          { provider_id: 'anthropic', is_available: false, message: 'No API key configured' },
        ] as unknown as T;

      case 'get_resource_snapshot':
        return {
          total_system_ram_mb: 9910,
          available_ram_mb: 6460,
          memory_ceiling_mb: 1500,
          estimated_model_ram_mb: 850,
          cpu_cores: 4,
          active_inference_threads: 3,
          idle_seconds: 45,
          is_model_loaded: true,
        } as unknown as T;

      case 'voice_start_capture':
        return {
          state: 'listening',
          device_name: (args?.deviceName as string) || 'Default Microphone (Realtek Audio)',
          is_speech_active: false,
          current_level_dbfs: -42.0,
          speech_probability: 0.05,
          rnnoise_enabled: true,
        } as unknown as T;

      case 'voice_stop_capture':
        return {
          state: 'idle',
          device_name: 'Default Microphone (Realtek Audio)',
          is_speech_active: false,
          current_level_dbfs: -90.0,
          speech_probability: 0.0,
          rnnoise_enabled: true,
        } as unknown as T;

      case 'voice_get_status':
        return {
          state: 'idle',
          device_name: 'Default Microphone (Realtek Audio)',
          is_speech_active: false,
          current_level_dbfs: -90.0,
          speech_probability: 0.0,
          rnnoise_enabled: true,
        } as unknown as T;

      case 'voice_list_devices':
        return [
          {
            id: 'default',
            name: 'Default Microphone (Realtek Audio)',
            is_default: true,
            channels: 2,
            sample_rate: 48000,
          },
        ] as unknown as T;

      case 'voice_update_config':
        return {
          sample_rate: 16000,
          channels: 1,
          rnnoise_enabled: args?.rnnoiseEnabled !== undefined ? (args.rnnoiseEnabled as boolean) : true,
          vad_sensitivity: args?.vadSensitivity !== undefined ? (args.vadSensitivity as number) : 0.5,
          selected_device_name: undefined,
        } as unknown as T;

      case 'stt_list_models':
        return [
          {
            id: 'whisper-tiny-q5_1',
            name: 'Whisper Tiny Multilingual (Q5_1)',
            family: 'Whisper.cpp GGML',
            quantization: 'Q5_1',
            file_name: 'ggml-tiny-q5_1.bin',
            file_size_bytes: 32152673,
            sha256: '818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7',
            source_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin',
            ram_required_mb: 120,
            supported_languages: ['en', 'ta', 'auto'],
            recommended_for: 'Ultra-low memory & fastest English latency',
            is_installed: false,
            is_valid: false,
            is_active: false,
            description: 'Smallest 39M multilingual quantized model.',
          },
          {
            id: 'whisper-base-q5_1',
            name: 'Whisper Base Multilingual (Q5_1)',
            family: 'Whisper.cpp GGML',
            quantization: 'Q5_1',
            file_name: 'ggml-base-q5_1.bin',
            file_size_bytes: 59707625,
            sha256: '422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898',
            source_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin',
            ram_required_mb: 185,
            supported_languages: ['en', 'ta', 'auto'],
            recommended_for: 'Recommended default for Ryzen 3 3300U CPU',
            is_installed: true,
            is_valid: true,
            is_active: false,
            description: 'Balanced 74M multilingual Q5_1 model.',
          },
          {
            id: 'whisper-small-q5_1',
            name: 'Whisper Small Multilingual (Q5_1)',
            family: 'Whisper.cpp GGML',
            quantization: 'Q5_1',
            file_name: 'ggml-small-q5_1.bin',
            file_size_bytes: 190085487,
            sha256: 'ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb',
            source_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin',
            ram_required_mb: 480,
            supported_languages: ['en', 'ta', 'auto'],
            recommended_for: 'Best offline Tamil & Tanglish accuracy on CPU',
            is_installed: false,
            is_valid: false,
            is_active: false,
            description: 'Higher-capacity 244M multilingual quantized model.',
          },
        ] as unknown as T;

      case 'stt_get_status':
        return {
          state: 'unloaded',
          active_model_id: null,
          language: 'auto',
          threads: 2,
          ram_used_mb: 0,
          binary_available: true,
          queue_depth: 0,
          last_error: null,
        } as unknown as T;

      case 'stt_load_model':
        return {
          state: 'ready',
          active_model_id: (args?.modelId as string) || 'whisper-base-q5_1',
          language: 'auto',
          threads: 2,
          ram_used_mb: 168.2,
          binary_available: true,
          queue_depth: 0,
          last_error: null,
        } as unknown as T;

      case 'stt_unload_model':
        return {
          state: 'unloaded',
          active_model_id: null,
          language: 'auto',
          threads: 2,
          ram_used_mb: 0,
          binary_available: true,
          queue_depth: 0,
          last_error: null,
        } as unknown as T;

      case 'stt_update_config': {
        const rawLang = ((args?.language as string) || 'auto').toLowerCase();
        const normalizedLang =
          rawLang === 'en' || rawLang === 'english'
            ? 'english'
            : rawLang === 'ta' || rawLang === 'tamil'
            ? 'tamil'
            : 'auto';
        return {
          model_id: (args?.modelId as string) || 'whisper-base-q5_1',
          language: normalizedLang,
          suppress_non_speech: args?.suppressNonSpeech !== null ? Boolean(args?.suppressNonSpeech) : true,
          max_threads: (args?.maxThreads as number) || 2,
        } as unknown as T;
      }

      case 'stt_download_model':
        return '.nexora/models/stt/ggml-base-q5_1.bin' as unknown as T;

      case 'stt_get_download_progress':
        return null as unknown as T;

      case 'stt_transcribe_last_utterance':
        return {
          utterance_id: 'utt-sim-001',
          text: 'Hello NEXORA offline status check.',
          language: 'english',
          detected_language_probability: 0.96,
          duration_ms: 1800,
          inference_ms: 340,
          real_time_factor: 0.189,
          model_id: 'whisper-base-q5_1',
          is_local: true,
          is_blank_or_noise: false,
          segments: [],
          timestamp_utc: new Date().toISOString(),
        } as unknown as T;

      case 'stt_cancel_transcription':
        return true as unknown as T;

      case 'tts_list_voices':
        return [
          {
            id: 'HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens\\MSTTS_V110_enUS_DavidM',
            name: 'Microsoft David',
            language: 'en-US',
            gender: 'Male',
            vendor: 'Microsoft',
            engine: 'Windows OneCore',
            is_english: true,
            is_tamil: false,
          },
          {
            id: 'HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens\\MSTTS_V110_taIN_ValluvarM',
            name: 'Microsoft Valluvar',
            language: 'ta-IN',
            gender: 'Male',
            vendor: 'Microsoft',
            engine: 'Windows OneCore',
            is_english: false,
            is_tamil: true,
          },
        ] as unknown as T;

      case 'tts_get_status':
        return {
          state: 'idle',
          enabled: true,
          active_utterance_id: null,
          active_voice_id: null,
          active_voice_name: null,
          active_language: null,
          queued_count: 0,
          max_queue_capacity: 8,
          progress_pct: 0,
          playback_device_name: 'Default Speaker (Simulated Fallback)',
          output_available: true,
          english_voice_available: true,
          tamil_voice_available: true,
          installed_voice_count: 2,
          config: {
            enabled: true,
            voice_id: null,
            language: 'auto',
            rate: 0,
            volume: 90,
          },
          last_error: null,
          last_synthesis_ms: null,
          last_audio_duration_ms: null,
        } as unknown as T;

      case 'tts_speak': {
        const raw = ((args?.text as string) || '').trim();
        if (!raw) {
          throw new Error('[TTS_SPEAK_ERROR] Cannot synthesize empty text.');
        }
        const hasTamil = /[\u0B80-\u0BFF]/.test(raw);
        return {
          utterance_id: 'tts-sim-' + Date.now(),
          queue_position: 1,
          resolved_voice_id: hasTamil
            ? 'HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens\\MSTTS_V110_taIN_ValluvarM'
            : 'HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens\\MSTTS_V110_enUS_DavidM',
          resolved_voice_name: hasTamil ? 'Microsoft Valluvar' : 'Microsoft David',
          resolved_language: hasTamil ? 'ta-IN' : 'en-US',
        } as unknown as T;
      }

      case 'tts_stop':
        return {
          state: 'idle',
          enabled: true,
          active_utterance_id: null,
          active_voice_id: null,
          active_voice_name: null,
          active_language: null,
          queued_count: 0,
          max_queue_capacity: 8,
          progress_pct: 0,
          playback_device_name: 'Default Speaker (Simulated Fallback)',
          output_available: true,
          english_voice_available: true,
          tamil_voice_available: true,
          installed_voice_count: 2,
          config: {
            enabled: true,
            voice_id: null,
            language: 'auto',
            rate: 0,
            volume: 90,
          },
          last_error: null,
          last_synthesis_ms: null,
          last_audio_duration_ms: null,
        } as unknown as T;

      case 'tts_pause':
        return {
          state: 'paused',
          enabled: true,
          active_utterance_id: 'tts-sim-active',
          active_voice_id: 'MSTTS_V110_enUS_DavidM',
          active_voice_name: 'Microsoft David',
          active_language: 'en-US',
          queued_count: 0,
          max_queue_capacity: 8,
          progress_pct: 42,
          playback_device_name: 'Default Speaker (Simulated Fallback)',
          output_available: true,
          english_voice_available: true,
          tamil_voice_available: true,
          installed_voice_count: 2,
          config: {
            enabled: true,
            voice_id: null,
            language: 'auto',
            rate: 0,
            volume: 90,
          },
          last_error: null,
          last_synthesis_ms: 45,
          last_audio_duration_ms: 2100,
        } as unknown as T;

      case 'tts_resume':
        return {
          state: 'speaking',
          enabled: true,
          active_utterance_id: 'tts-sim-active',
          active_voice_id: 'MSTTS_V110_enUS_DavidM',
          active_voice_name: 'Microsoft David',
          active_language: 'en-US',
          queued_count: 0,
          max_queue_capacity: 8,
          progress_pct: 45,
          playback_device_name: 'Default Speaker (Simulated Fallback)',
          output_available: true,
          english_voice_available: true,
          tamil_voice_available: true,
          installed_voice_count: 2,
          config: {
            enabled: true,
            voice_id: null,
            language: 'auto',
            rate: 0,
            volume: 90,
          },
          last_error: null,
          last_synthesis_ms: 45,
          last_audio_duration_ms: 2100,
        } as unknown as T;

      case 'tts_clear_queue':
        return 0 as unknown as T;

      case 'tts_update_config': {
        const rate = Math.max(-5, Math.min(5, Number(args?.rate ?? 0)));
        const volume = Math.max(0, Math.min(100, Number(args?.volume ?? 90)));
        return {
          enabled: args?.enabled !== null && args?.enabled !== undefined ? Boolean(args.enabled) : true,
          voice_id: args?.clearVoiceOverride ? null : ((args?.voiceId as string | null) ?? null),
          language: ((args?.language as TtsLanguage) || 'auto'),
          rate,
          volume,
        } as unknown as T;
      }

      case 'conversation_start':
        return {
          state: 'listening',
          is_active: true,
          audio_state: 'listening',
          tts_state: 'idle',
          stt_state: 'ready',
          barge_in_enabled: true,
          barge_in_sensitivity: 0.55,
          environment_mode: 'headset',
          interruption_count: 0,
          false_trigger_suppressed_count: 0,
          last_interruption_latency_ms: null,
          last_interruption_text: null,
          last_transcript: null,
          last_error: null,
          listening_resumed: true,
          stt_timeout_ms: 20000,
        } as unknown as T;

      case 'conversation_stop':
      case 'conversation_get_status':
      case 'conversation_clear_error':
        return {
          state: 'idle',
          is_active: false,
          audio_state: 'idle',
          tts_state: 'idle',
          stt_state: 'ready',
          barge_in_enabled: true,
          barge_in_sensitivity: 0.55,
          environment_mode: 'headset',
          interruption_count: 0,
          false_trigger_suppressed_count: 0,
          last_interruption_latency_ms: null,
          last_interruption_text: null,
          last_transcript: null,
          last_error: null,
          listening_resumed: false,
          stt_timeout_ms: 20000,
        } as unknown as T;

      case 'conversation_interrupt':
        return {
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
          last_interruption_latency_ms: 42,
          last_interruption_text: null,
          last_transcript: null,
          last_error: null,
          listening_resumed: true,
          stt_timeout_ms: 20000,
        } as unknown as T;

      case 'conversation_update_barge_in_config':
        return {
          state: 'idle',
          is_active: false,
          audio_state: 'idle',
          tts_state: 'idle',
          stt_state: 'ready',
          barge_in_enabled: args?.enabled !== null && args?.enabled !== undefined ? Boolean(args.enabled) : true,
          barge_in_sensitivity: Math.max(0, Math.min(1, Number(args?.sensitivity ?? 0.55))),
          environment_mode: (args?.environmentMode === 'speaker' ? 'speaker' : 'headset') as BargeInEnvironmentMode,
          interruption_count: 0,
          false_trigger_suppressed_count: 0,
          last_interruption_latency_ms: null,
          last_interruption_text: null,
          last_transcript: null,
          last_error: null,
          listening_resumed: false,
          stt_timeout_ms: 20000,
          auto_voice_reply: this.fallbackState.autoVoiceReply,
          active_conversation_id: 'conv-default',
          last_ai_reply: null,
          voice_turn_count: 0,
        } as unknown as T;

      case 'cancel_ai_generation':
        return true as unknown as T;

      case 'assistant_set_voice_auto_reply': {
        this.fallbackState.autoVoiceReply = Boolean(args?.enabled ?? true);
        return {
          ...this.fallbackHandler<ConversationStatus>('conversation_get_status'),
          auto_voice_reply: this.fallbackState.autoVoiceReply,
        } as unknown as T;
      }

      case 'assistant_set_active_conversation':
        return {
          ...this.fallbackHandler<ConversationStatus>('conversation_get_status'),
          active_conversation_id: (args?.conversationId as string | null) ?? null,
        } as unknown as T;

      case 'assistant_list_tasks': {
        const filter = (args?.status as string | null)?.toLowerCase();
        const items = filter
          ? this.fallbackState.tasks.filter((t) => t.status === filter)
          : this.fallbackState.tasks;
        return [...items] as unknown as T;
      }

      case 'assistant_create_task': {
        const now = new Date().toISOString();
        const task: AssistantTask = {
          task_id: 'tsk-' + Date.now(),
          title: String(args?.title || ''),
          notes: String(args?.notes || ''),
          status: 'pending',
          priority: String(args?.priority || 'normal'),
          due_at: (args?.dueAt as string | null) ?? null,
          source: 'ui',
          created_at: now,
          updated_at: now,
        };
        this.fallbackState.tasks.unshift(task);
        return task as unknown as T;
      }

      case 'assistant_update_task_status': {
        const id = String(args?.taskId || '');
        const status = String(args?.status || 'completed');
        const found = this.fallbackState.tasks.find((t) => t.task_id === id);
        if (found) {
          found.status = status;
          found.updated_at = new Date().toISOString();
          return { ...found } as unknown as T;
        }
        throw new Error(`[STORAGE_ERROR] Task ${id} not found`);
      }

      case 'assistant_delete_task': {
        const id = String(args?.taskId || '');
        this.fallbackState.tasks = this.fallbackState.tasks.filter((t) => t.task_id !== id);
        return undefined as unknown as T;
      }

      case 'assistant_list_memories': {
        const q = ((args?.query as string | null) || '').toLowerCase().trim();
        const items = q
          ? this.fallbackState.memories.filter(
              (m) =>
                m.title.toLowerCase().includes(q) ||
                m.content.toLowerCase().includes(q) ||
                m.tags.toLowerCase().includes(q)
            )
          : this.fallbackState.memories;
        return [...items] as unknown as T;
      }

      case 'assistant_add_memory': {
        const content = String(args?.content || '').trim();
        const title = String(args?.title || content.slice(0, 60));
        const now = new Date().toISOString();
        const entry: MemoryEntry = {
          memory_id: 'mem-' + Date.now(),
          category: String(args?.category || 'note'),
          title,
          content,
          tags: String(args?.tags || ''),
          created_at: now,
          updated_at: now,
        };
        this.fallbackState.memories.unshift(entry);
        return entry as unknown as T;
      }

      case 'assistant_delete_memory': {
        const id = String(args?.memoryId || '');
        this.fallbackState.memories = this.fallbackState.memories.filter((m) => m.memory_id !== id);
        return undefined as unknown as T;
      }

      case 'assistant_list_approved_roots':
        return [...this.fallbackState.roots] as unknown as T;

      case 'assistant_add_approved_root': {
        const path = String(args?.path || '').trim();
        const root: ApprovedRoot = {
          root_id: 'rt-' + Date.now(),
          path,
          label: String(args?.label || path.split(/[\\/]/).pop() || 'Folder'),
          added_at: new Date().toISOString(),
        };
        this.fallbackState.roots.unshift(root);
        return root as unknown as T;
      }

      case 'assistant_remove_approved_root': {
        const id = String(args?.rootId || '');
        this.fallbackState.roots = this.fallbackState.roots.filter((r) => r.root_id !== id);
        return undefined as unknown as T;
      }

      case 'assistant_search_files':
        return [] as unknown as T;

      case 'assistant_summarize_file':
        return {
          path: String(args?.path || ''),
          file_name: String(args?.path || 'document.txt').split(/[\\/]/).pop() || 'document.txt',
          size_bytes: 1280,
          line_count: 32,
          summary: 'Simulated offline document summary.',
          preview: 'Document preview content...',
          used_llm: false,
        } as unknown as T;

      case 'assistant_open_approved_path':
        return String(args?.target || '') as unknown as T;

      case 'assistant_get_windows_overview':
        return {
          os_name: 'Windows (x86_64)',
          hostname: 'NEXORA-WIN11',
          cpu_usage_pct: 11.4,
          logical_processors: 4,
          ram_total_mb: 9910,
          ram_used_mb: 3420,
          ram_free_mb: 6490,
          ram_pressure_pct: 34.5,
          uptime_seconds: 640,
          system_drive_free_gb: 118.4,
          system_drive_total_gb: 476.0,
          volume_percent: this.fallbackState.volume.percent,
          volume_muted: this.fallbackState.volume.muted,
        } as unknown as T;

      case 'assistant_list_app_catalog':
        return [
          { id: 'notepad', display_name: 'Notepad', aliases: ['notepad'], target: 'C:\\Windows\\System32\\notepad.exe', is_uri: false, available: true },
          { id: 'calculator', display_name: 'Calculator', aliases: ['calc', 'calculator'], target: 'C:\\Windows\\System32\\calc.exe', is_uri: false, available: true },
          { id: 'explorer', display_name: 'File Explorer', aliases: ['explorer', 'files'], target: 'C:\\Windows\\explorer.exe', is_uri: false, available: true },
          { id: 'taskmgr', display_name: 'Task Manager', aliases: ['task manager'], target: 'C:\\Windows\\System32\\Taskmgr.exe', is_uri: false, available: true },
          { id: 'settings', display_name: 'Windows Settings', aliases: ['settings'], target: 'ms-settings:', is_uri: true, available: true },
        ] as unknown as T;

      case 'assistant_launch_app': {
        const q = String(args?.appIdOrQuery || 'notepad');
        return {
          id: q,
          display_name: q.charAt(0).toUpperCase() + q.slice(1),
          aliases: [q],
          target: q,
          is_uri: false,
          available: true,
        } as unknown as T;
      }

      case 'assistant_control_volume': {
        const act = String(args?.action || 'get');
        const val = Number(args?.value ?? 50);
        if (act === 'set') this.fallbackState.volume.percent = Math.max(0, Math.min(100, val));
        if (act === 'up') this.fallbackState.volume.percent = Math.min(100, this.fallbackState.volume.percent + (Number(args?.value ?? 10)));
        if (act === 'down') this.fallbackState.volume.percent = Math.max(0, this.fallbackState.volume.percent - (Number(args?.value ?? 10)));
        if (act === 'mute') this.fallbackState.volume.muted = true;
        if (act === 'unmute') this.fallbackState.volume.muted = false;
        return { ...this.fallbackState.volume } as unknown as T;
      }

      case 'assistant_list_pending_confirmations':
        return [...this.fallbackState.pending] as unknown as T;

      case 'assistant_resolve_confirmation': {
        const approve = Boolean(args?.approve);
        this.fallbackState.pending = [];
        return {
          action_id: String(args?.actionId || 'act-sim-' + Date.now()),
          intent_kind: 'safe_system_op',
          summary: approve ? 'Confirmed sensitive action' : 'Cancelled sensitive action',
          status: approve ? 'completed' : 'cancelled',
          detail_json: '{}',
          requires_confirmation: true,
          created_at: new Date().toISOString(),
        } as unknown as T;
      }

      case 'assistant_list_actions':
        return [...this.fallbackState.actions] as unknown as T;

      case 'assistant_search_knowledge': {
        const q = String(args?.query || '').toLowerCase();
        return {
          query: String(args?.query || ''),
          memories: this.fallbackState.memories.filter((m) => m.content.toLowerCase().includes(q) || m.title.toLowerCase().includes(q)),
          tasks: this.fallbackState.tasks.filter((t) => t.title.toLowerCase().includes(q)),
          messages: [],
          files: [],
        } as unknown as T;
      }

      default:
        return {} as T;
    }
  }
}
