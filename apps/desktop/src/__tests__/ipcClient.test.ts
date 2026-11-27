import { describe, it, expect } from 'vitest';
import {
  IpcClient,
  normalizeAppConfig,
  normalizeCredentialStatus,
  normalizeModules,
  normalizeSystemHealth,
  toRustAppConfig,
} from '../services/ipcClient';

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

  it('normalizes snake_case Rust IPC payloads into camelCase UI models', () => {
    const health = normalizeSystemHealth({
      status: 'healthy',
      cpu: { usage_pct: 23.5, core_count: 4, logical_processors: 4 },
      memory: { total_mb: 10151, used_mb: 7200, free_mb: 2951, pressure_pct: 70.9 },
      uptime_seconds: 1200,
      active_modules_count: 4,
      local_ai_ready: true,
      timestamp_utc: '2026-11-27T05:00:00Z',
    });
    expect(health.cpu.usagePct).toBe(23.5);
    expect(health.cpu.logicalProcessors).toBe(4);
    expect(health.memory.usedMb).toBe(7200);
    expect(health.memory.pressurePct).toBe(70.9);
    expect(health.localAiReady).toBe(true);

    const cfg = normalizeAppConfig({
      version: '0.1.0',
      ui_mode: 'futuristic_hud',
      theme: 'dark',
      telemetry_enabled: true,
      offline_only_mode: true,
      active_provider_id: 'local_sidecar',
      max_cpu_inference_threads: 3,
      memory_ceiling_mb: 2048,
      auto_unload_ai_minutes: 5,
    });
    expect(cfg.uiMode).toBe('futuristic_hud');
    expect(cfg.offlineOnlyMode).toBe(true);
    expect(cfg.memoryCeilingMb).toBe(2048);
    expect(toRustAppConfig(cfg)).toMatchObject({
      ui_mode: 'futuristic_hud',
      offline_only_mode: true,
      memory_ceiling_mb: 2048,
    });

    const mods = normalizeModules([
      {
        manifest: {
          id: 'nexora.system.intelligence',
          name: 'System Intelligence',
          version: '1.0.0',
          description: 'Monitors CPU and RAM',
          required_capabilities: ['SystemTelemetryRead'],
          min_core_version: '0.1.0',
          icon_name: 'Activity',
          route: '/modules/system',
          sidebar: true,
          has_settings: true,
        },
        state: 'active',
        memory_usage_bytes: 1024,
        last_active_utc: '2026-11-27T05:00:00Z',
      },
    ]);
    expect(mods[0].manifest.iconName).toBe('Activity');
    expect(mods[0].manifest.requiredCapabilities).toEqual(['SystemTelemetryRead']);
    expect(mods[0].memoryUsageBytes).toBe(1024);

    const cred = normalizeCredentialStatus({
      provider_id: 'gemini',
      has_key: true,
      last_updated_utc: null,
    });
    expect(cred.providerId).toBe('gemini');
    expect(cred.hasKey).toBe(true);
  });
});
