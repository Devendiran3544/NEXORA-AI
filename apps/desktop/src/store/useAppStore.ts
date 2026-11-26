import { create } from 'zustand';
import {
  AiStreamChunkEvent,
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
  ConversationTelemetryEvent,
  DocumentSummaryResult,
  FileSearchMatch,
  KnowledgeSearchResult,
  MemoryEntry,
  ModelMetadata,
  ModuleSummary,
  PendingConfirmation,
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
  VolumeState,
  WindowsSystemOverview,
} from '@nexora/shared-types';
import { IpcClient } from '../services/ipcClient';

type AppTab = 'dashboard' | 'workspace' | 'modules' | 'chat' | 'models' | 'settings';

const sharedListeners: Record<
  string,
  {
    count: number;
    unlisten: (() => void) | null;
    pending: Promise<(() => void) | undefined> | null;
  }
> = {};

async function acquireSharedListener(
  key: string,
  register: (listen: typeof import('@tauri-apps/api/event').listen) => Promise<() => void>
): Promise<(() => void) | undefined> {
  if (typeof window === 'undefined' || !window.__TAURI_INTERNALS__) {
    return undefined;
  }
  const slot =
    sharedListeners[key] ??
    (sharedListeners[key] = { count: 0, unlisten: null, pending: null });
  slot.count += 1;

  if (!slot.unlisten && !slot.pending) {
    slot.pending = (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const unlisten = await register(listen);
        slot.unlisten = unlisten;
        return unlisten;
      } catch (err) {
        console.warn(`Tauri listener ${key} not available:`, err);
        return undefined;
      } finally {
        slot.pending = null;
      }
    })();
  }
  if (slot.pending) {
    await slot.pending;
  }

  let released = false;
  return () => {
    if (released) return;
    released = true;
    slot.count = Math.max(0, slot.count - 1);
    if (slot.count === 0 && slot.unlisten) {
      slot.unlisten();
      slot.unlisten = null;
    }
  };
}

interface AppStoreState {
  // Navigation & UI
  activeTab: AppTab;
  uiMode: UiMode;
  setUiMode: (mode: UiMode) => void;
  setActiveTab: (tab: AppTab) => void;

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
  streamingMessage: string | null;
  streamingConversationId: string | null;
  loadConversations: () => Promise<void>;
  selectConversation: (conversationId: string) => Promise<void>;
  createNewConversation: (title?: string, model?: string) => Promise<string>;
  deleteConversation: (conversationId: string) => Promise<void>;
  renameConversation: (conversationId: string, newTitle: string) => Promise<void>;
  exportConversation: (conversationId: string, format: 'json' | 'markdown') => Promise<string>;
  sendMessage: (prompt: string) => Promise<void>;
  stopGeneration: () => void;
  handleAiStreamChunk: (chunk: AiStreamChunkEvent) => void;
  initAiStreamListener: () => Promise<(() => void) | undefined>;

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
  setVoiceAutoReply: (enabled: boolean) => Promise<void>;
  handleConversationTelemetry: (event: ConversationTelemetryEvent) => void;
  initConversationListener: () => Promise<(() => void) | undefined>;

  // Productivity, Memory, Files & Windows Integration
  tasks: AssistantTask[];
  memories: MemoryEntry[];
  approvedRoots: ApprovedRoot[];
  actions: AssistantActionRecord[];
  pendingConfirmations: PendingConfirmation[];
  windowsOverview: WindowsSystemOverview | null;
  appCatalog: AppCatalogEntry[];
  volumeState: VolumeState | null;
  fileSearchResults: FileSearchMatch[];
  lastDocSummary: DocumentSummaryResult | null;
  knowledgeSearchResult: KnowledgeSearchResult | null;
  assistantBusy: boolean;
  assistantError: string | null;
  loadAssistantWorkspace: () => Promise<void>;
  refreshWindowsOverview: () => Promise<void>;
  refreshPendingConfirmations: () => Promise<void>;
  resolveConfirmation: (approve: boolean, actionId?: string | null) => Promise<void>;
  createTask: (
    title: string,
    opts?: { notes?: string; priority?: string; dueAt?: string | null }
  ) => Promise<void>;
  toggleTaskStatus: (task: AssistantTask) => Promise<void>;
  deleteTask: (taskId: string) => Promise<void>;
  addMemory: (
    content: string,
    opts?: { category?: string; title?: string; tags?: string }
  ) => Promise<void>;
  deleteMemory: (memoryId: string) => Promise<void>;
  addApprovedRoot: (path: string, label?: string) => Promise<void>;
  removeApprovedRoot: (rootId: string) => Promise<void>;
  searchFiles: (query: string) => Promise<void>;
  summarizeFile: (path: string) => Promise<void>;
  openApprovedPath: (target: string) => Promise<void>;
  launchApp: (appIdOrQuery: string) => Promise<void>;
  controlVolume: (
    action: 'get' | 'set' | 'up' | 'down' | 'mute' | 'unmute',
    value?: number
  ) => Promise<void>;
  searchKnowledge: (query: string) => Promise<void>;
  clearAssistantError: () => void;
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
  streamingMessage: null,
  streamingConversationId: null,

  // Productivity & Windows Integration state
  tasks: [],
  memories: [],
  approvedRoots: [],
  actions: [],
  pendingConfirmations: [],
  windowsOverview: null,
  appCatalog: [],
  volumeState: null,
  fileSearchResults: [],
  lastDocSummary: null,
  knowledgeSearchResult: null,
  assistantBusy: false,
  assistantError: null,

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
    IpcClient.setActiveAssistantConversation(conversationId).catch(() => {});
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
      source: 'chat',
      timestampUtc: new Date().toISOString(),
    };

    set((state) => ({
      messages: [...state.messages, userMsg],
      isThinking: true,
      streamingMessage: '',
      streamingConversationId: convId,
    }));

    try {
      const response = await IpcClient.sendAiPrompt(prompt, undefined, convId);
      set((state) => {
        const exists = state.messages.some((m) => m.id === response.id);
        return {
          messages: exists ? state.messages : [...state.messages, response],
          isThinking: false,
          streamingMessage: null,
          streamingConversationId: null,
        };
      });
      await get().loadConversations();
      if (response.pendingConfirmation) {
        await get().refreshPendingConfirmations();
      }
      if (response.actionExecuted) {
        get().loadAssistantWorkspace().catch(() => {});
      }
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
        streamingMessage: null,
        streamingConversationId: null,
      }));
    }
  },

  stopGeneration: () => {
    set({ isThinking: false, streamingMessage: null, streamingConversationId: null });
    IpcClient.cancelAiGeneration().catch(() => {});
  },

  handleAiStreamChunk: (chunk: AiStreamChunkEvent) => {
    set((state) => {
      if (!state.isThinking) return state;
      if (
        state.streamingConversationId &&
        chunk.conversationId &&
        state.streamingConversationId !== chunk.conversationId
      ) {
        return state;
      }
      return {
        streamingMessage: (state.streamingMessage || '') + (chunk.delta || ''),
      };
    });
  },

  initAiStreamListener: async () => {
    return acquireSharedListener('ai-stream-chunk', (listen) =>
      listen<AiStreamChunkEvent>('ai-stream-chunk', (event) => {
        get().handleAiStreamChunk(event.payload);
      })
    );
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
    return acquireSharedListener('voice-telemetry', (listen) =>
      listen<VoiceTelemetryEvent>('voice-telemetry', (event) => {
        get().handleVoiceTelemetry(event.payload);
      })
    );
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
    const u1 = await acquireSharedListener('stt-telemetry', (listen) =>
      listen<SttTelemetryEvent>('stt-telemetry', (event) => {
        get().handleSttTelemetry(event.payload);
      })
    );
    const u2 = await acquireSharedListener('stt-download-progress', (listen) =>
      listen<SttDownloadProgress>('stt-download-progress', (event) => {
        get().handleSttDownloadProgress(event.payload);
      })
    );
    if (!u1 && !u2) return undefined;
    return () => {
      u1?.();
      u2?.();
    };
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
    return acquireSharedListener('tts-telemetry', (listen) =>
      listen<TtsTelemetryEvent>('tts-telemetry', (event) => {
        get().handleTtsTelemetry(event.payload);
      })
    );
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

  setVoiceAutoReply: async (enabled: boolean) => {
    try {
      const conversationStatus = await IpcClient.setVoiceAutoReply(enabled);
      set({
        conversationStatus,
        conversationNotice: enabled
          ? 'Automatic voice AI reply enabled'
          : 'Voice AI reply paused (transcription only)',
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ conversationNotice: msg });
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
            ? 'Interrupted speech transcribed — Generating reply'
            : 'Speech transcribed — Generating reply',
        });
        break;
      case 'assistant_reply_ready': {
        const { transcript, reply, status } = event;
        const ts = new Date().toISOString();
        const userVoiceMsg: ChatMessage = {
          id: reply.user_message_id || `usr-voice-${Date.now()}`,
          conversationId: reply.conversation_id,
          role: 'user',
          content: transcript.text,
          source: 'voice',
          timestampUtc: transcript.timestamp_utc || ts,
        };
        const aiVoiceMsg: ChatMessage = {
          id: reply.assistant_message_id || `ast-voice-${Date.now()}`,
          conversationId: reply.conversation_id,
          role: 'assistant',
          content: reply.reply_text,
          spokenSummary: reply.spoken_text,
          actionExecuted: reply.action_executed ?? null,
          source: 'voice',
          timestampUtc: ts,
          routing: {
            provider: reply.provider_id || 'local_sidecar',
            model: reply.model || 'local',
            reason: reply.action_executed
              ? `Executed local action (${reply.action_executed}) from voice command`
              : 'Automatic voice conversation turn',
            isLocal: reply.is_local,
            privacyEnforced: reply.is_local,
          },
        };
        set((state) => {
          const next = [...state.messages];
          if (!next.some((m) => m.id === userVoiceMsg.id)) {
            next.push(userVoiceMsg);
          }
          if (!next.some((m) => m.id === aiVoiceMsg.id)) {
            next.push(aiVoiceMsg);
          }
          return {
            conversationStatus: status,
            lastTranscript: transcript,
            activeConversationId: state.activeConversationId ?? reply.conversation_id,
            messages: next,
            conversationNotice: reply.action_executed
              ? `Action completed: ${reply.action_executed}`
              : 'AI response ready',
          };
        });
        if (reply.action_executed) {
          get().loadAssistantWorkspace().catch(() => {});
        }
        get().refreshPendingConfirmations().catch(() => {});
        break;
      }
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
    return acquireSharedListener('conversation-telemetry', (listen) =>
      listen<ConversationTelemetryEvent>('conversation-telemetry', (event) => {
        get().handleConversationTelemetry(event.payload);
      })
    );
  },

  // --- Productivity, Memory, Files & Windows Integration ---

  loadAssistantWorkspace: async () => {
    set({ assistantBusy: true, assistantError: null });
    const [tasksR, memR, rootsR, actR, pendingR, winR, appsR, volR] = await Promise.allSettled([
      IpcClient.listTasks(),
      IpcClient.listMemories(),
      IpcClient.listApprovedRoots(),
      IpcClient.listAssistantActions(30),
      IpcClient.listPendingConfirmations(),
      IpcClient.getWindowsOverview(),
      IpcClient.listAppCatalog(),
      IpcClient.controlVolume('get'),
    ]);
    set((state) => ({
      tasks: tasksR.status === 'fulfilled' ? tasksR.value : state.tasks,
      memories: memR.status === 'fulfilled' ? memR.value : state.memories,
      approvedRoots: rootsR.status === 'fulfilled' ? rootsR.value : state.approvedRoots,
      actions: actR.status === 'fulfilled' ? actR.value : state.actions,
      pendingConfirmations:
        pendingR.status === 'fulfilled' ? pendingR.value : state.pendingConfirmations,
      windowsOverview: winR.status === 'fulfilled' ? winR.value : state.windowsOverview,
      appCatalog: appsR.status === 'fulfilled' ? appsR.value : state.appCatalog,
      volumeState: volR.status === 'fulfilled' ? volR.value : state.volumeState,
      assistantBusy: false,
    }));
  },

  refreshWindowsOverview: async () => {
    try {
      const windowsOverview = await IpcClient.getWindowsOverview();
      set((state) => ({
        windowsOverview,
        volumeState:
          windowsOverview.volume_percent !== null &&
          windowsOverview.volume_percent !== undefined
            ? {
                percent: windowsOverview.volume_percent,
                muted: Boolean(windowsOverview.volume_muted),
                supported: true,
              }
            : state.volumeState,
      }));
    } catch (err) {
      console.error('Failed refreshing Windows overview:', err);
    }
  },

  refreshPendingConfirmations: async () => {
    try {
      const pendingConfirmations = await IpcClient.listPendingConfirmations();
      set({ pendingConfirmations });
    } catch (err) {
      console.error('Failed refreshing pending confirmations:', err);
    }
  },

  resolveConfirmation: async (approve: boolean, actionId?: string | null) => {
    set({ assistantError: null });
    try {
      const record = await IpcClient.resolveConfirmation(approve, actionId);
      set((state) => ({
        pendingConfirmations: actionId
          ? state.pendingConfirmations.filter((p) => p.action_id !== actionId)
          : [],
        actions: [record, ...state.actions],
        messages: [
          ...state.messages,
          {
            id: `conf-res-${Date.now()}`,
            conversationId: state.activeConversationId || 'default',
            role: 'system',
            content: record.summary,
            timestampUtc: new Date().toISOString(),
          },
        ],
      }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  createTask: async (title, opts) => {
    set({ assistantError: null });
    try {
      const created = await IpcClient.createTask(title, opts);
      set((state) => ({ tasks: [created, ...state.tasks] }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
      throw err;
    }
  },

  toggleTaskStatus: async (task) => {
    const next = task.status === 'completed' ? 'pending' : 'completed';
    try {
      const updated = await IpcClient.updateTaskStatus(task.task_id, next);
      set((state) => ({
        tasks: state.tasks.map((t) => (t.task_id === updated.task_id ? updated : t)),
      }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  deleteTask: async (taskId) => {
    try {
      await IpcClient.deleteTask(taskId);
      set((state) => ({ tasks: state.tasks.filter((t) => t.task_id !== taskId) }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  addMemory: async (content, opts) => {
    set({ assistantError: null });
    try {
      const created = await IpcClient.addMemory(content, opts);
      set((state) => ({ memories: [created, ...state.memories] }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
      throw err;
    }
  },

  deleteMemory: async (memoryId) => {
    try {
      await IpcClient.deleteMemory(memoryId);
      set((state) => ({ memories: state.memories.filter((m) => m.memory_id !== memoryId) }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  addApprovedRoot: async (path, label) => {
    set({ assistantError: null });
    try {
      const root = await IpcClient.addApprovedRoot(path, label);
      set((state) => ({
        approvedRoots: [root, ...state.approvedRoots.filter((r) => r.root_id !== root.root_id)],
      }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
      throw err;
    }
  },

  removeApprovedRoot: async (rootId) => {
    try {
      await IpcClient.removeApprovedRoot(rootId);
      set((state) => ({
        approvedRoots: state.approvedRoots.filter((r) => r.root_id !== rootId),
      }));
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  searchFiles: async (query) => {
    set({ assistantBusy: true, assistantError: null });
    try {
      const fileSearchResults = await IpcClient.searchApprovedFiles(query, 20);
      set({ fileSearchResults, assistantBusy: false });
    } catch (err) {
      set({
        assistantBusy: false,
        assistantError: err instanceof Error ? err.message : String(err),
      });
    }
  },

  summarizeFile: async (path) => {
    set({ assistantBusy: true, assistantError: null });
    try {
      const lastDocSummary = await IpcClient.summarizeApprovedFile(path);
      set({ lastDocSummary, assistantBusy: false });
    } catch (err) {
      set({
        assistantBusy: false,
        assistantError: err instanceof Error ? err.message : String(err),
      });
    }
  },

  openApprovedPath: async (target) => {
    set({ assistantError: null });
    try {
      await IpcClient.openApprovedPath(target);
      const actions = await IpcClient.listAssistantActions(30);
      set({ actions });
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  launchApp: async (appIdOrQuery) => {
    set({ assistantError: null });
    try {
      await IpcClient.launchApp(appIdOrQuery);
      const actions = await IpcClient.listAssistantActions(30);
      set({ actions });
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  controlVolume: async (action, value) => {
    set({ assistantError: null });
    try {
      const volumeState = await IpcClient.controlVolume(action, value);
      set({ volumeState });
      await get().refreshWindowsOverview();
    } catch (err) {
      set({ assistantError: err instanceof Error ? err.message : String(err) });
    }
  },

  searchKnowledge: async (query) => {
    set({ assistantBusy: true, assistantError: null });
    try {
      const knowledgeSearchResult = await IpcClient.searchKnowledge(query);
      set({ knowledgeSearchResult, assistantBusy: false });
    } catch (err) {
      set({
        assistantBusy: false,
        assistantError: err instanceof Error ? err.message : String(err),
      });
    }
  },

  clearAssistantError: () => set({ assistantError: null }),
}));
