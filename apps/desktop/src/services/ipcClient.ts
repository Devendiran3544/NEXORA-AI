import {
  AppConfig,
  AudioDeviceInfo,
  ChatMessage,
  ConversationSummary,
  CredentialStatus,
  IpcResponse,
  ModelMetadata,
  ModuleSummary,
  ProviderHealth,
  ResourceSnapshot,
  RoutingMode,
  StorageUsageReport,
  SystemHealth,
  VoiceConfig,
  VoiceStatus,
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
    return this.invoke<SystemHealth>('get_system_health');
  }

  public static async getAppConfig(): Promise<AppConfig> {
    return this.invoke<AppConfig>('get_app_config');
  }

  public static async saveAppConfig(config: AppConfig): Promise<void> {
    return this.invoke<void>('save_app_config', { config });
  }

  public static async listModules(): Promise<ModuleSummary[]> {
    return this.invoke<ModuleSummary[]>('list_modules');
  }

  public static async toggleModule(moduleId: string, enable: boolean): Promise<void> {
    return this.invoke<void>('toggle_module', { moduleId, enable });
  }

  // --- Security & Windows Credential Manager ---

  public static async storeCredential(providerId: string, apiKey: string): Promise<void> {
    return this.invoke<void>('store_credential', { providerId, apiKey });
  }

  public static async checkCredentialStatus(providerId: string): Promise<CredentialStatus> {
    return this.invoke<CredentialStatus>('check_credential_status', { providerId });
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

      default:
        return {} as T;
    }
  }
}
