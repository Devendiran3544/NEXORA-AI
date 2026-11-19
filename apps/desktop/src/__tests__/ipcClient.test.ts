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
});
