import { describe, it, expect } from 'vitest';
import { IpcClient } from '../services/ipcClient';

describe('IpcClient Integration Contract Tests', () => {
  it('retrieves system health snapshot with memory and CPU telemetry', async () => {
    const health = await IpcClient.getSystemHealth();
    expect(health).toBeDefined();
    expect(health.cpu).toBeDefined();
    expect(health.memory).toBeDefined();
    expect(health.memory.totalMb).toBeGreaterThan(0);
    expect(health.status).toBe('healthy');
  });

  it('retrieves default app configuration with AMD 3300U limits', async () => {
    const config = await IpcClient.getAppConfig();
    expect(config.version).toBe('0.1.0');
    expect(config.maxCpuInferenceThreads).toBe(3);
    expect(config.memoryCeilingMb).toBe(1500);
    expect(config.uiMode).toBe('fluent_desktop');
  });

  it('lists registered modules', async () => {
    const modules = await IpcClient.listModules();
    expect(Array.isArray(modules)).toBe(true);
    expect(modules.length).toBeGreaterThanOrEqual(2);
    expect(modules[0].manifest.id).toContain('nexora.');
  });

  it('sends AI prompt and returns structured chat message', async () => {
    const response = await IpcClient.sendAiPrompt('Test telemetry inquiry');
    expect(response).toBeDefined();
    expect(response.role).toBe('assistant');
    expect(response.content).toContain('NEXORA Core Engine');
    expect(response.tokensIn).toBeGreaterThan(0);
    expect(response.latencyMs).toBeGreaterThan(0);
  });

  it('lists Phase 2 model catalogue with GGUF specifications', async () => {
    const models = await IpcClient.listModels();
    expect(Array.isArray(models)).toBe(true);
    expect(models.length).toBeGreaterThanOrEqual(3);
    const smol = models.find((m) => m.id === 'smollm2-1.7b-instruct-q4');
    expect(smol).toBeDefined();
    expect(smol?.quantization).toBe('Q4_K_M');
    expect(smol?.format).toBe('GGUF');
    expect(smol?.sha256).toBeDefined();
  });

  it('retrieves model storage pool usage', async () => {
    const storage = await IpcClient.getStorageUsage();
    expect(storage).toBeDefined();
    expect(storage.total_models_installed).toBeGreaterThanOrEqual(0);
    expect(storage.storage_used_mb).toBeGreaterThan(0);
  });

  it('retrieves routing mode and provider health', async () => {
    const mode = await IpcClient.getRoutingMode();
    expect(mode).toBe('auto_hybrid');

    const healths = await IpcClient.checkProvidersHealth();
    expect(Array.isArray(healths)).toBe(true);
    expect(healths.length).toBeGreaterThanOrEqual(1);
    const local = healths.find((h) => h.provider_id === 'local_sidecar');
    expect(local?.is_available).toBe(true);
  });

  it('manages conversation lifecycle in IPC layer', async () => {
    const conversations = await IpcClient.listConversations();
    expect(Array.isArray(conversations)).toBe(true);
    expect(conversations.length).toBeGreaterThanOrEqual(1);

    const convId = await IpcClient.createConversation('Test Workspace');
    expect(convId).toBeDefined();
    expect(typeof convId).toBe('string');

    const msgs = await IpcClient.getConversationMessages(convId);
    expect(Array.isArray(msgs)).toBe(true);

    const exported = await IpcClient.exportConversation(convId, 'markdown');
    expect(exported).toContain('# Conversation Export');
  });
});
