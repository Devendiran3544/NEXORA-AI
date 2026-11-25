import { create } from 'zustand';
import {
  AppConfig,
  AudioDeviceInfo,
  BargeInEnvironmentMode,
  ChatMessage,
  ConversationStatus,
  ConversationSummary,
  ConversationTelemetryEvent,
  ModelMetadata,
  ModuleSummary,
  ProviderHealth,
  ResourceSnapshot,
  RoutingMode,
  StorageUsageReport,
  SttDownloadProgress,
  SttLanguage,
  SttModelMetadata,
  SttStatus,
  SttTelemetryEvent,
  SttTranscriptionResult,
  SystemHealth,
  TtsConfig,
  TtsLanguage,
  TtsStatus,
  TtsTelemetryEvent,
  TtsVoiceInfo,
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

  // Offline Speech-to-Text (STT) Subsystem (Phase 3.3)
  sttStatus: SttStatus | null;
  sttModels: SttModelMetadata[];
  sttLanguage: SttLanguage;
  sttDownloadProgress: Record<string, SttDownloadProgress>;
  lastTranscript: SttTranscriptionResult | null;
  sttError: string | null;
  loadSttModels: () => Promise<void>;
  refreshSttStatus: () => Promise<void>;
  loadSttModel: (modelId: string) => Promise<void>;
  unloadSttModel: () => Promise<void>;
  downloadSttModel: (modelId: string) => Promise<void>;
  cancelSttDownload: (modelId: string) => Promise<void>;
  removeSttModel: (modelId: string) => Promise<void>;
  updateSttLanguage: (language: SttLanguage) => Promise<void>;
  cancelSttTranscription: () => Promise<void>;
  handleSttTelemetry: (event: SttTelemetryEvent) => void;
  handleSttDownloadProgress: (progress: SttDownloadProgress) => void;
  clearTranscript: () => void;
  initSttListeners: () => Promise<(() => void) | undefined>;

  // Offline Text-to-Speech (TTS) Subsystem (Phase 3.4)
  ttsStatus: TtsStatus | null;
  ttsVoices: TtsVoiceInfo[];
  ttsConfig: TtsConfig;
  ttsSpeakingProgress: number;
  ttsError: string | null;
  loadTtsVoices: () => Promise<void>;
  refreshTtsStatus: () => Promise<void>;
  speakText: (
    text: string,
    opts?: { voiceId?: string | null; language?: TtsLanguage; interrupt?: boolean }
  ) => Promise<void>;
  stopSpeech: () => Promise<void>;
  pauseSpeech: () => Promise<void>;
  resumeSpeech: () => Promise<void>;
  clearTtsQueue: () => Promise<void>;
  updateTtsConfig: (opts: {
    enabled?: boolean;
    voiceId?: string | null;
    clearVoiceOverride?: boolean;
    language?: TtsLanguage;
    rate?: number;
    volume?: number;
  }) => Promise<void>;
  clearTtsError: () => void;
  handleTtsTelemetry: (event: TtsTelemetryEvent) => void;
  initTtsListener: () => Promise<(() => void) | undefined>;

  // Voice Conversation & Barge-In Subsystem (Phase 3.5)
  conversationStatus: ConversationStatus | null;
  conversationNotice: string | null;
  interruptionBannerMs: number | null;
  lastInterruptionText: string | null;
  startConversation: (deviceName?: string) => Promise<void>;
  stopConversation: () => Promise<void>;
  refreshConversationStatus: () => Promise<void>;
  interruptConversation: () => Promise<void>;
  updateBargeInConfig: (opts: {
    enabled?: boolean;
    sensitivity?: number;
    environmentMode?: BargeInEnvironmentMode;
    echoTailSuppressionMs?: number;
  }) => Promise<void>;
  clearConversationError: () => Promise<void>;
  handleConversationTelemetry: (event: ConversationTelemetryEvent) => void;
  initConversationListener: () => Promise<(() => void) | undefined>;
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

  // Offline Speech-to-Text (STT) Subsystem (Phase 3.3)
  sttStatus: null,
  sttModels: [],
  sttLanguage: 'auto',
  sttDownloadProgress: {},
  lastTranscript: null,
  sttError: null,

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

  conversationStatus: null,
  conversationNotice: null,
  interruptionBannerMs: null,
  lastInterruptionText: null,

  loadSttModels: async () => {
    try {
      const sttModels = await IpcClient.listSttModels();
      set({ sttModels });
    } catch (err) {
      console.error('Failed to list STT models:', err);
    }
  },

  refreshSttStatus: async () => {
    try {
      const sttStatus = await IpcClient.getSttStatus();
      set({
        sttStatus,
        sttLanguage: sttStatus.language,
        sttError: sttStatus.last_error || null,
      });
    } catch (err) {
      console.error('Failed to fetch STT status:', err);
    }
  },

  loadSttModel: async (modelId: string) => {
    set({ sttError: null });
    try {
      const sttStatus = await IpcClient.loadSttModel(modelId);
      set({ sttStatus, sttError: null });
      await get().loadSttModels();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ sttError: msg });
      throw err;
    }
  },

  unloadSttModel: async () => {
    set({ sttError: null });
    try {
      const sttStatus = await IpcClient.unloadSttModel();
      set({ sttStatus });
      await get().loadSttModels();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ sttError: msg });
    }
  },

  downloadSttModel: async (modelId: string) => {
    set((state) => ({
      sttError: null,
      sttDownloadProgress: {
        ...state.sttDownloadProgress,
        [modelId]: {
          model_id: modelId,
          bytes_downloaded: 0,
          total_bytes: 0,
          percent: 0,
          speed_bytes_per_sec: 0,
          eta_seconds: 0,
          status: 'downloading',
          error_message: null,
        },
      },
    }));

    try {
      await IpcClient.downloadSttModel(modelId);
      set((state) => {
        const existing = state.sttDownloadProgress[modelId];
        return {
          sttDownloadProgress: {
            ...state.sttDownloadProgress,
            [modelId]: {
              ...(existing || {
                model_id: modelId,
                bytes_downloaded: 0,
                total_bytes: 0,
                speed_bytes_per_sec: 0,
                eta_seconds: 0,
              }),
              percent: 100,
              status: 'completed',
              error_message: null,
            },
          },
        };
      });
      await get().loadSttModels();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set((state) => ({
        sttError: msg,
        sttDownloadProgress: {
          ...state.sttDownloadProgress,
          [modelId]: {
            ...(state.sttDownloadProgress[modelId] || {
              model_id: modelId,
              bytes_downloaded: 0,
              total_bytes: 0,
              percent: 0,
              speed_bytes_per_sec: 0,
              eta_seconds: 0,
            }),
            status: 'failed',
            error_message: msg,
          },
        },
      }));
      throw err;
    }
  },

  cancelSttDownload: async (modelId: string) => {
    try {
      await IpcClient.cancelSttDownload(modelId);
      set((state) => ({
        sttDownloadProgress: {
          ...state.sttDownloadProgress,
          [modelId]: {
            ...(state.sttDownloadProgress[modelId] || {
              model_id: modelId,
              bytes_downloaded: 0,
              total_bytes: 0,
              percent: 0,
              speed_bytes_per_sec: 0,
              eta_seconds: 0,
            }),
            status: 'cancelled',
          },
        },
      }));
    } catch (err) {
      console.error('Failed cancelling STT download:', err);
    }
  },

  removeSttModel: async (modelId: string) => {
    set({ sttError: null });
    try {
      await IpcClient.removeSttModel(modelId);
      await get().loadSttModels();
      await get().refreshSttStatus();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ sttError: msg });
      throw err;
    }
  },

  updateSttLanguage: async (language: SttLanguage) => {
    try {
      const whisperLang =
        language === 'english' ? 'en' : language === 'tamil' ? 'ta' : 'auto';
      const cfg = await IpcClient.updateSttConfig({ language: whisperLang });
      set((state) => ({
        sttLanguage: cfg.language,
        sttStatus: state.sttStatus ? { ...state.sttStatus, language: cfg.language } : null,
      }));
    } catch (err) {
      console.error('Failed updating STT language:', err);
    }
  },

  cancelSttTranscription: async () => {
    try {
      await IpcClient.cancelSttTranscription();
      await get().refreshSttStatus();
    } catch (err) {
      console.error('Failed cancelling transcription:', err);
    }
  },

  handleSttTelemetry: (event: SttTelemetryEvent) => {
    set((state) => ({
      sttStatus: event.status,
      sttLanguage: event.status.language,
      sttError: event.status.last_error || null,
      lastTranscript: event.result ? event.result : state.lastTranscript,
    }));
  },

  handleSttDownloadProgress: (progress: SttDownloadProgress) => {
    set((state) => ({
      sttDownloadProgress: {
        ...state.sttDownloadProgress,
        [progress.model_id]: progress,
      },
    }));
  },

  clearTranscript: () => set({ lastTranscript: null, sttError: null }),

  initSttListeners: async () => {
    if (typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)) {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlistenTel = await listen<SttTelemetryEvent>('stt-telemetry', (event) => {
          get().handleSttTelemetry(event.payload);
        });
        const unlistenDl = await listen<SttDownloadProgress>('stt-download-progress', (event) => {
          get().handleSttDownloadProgress(event.payload);
        });
        return () => {
          unlistenTel();
          unlistenDl();
        };
      } catch (err) {
        console.warn('Tauri STT listeners not available:', err);
      }
    }
    return undefined;
  },

  loadTtsVoices: async () => {
    try {
      const ttsVoices = await IpcClient.listTtsVoices();
      set({ ttsVoices });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
    }
  },

  refreshTtsStatus: async () => {
    try {
      const ttsStatus = await IpcClient.getTtsStatus();
      set({
        ttsStatus,
        ttsConfig: ttsStatus.config,
        ttsSpeakingProgress: ttsStatus.progress_pct,
        ttsError: ttsStatus.last_error || null,
      });
    } catch (err) {
      console.error('Failed to fetch TTS status:', err);
    }
  },

  speakText: async (text, opts) => {
    set({ ttsError: null });
    try {
      await IpcClient.speakTts({
        text,
        voiceId: opts?.voiceId,
        language: opts?.language,
        interrupt: opts?.interrupt,
      });
      await get().refreshTtsStatus();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
      throw err;
    }
  },

  stopSpeech: async () => {
    try {
      const ttsStatus = await IpcClient.stopTts();
      set({ ttsStatus, ttsSpeakingProgress: 0, ttsError: null });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
    }
  },

  pauseSpeech: async () => {
    try {
      const ttsStatus = await IpcClient.pauseTts();
      set({ ttsStatus });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
    }
  },

  resumeSpeech: async () => {
    try {
      const ttsStatus = await IpcClient.resumeTts();
      set({ ttsStatus });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
    }
  },

  clearTtsQueue: async () => {
    try {
      await IpcClient.clearTtsQueue();
      await get().refreshTtsStatus();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
    }
  },

  updateTtsConfig: async (opts) => {
    set({ ttsError: null });
    try {
      const ttsConfig = await IpcClient.updateTtsConfig(opts);
      set((state) => ({
        ttsConfig,
        ttsStatus: state.ttsStatus
          ? { ...state.ttsStatus, config: ttsConfig, enabled: ttsConfig.enabled }
          : null,
      }));
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ ttsError: msg });
      throw err;
    }
  },

  clearTtsError: () => set({ ttsError: null }),

  handleTtsTelemetry: (event: TtsTelemetryEvent) => {
    switch (event.type) {
      case 'state_changed':
        set({
          ttsStatus: event.status,
          ttsConfig: event.status.config,
          ttsSpeakingProgress: event.status.progress_pct,
          ttsError: event.status.last_error || null,
        });
        break;
      case 'voice_list_updated':
        set({ ttsVoices: event.voices });
        break;
      case 'playback_progress':
        set((state) => ({
          ttsSpeakingProgress: event.progress_pct,
          ttsStatus: state.ttsStatus
            ? {
                ...state.ttsStatus,
                state: event.state,
                progress_pct: event.progress_pct,
              }
            : null,
        }));
        break;
      case 'playback_completed':
        set((state) => ({
          ttsSpeakingProgress: 0,
          ttsStatus: state.ttsStatus
            ? {
                ...state.ttsStatus,
                state: 'idle',
                progress_pct: 0,
                last_synthesis_ms: event.synthesis_ms,
                last_audio_duration_ms: event.duration_ms,
              }
            : null,
        }));
        break;
      case 'error':
        set({
          ttsError: event.message,
          ttsStatus: event.status,
          ttsSpeakingProgress: 0,
        });
        break;
    }
  },

  initTtsListener: async () => {
    if (typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)) {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlisten = await listen<TtsTelemetryEvent>('tts-telemetry', (event) => {
          get().handleTtsTelemetry(event.payload);
        });
        return unlisten;
      } catch (err) {
        console.warn('Tauri TTS listener not available:', err);
      }
    }
    return undefined;
  },

  startConversation: async (deviceName?: string) => {
    try {
      const conversationStatus = await IpcClient.startConversation(deviceName);
      set({
        conversationStatus,
        isVoiceActive: conversationStatus.is_active,
        conversationNotice: 'Listening with Barge-In armed',
        interruptionBannerMs: null,
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ conversationNotice: msg });
      throw err;
    }
  },

  stopConversation: async () => {
    try {
      const conversationStatus = await IpcClient.stopConversation();
      set({
        conversationStatus,
        isVoiceActive: false,
        isSpeechDetected: false,
        conversationNotice: 'Voice conversation stopped / cancelled',
        ttsSpeakingProgress: 0,
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ conversationNotice: msg });
    }
  },

  refreshConversationStatus: async () => {
    try {
      const conversationStatus = await IpcClient.getConversationStatus();
      set({
        conversationStatus,
        isVoiceActive: conversationStatus.is_active || conversationStatus.audio_state === 'listening' || conversationStatus.audio_state === 'speech_detected',
        lastInterruptionText: conversationStatus.last_interruption_text || null,
      });
    } catch (err) {
      console.error('Failed fetching conversation status:', err);
    }
  },

  interruptConversation: async () => {
    try {
      const conversationStatus = await IpcClient.interruptConversation();
      set({
        conversationStatus,
        interruptionBannerMs: conversationStatus.last_interruption_latency_ms ?? 0,
        conversationNotice: 'User interruption detected — TTS stopped',
        ttsSpeakingProgress: 0,
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ conversationNotice: msg });
    }
  },

  updateBargeInConfig: async (opts) => {
    try {
      const conversationStatus = await IpcClient.updateBargeInConfig(opts);
      set({ conversationStatus });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ conversationNotice: msg });
    }
  },

  clearConversationError: async () => {
    try {
      const conversationStatus = await IpcClient.clearConversationError();
      set({ conversationStatus, conversationNotice: null });
    } catch (err) {
      console.error('Failed clearing conversation error:', err);
    }
  },

  handleConversationTelemetry: (event: ConversationTelemetryEvent) => {
    switch (event.type) {
      case 'state_changed':
        set((state) => ({
          conversationStatus: event.status,
          isVoiceActive:
            event.status.is_active ||
            event.status.audio_state === 'listening' ||
            event.status.audio_state === 'speech_detected',
          conversationNotice: event.reason,
          lastInterruptionText:
            event.status.last_interruption_text ?? state.lastInterruptionText,
        }));
        break;
      case 'interruption_detected':
        set({
          conversationStatus: event.status,
          interruptionBannerMs: event.tts_cancel_latency_ms,
          conversationNotice: `User interruption detected (TTS cancelled in ${event.tts_cancel_latency_ms}ms)`,
          ttsSpeakingProgress: 0,
        });
        break;
      case 'speech_processed':
        set({
          conversationStatus: event.status,
          lastTranscript: event.result,
          lastInterruptionText: event.was_interruption
            ? event.result.text
            : event.status.last_interruption_text ?? null,
          conversationNotice: event.was_interruption
            ? 'Interrupted speech transcribed — Listening resumed'
            : 'Speech transcribed — Listening resumed',
        });
        break;
      case 'recovered':
        set({
          conversationStatus: event.status,
          conversationNotice: event.message,
        });
        break;
      case 'error':
        set({
          conversationStatus: event.status,
          conversationNotice: event.message,
        });
        break;
    }
  },

  initConversationListener: async () => {
    if (typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)) {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlisten = await listen<ConversationTelemetryEvent>(
          'conversation-telemetry',
          (event) => {
            get().handleConversationTelemetry(event.payload);
          }
        );
        return unlisten;
      } catch (err) {
        console.warn('Tauri conversation listener not available:', err);
      }
    }
    return undefined;
  },
}));
