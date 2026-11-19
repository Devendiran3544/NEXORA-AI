/**
 * NEXORA AI — Core Shared Interface Contracts
 * Synchronized with native Rust structures.
 */

// --- 1. System Health & Hardware Telemetry ---
export interface MemoryTelemetry {
  totalMb: number;
  usedMb: number;
  freeMb: number;
  pressurePct: number;
}

export interface CpuTelemetry {
  usagePct: number;
  coreCount: number;
  logicalProcessors: number;
  frequencyMhz?: number;
}

export interface SystemHealth {
  status: 'healthy' | 'degraded' | 'critical';
  cpu: CpuTelemetry;
  memory: MemoryTelemetry;
  uptimeSeconds: number;
  activeModulesCount: number;
  localAiReady: boolean;
  timestampUtc: string;
}

// --- 2. Security & Capability Matrix ---
export type Capability =
  | 'StorageRead'
  | 'StorageWrite'
  | 'AiInferenceLocal'
  | 'AiInferenceCloud'
  | 'SystemTelemetryRead'
  | 'DesktopAutomation'
  | 'VoiceAudioIo'
  | 'NetworkEgress';

export interface PermissionGrant {
  permissionId: string;
  moduleId: string;
  capability: Capability;
  grantedBy: 'user' | 'system_default';
  grantedAtUtc: string;
  expiresAtUtc?: string;
}

export interface AuditLogEntry {
  logId: number;
  timestampUtc: string;
  actor: string;
  action: string;
  resource: string;
  outcome: 'SUCCESS' | 'DENIED' | 'FAILURE';
  detailsJson: string;
  currentHash: string;
}

export interface CredentialStatus {
  providerId: string;
  hasKey: boolean;
  lastUpdatedUtc?: string;
}

// --- 3. Module Subsystem ---
export type ModuleState =
  | 'unloaded'
  | 'registered'
  | 'active'
  | 'suspended'
  | 'quarantined'
  | 'error';

export interface ModuleManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  requiredCapabilities: Capability[];
  minCoreVersion: string;
  iconName: string;
  route: string;
  sidebar: boolean;
  hasSettings: boolean;
}

export interface ModuleSummary {
  manifest: ModuleManifest;
  state: ModuleState;
  memoryUsageBytes: number;
  lastActiveUtc: string;
  errorDetail?: string;
}

// --- 4. AI Provider & Orchestration ---
export type AiProviderType =
  | 'local_sidecar'
  | 'openai'
  | 'anthropic'
  | 'gemini'
  | 'custom_rest';

export interface AiProviderConfig {
  providerId: string;
  providerType: AiProviderType;
  name: string;
  endpointUrl?: string;
  isEnabled: boolean;
  priority: number;
  activeModel: string;
}

export interface ChatMessage {
  id: string;
  conversationId: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  timestampUtc: string;
  tokensIn?: number;
  tokensOut?: number;
  latencyMs?: number;
}

export interface ConversationSummary {
  id: string;
  title: string;
  providerId: string;
  modelName: string;
  updatedAtUtc: string;
  messageCount: number;
}

// --- 5. Application Configuration ---
export type UiMode = 'fluent_desktop' | 'futuristic_hud';
export type ThemeMode = 'dark' | 'light' | 'system';

export interface AppConfig {
  version: string;
  uiMode: UiMode;
  theme: ThemeMode;
  telemetryEnabled: boolean;
  offlineOnlyMode: boolean;
  activeProviderId: string;
  maxCpuInferenceThreads: number;
  memoryCeilingMb: number;
  autoUnloadAiMinutes: number;
}

// --- 6. IPC Protocol Wrapping ---
export interface IpcResponse<T> {
  success: boolean;
  data?: T;
  error?: {
    code: string;
    message: string;
    details?: string;
  };
}
