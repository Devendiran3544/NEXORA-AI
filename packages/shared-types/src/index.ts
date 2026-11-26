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
  spokenSummary?: string;
  timestampUtc: string;
  tokensIn?: number;
  tokensOut?: number;
  latencyMs?: number;
  intent?: string;
  actionExecuted?: string | null;
  pendingConfirmation?: PendingConfirmation | null;
  source?: 'chat' | 'voice';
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

// --- 9. Offline Speech-to-Text (STT) Subsystem (Phase 3.3) ---
export type SttLanguage = 'auto' | 'english' | 'tamil';

export type SttState =
  | 'unloaded'
  | 'loading_model'
  | 'ready'
  | 'transcribing'
  | 'error';

export type SttDownloadStatus =
  | 'pending'
  | 'downloading'
  | 'verifying'
  | 'completed'
  | 'cancelled'
  | 'failed';

export interface SttModelMetadata {
  id: string;
  name: string;
  family: string;
  quantization: string;
  file_name: string;
  file_size_bytes: number;
  sha256: string;
  source_url: string;
  ram_required_mb: number;
  supported_languages: string[];
  recommended_for: string;
  is_installed: boolean;
  is_valid: boolean;
  validation_error?: string | null;
  installed_path?: string | null;
  is_active: boolean;
  description: string;
}

export interface SttDownloadProgress {
  model_id: string;
  bytes_downloaded: number;
  total_bytes: number;
  percent: number;
  speed_bytes_per_sec: number;
  eta_seconds: number;
  status: SttDownloadStatus;
  error_message?: string | null;
}

export interface SttConfig {
  model_id: string;
  language: SttLanguage;
  suppress_non_speech: boolean;
  max_threads?: number | null;
}

export interface SttSegment {
  id: number;
  text: string;
  start_sec: number;
  end_sec: number;
  no_speech_prob: number;
}

export interface SttTranscriptionResult {
  utterance_id: string;
  text: string;
  language: string;
  detected_language_probability?: number | null;
  duration_ms: number;
  inference_ms: number;
  real_time_factor: number;
  model_id: string;
  is_local: boolean;
  is_blank_or_noise: boolean;
  segments: SttSegment[];
  timestamp_utc: string;
}

export interface SttStatus {
  state: SttState;
  active_model_id?: string | null;
  language: SttLanguage;
  threads: number;
  ram_used_mb: number;
  binary_available: boolean;
  queue_depth: number;
  last_error?: string | null;
}

export interface SttTelemetryEvent {
  status: SttStatus;
  result?: SttTranscriptionResult | null;
}

// --- 10. Offline Text-to-Speech (TTS) Subsystem (Phase 3.4) ---
export type TtsLanguage = 'auto' | 'english' | 'tamil';

export type TtsState =
  | 'idle'
  | 'synthesizing'
  | 'speaking'
  | 'paused'
  | 'stopping'
  | 'error';

export interface TtsVoiceInfo {
  id: string;
  name: string;
  language: string;
  gender: string;
  vendor: string;
  engine: string;
  is_english: boolean;
  is_tamil: boolean;
}

export interface TtsConfig {
  enabled: boolean;
  voice_id?: string | null;
  language: TtsLanguage;
  rate: number;
  volume: number;
}

export interface TtsStatus {
  state: TtsState;
  enabled: boolean;
  active_utterance_id?: string | null;
  active_voice_id?: string | null;
  active_voice_name?: string | null;
  active_language?: string | null;
  queued_count: number;
  max_queue_capacity: number;
  progress_pct: number;
  playback_device_name?: string | null;
  output_available: boolean;
  english_voice_available: boolean;
  tamil_voice_available: boolean;
  installed_voice_count: number;
  config: TtsConfig;
  last_error?: string | null;
  last_synthesis_ms?: number | null;
  last_audio_duration_ms?: number | null;
}

export interface TtsSpeakAccepted {
  utterance_id: string;
  queue_position: number;
  resolved_voice_id: string;
  resolved_voice_name: string;
  resolved_language: string;
}

export type TtsTelemetryEvent =
  | { type: 'state_changed'; status: TtsStatus }
  | { type: 'voice_list_updated'; voices: TtsVoiceInfo[] }
  | {
      type: 'playback_progress';
      utterance_id: string;
      progress_pct: number;
      state: TtsState;
    }
  | {
      type: 'playback_completed';
      utterance_id: string;
      voice_id: string;
      duration_ms: number;
      synthesis_ms: number;
    }
  | { type: 'error'; message: string; status: TtsStatus };

// --- 11. Barge-In & Voice Conversation Subsystem (Phase 3.5 & 3.6) ---
export type ConversationState =
  | 'idle'
  | 'listening'
  | 'processing_speech'
  | 'ai_responding'
  | 'speaking'
  | 'interrupted'
  | 'recovering';

export type BargeInEnvironmentMode = 'headset' | 'speaker';

export interface VoiceTurnReply {
  conversation_id: string;
  user_message_id: string;
  assistant_message_id: string;
  reply_text: string;
  spoken_text: string;
  should_speak: boolean;
  language?: TtsLanguage | null;
  provider_id?: string | null;
  model?: string | null;
  is_local: boolean;
  action_executed?: string | null;
}

export interface ConversationStatus {
  state: ConversationState;
  is_active: boolean;
  audio_state: AudioState;
  tts_state: TtsState;
  stt_state: SttState;
  barge_in_enabled: boolean;
  barge_in_sensitivity: number;
  environment_mode: BargeInEnvironmentMode;
  interruption_count: number;
  false_trigger_suppressed_count: number;
  last_interruption_latency_ms?: number | null;
  last_interruption_text?: string | null;
  last_transcript?: SttTranscriptionResult | null;
  last_error?: string | null;
  listening_resumed: boolean;
  stt_timeout_ms: number;
  auto_voice_reply?: boolean;
  active_conversation_id?: string | null;
  last_ai_reply?: string | null;
  voice_turn_count?: number;
}

export type ConversationTelemetryEvent =
  | { type: 'state_changed'; status: ConversationStatus; reason: string }
  | {
      type: 'interruption_detected';
      tts_cancel_latency_ms: number;
      confidence: number;
      status: ConversationStatus;
    }
  | {
      type: 'speech_processed';
      result: SttTranscriptionResult;
      was_interruption: boolean;
      status: ConversationStatus;
    }
  | {
      type: 'assistant_reply_ready';
      transcript: SttTranscriptionResult;
      reply: VoiceTurnReply;
      status: ConversationStatus;
    }
  | { type: 'recovered'; message: string; status: ConversationStatus }
  | { type: 'error'; message: string; status: ConversationStatus };

// --- 10. Core Assistant, Productivity & Windows Capabilities ---
export interface PendingConfirmation {
  action_id: string;
  intent_kind: string;
  description: string;
  target: string;
  created_at_utc: string;
}

export interface AiStreamChunkEvent {
  conversationId: string;
  chunkId: string;
  delta: string;
  isFinal: boolean;
  finishReason?: string | null;
}

export interface AssistantTask {
  task_id: string;
  title: string;
  notes: string;
  status: string;
  priority: string;
  due_at?: string | null;
  source: string;
  created_at: string;
  updated_at: string;
}

export interface MemoryEntry {
  memory_id: string;
  category: string;
  title: string;
  content: string;
  tags: string;
  created_at: string;
  updated_at: string;
}

export interface ApprovedRoot {
  root_id: string;
  path: string;
  label: string;
  added_at: string;
}

export interface AssistantActionRecord {
  action_id: string;
  intent_kind: string;
  summary: string;
  status: string;
  detail_json: string;
  requires_confirmation: boolean;
  created_at: string;
}

export interface MessageSearchHit {
  message_id: string;
  conversation_id: string;
  sender_type: string;
  snippet: string;
  created_at: string;
}

export interface FileSearchMatch {
  path: string;
  file_name: string;
  root_label: string;
  size_bytes: number;
  snippet?: string | null;
}

export interface DocumentSummaryResult {
  path: string;
  file_name: string;
  size_bytes: number;
  line_count: number;
  summary: string;
  preview: string;
  used_llm: boolean;
}

export interface KnowledgeSearchResult {
  query: string;
  memories: MemoryEntry[];
  tasks: AssistantTask[];
  messages: MessageSearchHit[];
  files: FileSearchMatch[];
}

export interface AppCatalogEntry {
  id: string;
  display_name: string;
  aliases: string[];
  target: string;
  is_uri: boolean;
  available: boolean;
}

export interface VolumeState {
  percent: number;
  muted: boolean;
  supported: boolean;
}

export interface WindowsSystemOverview {
  os_name: string;
  hostname: string;
  cpu_usage_pct: number;
  logical_processors: number;
  ram_total_mb: number;
  ram_used_mb: number;
  ram_free_mb: number;
  ram_pressure_pct: number;
  uptime_seconds: number;
  system_drive_free_gb: number;
  system_drive_total_gb: number;
  volume_percent?: number | null;
  volume_muted?: boolean | null;
}
