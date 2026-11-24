import { create } from 'zustand';
import {
  AppConfig,
  AudioDeviceInfo,
  ChatMessage,
  ConversationSummary,
  ModelMetadata,
  ModuleSummary,
  ProviderHealth,
  ResourceSnapshot,
  RoutingMode,
  StorageUsageReport,
  SystemHealth,
  UiMode,
  VoiceStatus,
  VoiceTelemetryEvent,
} from '@nexora/shared-types';
import { IpcClient } from '../services/ipcClient';

interface AppStoreState {
  // Navigation & UI
  activeTab: 'dashboard' | 'modules' | 'chat' | 'models' | 'settings';
  uiMode: UiMode;
  setUiMode: (mode: UiMode) => void;
  setActiveTab: (tab: 'dashboard' | 'modules' | 'chat' | 'models' | 'settings') => void;

  // Configuration
  config: AppConfig | null;
  loadConfig: () => Promise<void>;
  updateConfig: (newConfig: Partial<AppConfig>) => Promise<void>;

  // System Health & Hardware Telemetry
  health: SystemHealth | null;
  refreshHealth: () => Promise<void>;
  resourceSnapshot: ResourceSnapshot | null;
  refreshResourceSnapshot: () => Promise<void>;

  // Modules
  modules: ModuleSummary[];
  loadModules: () => Promise<void>;
  toggleModule: (id: string, enable: boolean) => Promise<void>;

  // Conversations & Chat
  conversations: ConversationSummary[];
  activeConversationId: string | null;
  messages: ChatMessage[];
  isThinking: boolean;
  loadConversations: () => Promise<void>;
  selectConversation: (conversationId: string) => Promise<void>;
  createNewConversation: (title?: string, model?: string) => Promise<string>;
  deleteConversation: (conversationId: string) => Promise<void>;
  renameConversation: (conversationId: string, newTitle: string) => Promise<void>;
  exportConversation: (conversationId: string, format: 'json' | 'markdown') => Promise<string>;
  sendMessage: (prompt: string) => Promise<void>;
  stopGeneration: () => void;

  // Model Management & Routing
  models: ModelMetadata[];
  storageUsage: StorageUsageReport | null;
  routingMode: RoutingMode;
  providersHealth: ProviderHealth[];
  loadModels: () => Promise<void>;
  activateModel: (modelId: string) => Promise<void>;
  deleteModel: (modelId: string) => Promise<void>;
  loadStorageUsage: () => Promise<void>;
  loadRoutingMode: () => Promise<void>;
  updateRoutingMode: (mode: RoutingMode) => Promise<void>;
  checkProvidersHealth: () => Promise<void>;

  // Voice & Audio Subsystem (Phase 3.2)
  voiceStatus: VoiceStatus | null;
  voiceDevices: AudioDeviceInfo[];
  isVoiceActive: boolean;
  audioLevelDbfs: number;
  isSpeechDetected: boolean;
  rnnoiseEnabled: boolean;
  vadSensitivity: number;
  startVoice: (deviceName?: string) => Promise<void>;
  stopVoice: () => Promise<void>;
  loadVoiceDevices: () => Promise<void>;
  updateVoiceSettings: (rnnoise?: boolean, vadSensitivity?: number) => Promise<void>;
  handleVoiceTelemetry: (event: VoiceTelemetryEvent) => void;
  initVoiceListener: () => Promise<(() => void) | undefined>;
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  activeTab: 'dashboard',
  uiMode: 'fluent_desktop',
  config: null,
  health: null,
  resourceSnapshot: null,
  modules: [],

  // Chat & Conversation state
  conversations: [],
  activeConversationId: null,
  messages: [
    {
      id: 'welcome-1',
      conversationId: 'default',
      role: 'assistant',
      content:
        'Welcome to NEXORA AI. Offline-first local intelligence engine loaded on AMD Ryzen 3 3300U profile. How may I assist your workflow today?',
      timestampUtc: new Date().toISOString(),
      routing: {
        provider: 'local_sidecar',
        model: 'SmolLM2-1.7B-Instruct-Q4',
        reason: 'Local default engine loaded; memory privacy guard active.',
        isLocal: true,
        privacyEnforced: true,
      },
    },
  ],
  isThinking: false,

  // Models & Routing state
  models: [],
  storageUsage: null,
  routingMode: 'auto_hybrid',
  providersHealth: [],

  setUiMode: (uiMode) => {
    set({ uiMode });
    const cfg = get().config;
    if (cfg) {
      get().updateConfig({ uiMode });
    }
  },

  setActiveTab: (activeTab) => set({ activeTab }),

  loadConfig: async () => {
    try {
      const config = await IpcClient.getAppConfig();
      set({ config, uiMode: config.uiMode });
    } catch (err) {
      console.error('Failed to load config:', err);
    }
  },

  updateConfig: async (partial) => {
    const current = get().config;
    if (!current) return;
    const updated: AppConfig = { ...current, ...partial };
    try {
      await IpcClient.saveAppConfig(updated);
      set({ config: updated });
    } catch (err) {
      console.error('Failed to save config:', err);
    }
  },

  refreshHealth: async () => {
    try {
      const health = await IpcClient.getSystemHealth();
      set({ health });
    } catch (err) {
      console.error('Failed to fetch health telemetry:', err);
    }
  },

  refreshResourceSnapshot: async () => {
    try {
      const resourceSnapshot = await IpcClient.getResourceSnapshot();
      set({ resourceSnapshot });
    } catch (err) {
      console.error('Failed to fetch resource snapshot:', err);
    }
  },

  loadModules: async () => {
    try {
      const modules = await IpcClient.listModules();
      set({ modules });
    } catch (err) {
      console.error('Failed to list modules:', err);
    }
  },

  toggleModule: async (id, enable) => {
    try {
      await IpcClient.toggleModule(id, enable);
      await get().loadModules();
    } catch (err) {
      console.error('Failed to toggle module:', err);
    }
  },

  // --- Conversation Management ---

  loadConversations: async () => {
    try {
      const conversations = await IpcClient.listConversations();
      set({ conversations });
      if (conversations.length > 0 && !get().activeConversationId) {
        await get().selectConversation(conversations[0].conversation_id);
      }
    } catch (err) {
      console.error('Failed to list conversations:', err);
    }
  },

  selectConversation: async (conversationId: string) => {
    set({ activeConversationId: conversationId });
    try {
      const messages = await IpcClient.getConversationMessages(conversationId);
      if (messages && messages.length > 0) {
        set({ messages });
      } else {
        set({
          messages: [
            {
              id: `welcome-${conversationId}`,
              conversationId,
              role: 'assistant',
              content: 'Conversation ready. Enter a prompt to begin.',
              timestampUtc: new Date().toISOString(),
            },
          ],
        });
      }
    } catch (err) {
      console.error('Failed to load messages for conversation:', err);
    }
  },

  createNewConversation: async (title = 'New Conversation', model) => {
    try {
      const id = await IpcClient.createConversation(title, model);
      await get().loadConversations();
      await get().selectConversation(id);
      return id;
    } catch (err) {
      console.error('Failed to create conversation:', err);
      return '';
    }
  },

  deleteConversation: async (conversationId: string) => {
    try {
      await IpcClient.deleteConversation(conversationId);
      await get().loadConversations();
      const remaining = get().conversations;
      if (remaining.length > 0) {
        await get().selectConversation(remaining[0].conversation_id);
      } else {
        set({ activeConversationId: null, messages: [] });
      }
    } catch (err) {
      console.error('Failed to delete conversation:', err);
    }
  },

  renameConversation: async (conversationId: string, newTitle: string) => {
    try {
      await IpcClient.renameConversation(conversationId, newTitle);
      await get().loadConversations();
    } catch (err) {
      console.error('Failed to rename conversation:', err);
    }
  },

  exportConversation: async (conversationId: string, format: 'json' | 'markdown') => {
    try {
      return await IpcClient.exportConversation(conversationId, format);
    } catch (err) {
      console.error('Failed to export conversation:', err);
      throw err;
    }
  },

  sendMessage: async (prompt: string) => {
    if (!prompt.trim() || get().isThinking) return;

    let convId = get().activeConversationId;
    if (!convId) {
      convId = await get().createNewConversation('General Chat');
    }

    const userMsg: ChatMessage = {
      id: `usr-${Date.now()}`,
      conversationId: convId,
      role: 'user',
      content: prompt,
      timestampUtc: new Date().toISOString(),
    };

    set((state) => ({
      messages: [...state.messages, userMsg],
      isThinking: true,
    }));

    try {
      const response = await IpcClient.sendAiPrompt(prompt, undefined, convId);
      set((state) => ({
        messages: [...state.messages, response],
        isThinking: false,
      }));
      // Refresh conversations list to update message count and preview
      await get().loadConversations();
    } catch (err: unknown) {
      const errorMsg: ChatMessage = {
        id: `err-${Date.now()}`,
        conversationId: convId,
        role: 'system',
        content: `Error: ${err instanceof Error ? err.message : String(err)}`,
        timestampUtc: new Date().toISOString(),
      };
      set((state) => ({
        messages: [...state.messages, errorMsg],
        isThinking: false,
      }));
    }
  },

  stopGeneration: () => {
    set({ isThinking: false });
  },

  // --- Model Manager & Routing ---

  loadModels: async () => {
    try {
      const models = await IpcClient.listModels();
      set({ models });
    } catch (err) {
      console.error('Failed to list models:', err);
    }
  },

  activateModel: async (modelId: string) => {
    try {
      await IpcClient.setActiveModel(modelId);
      await get().loadModels();
    } catch (err) {
      console.error('Failed to activate model:', err);
      throw err;
    }
  },

  deleteModel: async (modelId: string) => {
    try {
      await IpcClient.removeModel(modelId);
      await get().loadModels();
      await get().loadStorageUsage();
    } catch (err) {
      console.error('Failed to delete model:', err);
      throw err;
    }
  },

  loadStorageUsage: async () => {
    try {
      const storageUsage = await IpcClient.getStorageUsage();
      set({ storageUsage });
    } catch (err) {
      console.error('Failed to load storage usage:', err);
    }
  },

  loadRoutingMode: async () => {
    try {
      const routingMode = await IpcClient.getRoutingMode();
      set({ routingMode });
    } catch (err) {
      console.error('Failed to load routing mode:', err);
    }
  },

  updateRoutingMode: async (mode: RoutingMode) => {
    try {
      await IpcClient.setRoutingMode(mode);
      set({ routingMode: mode });
    } catch (err) {
      console.error('Failed to set routing mode:', err);
    }
  },

  checkProvidersHealth: async () => {
    try {
      const providersHealth = await IpcClient.checkProvidersHealth();
      set({ providersHealth });
    } catch (err) {
      console.error('Failed to check provider health:', err);
    }
  },

  // Voice & Audio Subsystem (Phase 3.2)
  voiceStatus: null,
  voiceDevices: [],
  isVoiceActive: false,
  audioLevelDbfs: -100.0,
  isSpeechDetected: false,
  rnnoiseEnabled: true,
  vadSensitivity: 0.5,

  startVoice: async (deviceName?: string) => {
    try {
      const status = await IpcClient.startVoiceCapture(deviceName);
      set({
        voiceStatus: status,
        isVoiceActive: status.state === 'listening' || status.state === 'speech_detected',
        rnnoiseEnabled: status.rnnoise_enabled,
        vadSensitivity: status.vad_sensitivity,
      });
    } catch (err) {
      console.error('Failed to start voice capture:', err);
      throw err;
    }
  },

  stopVoice: async () => {
    try {
      const status = await IpcClient.stopVoiceCapture();
      set({
        voiceStatus: status,
        isVoiceActive: false,
        isSpeechDetected: false,
        audioLevelDbfs: -100.0,
      });
    } catch (err) {
      console.error('Failed to stop voice capture:', err);
    }
  },

  loadVoiceDevices: async () => {
    try {
      const devices = await IpcClient.listVoiceDevices();
      set({ voiceDevices: devices });
    } catch (err) {
      console.error('Failed to list voice devices:', err);
    }
  },

  updateVoiceSettings: async (rnnoise?: boolean, vadSensitivity?: number) => {
    try {
      const config = await IpcClient.updateVoiceConfig(rnnoise, vadSensitivity);
      set((state) => ({
        rnnoiseEnabled: config.rnnoise_enabled,
        vadSensitivity: config.vad_sensitivity,
        voiceStatus: state.voiceStatus
          ? {
              ...state.voiceStatus,
              rnnoise_enabled: config.rnnoise_enabled,
              vad_sensitivity: config.vad_sensitivity,
            }
          : null,
      }));
    } catch (err) {
      console.error('Failed to update voice config:', err);
    }
  },

  handleVoiceTelemetry: (event: VoiceTelemetryEvent) => {
    set((state) => ({
      audioLevelDbfs: event.audio_level_dbfs,
      isSpeechDetected: event.is_speech,
      isVoiceActive: event.state === 'listening' || event.state === 'speech_detected',
      voiceStatus: state.voiceStatus
        ? {
            ...state.voiceStatus,
            state: event.state,
            is_speech_active: event.is_speech,
            audio_level_dbfs: event.audio_level_dbfs,
          }
        : null,
    }));
  },

  initVoiceListener: async () => {
    if (typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)) {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlisten = await listen<VoiceTelemetryEvent>('voice-telemetry', (event) => {
          get().handleVoiceTelemetry(event.payload);
        });
        return unlisten;
      } catch (err) {
        console.warn('Tauri event listen not available:', err);
      }
    }
    return undefined;
  },
}));
