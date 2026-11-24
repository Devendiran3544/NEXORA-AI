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

export interface RoutingInfo {
  provider: string;
  model: string;
  reason: string;
  isLocal: boolean;
  privacyEnforced: boolean;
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
  routing?: RoutingInfo;
}

export interface ConversationSummary {
  conversation_id: string;
  title: string;
  provider_id?: string | null;
  model_name: string;
  created_at: string;
  updated_at: string;
  message_count: number;
}

// --- 5. Phase 2 Model Management & Routing ---
export interface ModelMetadata {
  id: string;
  name: string;
  family: string;
  parameter_count: string;
  quantization: string;
  format: string;
  file_name: string;
  file_size_bytes: number;
  sha256?: string;
  source_url: string;
  context_length: number;
  ram_required_mb: number;
  is_installed: boolean;
  installed_path?: string;
  is_active: boolean;
  version: string;
  description: string;
}

export type DownloadStatus =
  | 'pending'
  | 'downloading'
  | 'verifying'
  | 'completed'
  | 'cancelled'
  | 'failed';

export interface DownloadProgress {
  model_id: string;
  bytes_downloaded: number;
  total_bytes: number;
  percent: number;
  speed_bytes_per_sec: number;
  eta_seconds: number;
  status: DownloadStatus;
  error_message?: string;
}

export interface StorageUsageReport {
  total_models_installed: number;
  storage_used_bytes: number;
  storage_used_mb: number;
  storage_directory: string;
}

export interface ProviderHealth {
  provider_id: string;
  is_available: boolean;
  latency_ms?: number;
  message: string;
}

export interface ResourceSnapshot {
  total_system_ram_mb: number;
  available_ram_mb: number;
  memory_ceiling_mb: number;
  estimated_model_ram_mb: number;
  cpu_cores: number;
  active_inference_threads: number;
  idle_seconds: number;
  is_model_loaded: boolean;
}

export type RoutingMode = 'local_only' | 'cloud_only' | 'auto_hybrid';

// --- 6. Application Configuration ---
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

// --- 7. IPC Protocol Wrapping ---
export interface IpcResponse<T> {
  success: boolean;
  data?: T;
  error?: {
    code: string;
    message: string;
    details?: string;
  };
}

// --- 8. Voice & Audio Subsystem (Phase 3.2) ---
export type AudioState =
  | 'idle'
  | 'device_initializing'
  | 'listening'
  | 'speech_detected'
  | 'stopping'
  | 'error';

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  channels: number;
  sample_rate: number;
}

export interface VoiceConfig {
  sample_rate: number;
  channels: number;
  rnnoise_enabled: boolean;
  vad_sensitivity: number;
  selected_device_name?: string;
}

export interface VoiceStatus {
  state: AudioState;
  device_name: string;
  rnnoise_enabled: boolean;
  vad_sensitivity: number;
  is_speech_active: boolean;
  audio_level_dbfs: number;
  error_message?: string | null;
}

export interface VoiceTelemetryEvent {
  state: AudioState;
  is_speech: boolean;
  audio_level_dbfs: number;
  speech_probability: number;
  state_changed: boolean;
}
