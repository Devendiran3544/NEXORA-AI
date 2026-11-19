import {
  AppConfig,
  ChatMessage,
  CredentialStatus,
  IpcResponse,
  ModuleSummary,
  SystemHealth,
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

  public static async storeCredential(providerId: string, apiKey: string): Promise<void> {
    return this.invoke<void>('store_credential', { providerId, apiKey });
  }

  public static async checkCredentialStatus(providerId: string): Promise<CredentialStatus> {
    return this.invoke<CredentialStatus>('check_credential_status', { providerId });
  }

  public static async sendAiPrompt(prompt: string, model?: string): Promise<ChatMessage> {
    return this.invoke<ChatMessage>('send_ai_prompt', { prompt, model });
  }

  private static fallbackHandler<T>(command: string, args?: Record<string, unknown>): T {
    switch (command) {
      case 'get_system_health':
        return {
          status: 'healthy',
          cpu: { usagePct: 8.5, coreCount: 4, logicalProcessors: 4 },
          memory: { totalMb: 9910, usedMb: 3420, freeMb: 6490, pressurePct: 34.5 },
          uptimeSeconds: 120,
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
          conversationId: 'default-conv',
          role: 'assistant',
          content: `[NEXORA Core Engine] Verified query: "${prompt}". Local model ready on AMD Ryzen 3 3300U profile.`,
          timestampUtc: new Date().toISOString(),
          tokensIn: prompt.split(' ').length,
          tokensOut: 22,
          latencyMs: 145,
        } as unknown as T;
      }

      default:
        return {} as T;
    }
  }
}
