import { create } from 'zustand';
import {
  AppConfig,
  ChatMessage,
  ModuleSummary,
  SystemHealth,
  UiMode,
} from '@nexora/shared-types';
import { IpcClient } from '../services/ipcClient';

interface AppStoreState {
  // Navigation & UI
  activeTab: 'dashboard' | 'modules' | 'chat' | 'settings';
  uiMode: UiMode;
  setUiMode: (mode: UiMode) => void;
  setActiveTab: (tab: 'dashboard' | 'modules' | 'chat' | 'settings') => void;

  // Configuration
  config: AppConfig | null;
  loadConfig: () => Promise<void>;
  updateConfig: (newConfig: Partial<AppConfig>) => Promise<void>;

  // System Health
  health: SystemHealth | null;
  refreshHealth: () => Promise<void>;

  // Modules
  modules: ModuleSummary[];
  loadModules: () => Promise<void>;
  toggleModule: (id: string, enable: boolean) => Promise<void>;

  // Chat & AI Interactions
  messages: ChatMessage[];
  isThinking: boolean;
  sendMessage: (prompt: string) => Promise<void>;
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  activeTab: 'dashboard',
  uiMode: 'fluent_desktop',
  config: null,
  health: null,
  modules: [],
  messages: [
    {
      id: 'welcome-1',
      conversationId: 'main',
      role: 'assistant',
      content:
        'Welcome to NEXORA AI. Offline-first intelligence initialized on Windows 11. How may I assist your workflow?',
      timestampUtc: new Date().toISOString(),
    },
  ],
  isThinking: false,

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

  sendMessage: async (prompt) => {
    if (!prompt.trim() || get().isThinking) return;

    const userMsg: ChatMessage = {
      id: `usr-${Date.now()}`,
      conversationId: 'main',
      role: 'user',
      content: prompt,
      timestampUtc: new Date().toISOString(),
    };

    set((state) => ({
      messages: [...state.messages, userMsg],
      isThinking: true,
    }));

    try {
      const response = await IpcClient.sendAiPrompt(prompt);
      set((state) => ({
        messages: [...state.messages, response],
        isThinking: false,
      }));
    } catch (err: unknown) {
      const errorMsg: ChatMessage = {
        id: `err-${Date.now()}`,
        conversationId: 'main',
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
}));
