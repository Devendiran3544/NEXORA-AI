import { describe, it, expect, beforeEach } from 'vitest';
import { useAppStore } from '../store/useAppStore';

describe('NEXORA App Store Unit Tests', () => {
  beforeEach(() => {
    useAppStore.setState({
      activeTab: 'dashboard',
      uiMode: 'fluent_desktop',
      messages: [],
      isThinking: false,
    });
  });

  it('initializes with default dashboard tab and fluent mode', () => {
    const state = useAppStore.getState();
    expect(state.activeTab).toBe('dashboard');
    expect(state.uiMode).toBe('fluent_desktop');
  });

  it('switches UI mode between Fluent Desktop and Futuristic HUD', () => {
    const store = useAppStore.getState();
    store.setUiMode('futuristic_hud');
    expect(useAppStore.getState().uiMode).toBe('futuristic_hud');

    store.setUiMode('fluent_desktop');
    expect(useAppStore.getState().uiMode).toBe('fluent_desktop');
  });

  it('changes active navigation tab', () => {
    const store = useAppStore.getState();
    store.setActiveTab('settings');
    expect(useAppStore.getState().activeTab).toBe('settings');

    store.setActiveTab('chat');
    expect(useAppStore.getState().activeTab).toBe('chat');
  });

  it('appends messages and triggers AI processing', async () => {
    const store = useAppStore.getState();
    await store.sendMessage('Check system status');

    const state = useAppStore.getState();
    expect(state.messages.length).toBeGreaterThanOrEqual(2);
    expect(state.messages[0].role).toBe('user');
    expect(state.messages[0].content).toBe('Check system status');
    expect(state.messages[1].role).toBe('assistant');
  });
});
