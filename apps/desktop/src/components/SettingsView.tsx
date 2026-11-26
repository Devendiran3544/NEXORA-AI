import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { IpcClient } from '../services/ipcClient';
import {
  BargeInEnvironmentMode,
  RoutingMode,
  SttLanguage,
  SttModelMetadata,
  TtsLanguage,
} from '@nexora/shared-types';
import {
  KeyRound,
  Cpu,
  Check,
  Lock,
  Save,
  Shield,
  Layers,
  Sparkles,
  Cloud,
  Clock,
  EyeOff,
  Mic,
  AudioLines,
  Download,
  Trash2,
  Play,
  Square,
  AlertTriangle,
  Globe,
  ShieldCheck,
  Loader2,
  Volume2,
  VolumeX,
  Pause,
  Zap,
} from 'lucide-react';

export const SettingsView: React.FC = () => {
  const {
    config,
    updateConfig,
    routingMode,
    updateRoutingMode,
    loadRoutingMode,
    voiceStatus,
    voiceDevices,
    rnnoiseEnabled,
    vadSensitivity,
    updateVoiceSettings,
    loadVoiceDevices,
    isVoiceActive,
    startVoice,
    stopVoice,
    sttStatus,
    sttModels,
    sttLanguage,
    sttDownloadProgress,
    sttError,
    loadSttModels,
    refreshSttStatus,
    loadSttModel,
    unloadSttModel,
    downloadSttModel,
    cancelSttDownload,
    removeSttModel,
    updateSttLanguage,
    initSttListeners,
    ttsStatus,
    ttsVoices,
    ttsConfig,
    ttsError,
    loadTtsVoices,
    refreshTtsStatus,
    updateTtsConfig,
    speakText,
    stopSpeech,
    pauseSpeech,
    resumeSpeech,
    clearTtsError,
    initTtsListener,
    conversationStatus,
    refreshConversationStatus,
    updateBargeInConfig,
    setVoiceAutoReply,
    initConversationListener,
  } = useAppStore();

  const [provider, setProvider] = useState<'openai' | 'anthropic' | 'gemini'>('openai');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [saveSuccess, setSaveSuccess] = useState(false);
  const [statusMessage, setStatusMessage] = useState('');
  const [selectedDevice, setSelectedDevice] = useState<string>('');
  const [confirmSttDownload, setConfirmSttDownload] = useState<SttModelMetadata | null>(null);
  const [isSttBusy, setIsSttBusy] = useState(false);

  useEffect(() => {
    loadRoutingMode();
    loadVoiceDevices();
    loadSttModels();
    refreshSttStatus();
    loadTtsVoices();
    refreshTtsStatus();
    refreshConversationStatus();
    const cleanupStt = initSttListeners();
    const cleanupTts = initTtsListener();
    const cleanupConv = initConversationListener();
    return () => {
      cleanupStt.then((unlisten) => {
        if (unlisten) unlisten();
      });
      cleanupTts.then((unlisten) => {
        if (unlisten) unlisten();
      });
      cleanupConv.then((unlisten) => {
        if (unlisten) unlisten();
      });
    };
  }, [
    loadRoutingMode,
    loadVoiceDevices,
    loadSttModels,
    refreshSttStatus,
    loadTtsVoices,
    refreshTtsStatus,
    refreshConversationStatus,
    initSttListeners,
    initTtsListener,
    initConversationListener,
  ]);

  if (!config) {
    return <div className="p-6 text-sm text-slate-400">Loading settings...</div>;
  }

  const handleSaveCredential = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!apiKeyInput.trim()) return;

    try {
      await IpcClient.storeCredential(provider, apiKeyInput.trim());
      setSaveSuccess(true);
      setStatusMessage(`Securely saved ${provider.toUpperCase()} API key into Windows Credential Manager.`);
      setApiKeyInput('');
      setTimeout(() => setSaveSuccess(false), 4000);
    } catch (err: unknown) {
      setStatusMessage(`Error saving key: ${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleRoutingChange = async (mode: RoutingMode) => {
    await updateRoutingMode(mode);
  };

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6 max-w-4xl">
      <div>
        <h2 className="text-xl font-bold text-white">Platform Settings & Intelligence Router</h2>
        <p className="text-xs text-fluent-muted">
          Configure hardware boundaries, hybrid AI routing policies, and Windows Credential Manager vault.
        </p>
      </div>

      {/* Intelligent AI Router Configuration */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-4">
        <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm border-b border-white/5 pb-3">
          <Layers className="w-4 h-4 text-cyan-400" />
          <span>Intelligent AI Router Policies</span>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Select how NEXORA AI balances local hardware privacy against frontier cloud capabilities.
        </p>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {/* Local Only */}
          <button
            type="button"
            onClick={() => handleRoutingChange('local_only')}
            className={`p-4 rounded-xl border text-left transition-all ${
              routingMode === 'local_only'
                ? 'bg-emerald-500/20 border-emerald-500/60 shadow-lg shadow-emerald-500/10'
                : 'bg-white/5 border-white/10 hover:bg-white/10'
            }`}
          >
            <div className="flex items-center space-x-2 text-emerald-400 font-bold text-xs uppercase mb-1">
              <Shield className="w-4 h-4" />
              <span>Local Only</span>
            </div>
            <p className="text-[11px] text-slate-300 leading-snug">
              100% Offline & air-gapped. Zero data leaves your PC. Strict privacy guaranteed.
            </p>
          </button>

          {/* Auto Hybrid */}
          <button
            type="button"
            onClick={() => handleRoutingChange('auto_hybrid')}
            className={`p-4 rounded-xl border text-left transition-all ${
              routingMode === 'auto_hybrid'
                ? 'bg-blue-600/20 border-blue-500/60 shadow-lg shadow-blue-500/10'
                : 'bg-white/5 border-white/10 hover:bg-white/10'
            }`}
          >
            <div className="flex items-center space-x-2 text-cyan-400 font-bold text-xs uppercase mb-1">
              <Sparkles className="w-4 h-4" />
              <span>Auto-Hybrid</span>
            </div>
            <p className="text-[11px] text-slate-300 leading-snug">
              Smart decision tree. Uses local models for general tasks, and cloud for heavy code or deep reasoning.
            </p>
          </button>

          {/* Cloud Only */}
          <button
            type="button"
            onClick={() => handleRoutingChange('cloud_only')}
            className={`p-4 rounded-xl border text-left transition-all ${
              routingMode === 'cloud_only'
                ? 'bg-purple-600/20 border-purple-500/60 shadow-lg shadow-purple-500/10'
                : 'bg-white/5 border-white/10 hover:bg-white/10'
            }`}
          >
            <div className="flex items-center space-x-2 text-purple-400 font-bold text-xs uppercase mb-1">
              <Cloud className="w-4 h-4" />
              <span>Cloud Only</span>
            </div>
            <p className="text-[11px] text-slate-300 leading-snug">
              Maximum intelligence. Direct queries to OpenAI, Anthropic, or Google Gemini.
            </p>
          </button>
        </div>
      </div>

      {/* Hardware Governance (AMD Ryzen 3 3300U profile) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm border-b border-white/5 pb-3">
          <Cpu className="w-4 h-4 text-cyan-400" />
          <span>Hardware & Thread Governance (AMD Ryzen 3 3300U)</span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          <div className="space-y-2">
            <div className="flex justify-between text-xs">
              <span className="text-slate-300 font-medium">Inference Thread Ceiling</span>
              <span className="text-cyan-400 font-mono font-bold">
                {config.maxCpuInferenceThreads} Threads
              </span>
            </div>
            <input
              type="range"
              min="1"
              max="4"
              value={config.maxCpuInferenceThreads}
              onChange={(e) => updateConfig({ maxCpuInferenceThreads: Number(e.target.value) })}
              className="w-full accent-cyan-400"
            />
            <p className="text-[11px] text-slate-400">
              Clamped at 3 to preserve Core 0 for OS audio, mouse, and WebView2 responsiveness.
            </p>
          </div>

          <div className="space-y-2">
            <div className="flex justify-between text-xs">
              <span className="text-slate-300 font-medium">Memory Pool Limit</span>
              <span className="text-emerald-400 font-mono font-bold">{config.memoryCeilingMb} MB</span>
            </div>
            <input
              type="range"
              min="512"
              max="3072"
              step="256"
              value={config.memoryCeilingMb}
              onChange={(e) => updateConfig({ memoryCeilingMb: Number(e.target.value) })}
              className="w-full accent-emerald-400"
            />
            <p className="text-[11px] text-slate-400">
              Safe ceiling under the 9.91 GB physical usable RAM configuration.
            </p>
          </div>
        </div>

        <div className="pt-2 border-t border-white/5 flex items-center justify-between">
          <div className="space-y-0.5">
            <div className="flex items-center space-x-1.5 text-xs font-medium text-slate-200">
              <Clock className="w-3.5 h-3.5 text-slate-400" />
              <span>Model Auto-Unload Timeout</span>
            </div>
            <p className="text-[11px] text-fluent-muted">
              Releases RAM when no prompt has been received after specified duration.
            </p>
          </div>
          <select
            value={config.autoUnloadAiMinutes}
            onChange={(e) => updateConfig({ autoUnloadAiMinutes: Number(e.target.value) })}
            className="bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-1.5 text-xs text-white focus:outline-none focus:border-cyan-500"
          >
            <option value="2">2 minutes</option>
            <option value="5">5 minutes (Default)</option>
            <option value="10">10 minutes</option>
            <option value="30">30 minutes</option>
          </select>
        </div>

        <div className="pt-2 border-t border-white/5 flex items-center justify-between">
          <div className="space-y-0.5">
            <div className="flex items-center space-x-1.5 text-xs font-medium text-slate-200">
              <EyeOff className="w-3.5 h-3.5 text-emerald-400" />
              <span>Enforce Offline-Only Mode</span>
            </div>
            <p className="text-[11px] text-fluent-muted">
              Completely disables external network egress and routes exclusively to local models.
            </p>
          </div>
          <button
            onClick={() => updateConfig({ offlineOnlyMode: !config.offlineOnlyMode })}
            className={`w-11 h-6 flex items-center rounded-full p-1 transition-colors duration-300 ${
              config.offlineOnlyMode ? 'bg-blue-600 justify-end' : 'bg-slate-700 justify-start'
            }`}
          >
            <div className="w-4 h-4 rounded-full bg-white shadow-md" />
          </button>
        </div>
      </div>

      {/* Audio Foundation & Voice Activity Detection (Phase 3.2) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center justify-between border-b border-white/5 pb-3">
          <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm">
            <Mic className="w-4 h-4 text-cyan-400" />
            <span>Audio Capture & Voice Activity Detection (VAD)</span>
          </div>
          <span
            className={`text-[10px] font-mono px-2.5 py-0.5 rounded-full border uppercase ${
              isVoiceActive
                ? 'bg-emerald-500/10 text-emerald-300 border-emerald-500/30'
                : 'bg-white/5 text-slate-400 border-white/10'
            }`}
          >
            {voiceStatus ? voiceStatus.state.replace('_', ' ') : 'IDLE'}
          </span>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Configure real-time Windows microphone capture, pure-Rust RNNoise neural noise suppression, and local Voice Activity Detection. All audio buffers remain strictly ephemeral in RAM.
        </p>

        <div className="space-y-4">
          {/* Audio Input Device Selector */}
          <div className="space-y-1.5">
            <label className="text-xs font-medium text-slate-300 flex items-center justify-between">
              <span>Input Audio Device (Microphone)</span>
              <span className="text-[10px] text-slate-400 font-mono">16,000 Hz Canonical Mono</span>
            </label>
            <select
              value={selectedDevice}
              onChange={(e) => {
                setSelectedDevice(e.target.value);
                if (isVoiceActive) {
                  stopVoice().then(() => startVoice(e.target.value || undefined));
                }
              }}
              className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-cyan-500 font-mono"
            >
              <option value="">Default System Microphone</option>
              {voiceDevices.map((dev) => (
                <option key={dev.id} value={dev.name}>
                  {dev.name} {dev.is_default ? '(System Default)' : ''} — {dev.sample_rate}Hz {dev.channels}ch
                </option>
              ))}
            </select>
          </div>

          {/* RNNoise Suppression Toggle */}
          <div className="flex items-center justify-between pt-2 border-t border-white/5">
            <div>
              <p className="text-xs font-medium text-slate-200">
                RNNoise Neural Noise Suppression
              </p>
              <p className="text-[11px] text-fluent-muted">
                Suppresses fan, typing, and ambient background noise using pure-Rust recurrent network.
              </p>
            </div>
            <button
              type="button"
              onClick={() => updateVoiceSettings(!rnnoiseEnabled, undefined)}
              className={`w-11 h-6 flex items-center rounded-full p-1 transition-colors duration-300 ${
                rnnoiseEnabled ? 'bg-cyan-600 justify-end' : 'bg-slate-700 justify-start'
              }`}
            >
              <div className="w-4 h-4 rounded-full bg-white shadow-md" />
            </button>
          </div>

          {/* VAD Sensitivity Slider */}
          <div className="space-y-1.5 pt-2 border-t border-white/5">
            <div className="flex items-center justify-between">
              <div>
                <p className="text-xs font-medium text-slate-200">
                  VAD Sensitivity Threshold
                </p>
                <p className="text-[11px] text-fluent-muted">
                  Adaptive energy floor with zero-crossing rate and hysteresis stabilization.
                </p>
              </div>
              <span className="text-xs font-mono text-cyan-400 font-bold">
                {Math.round(vadSensitivity * 100)}%
              </span>
            </div>
            <input
              type="range"
              min="0.1"
              max="0.9"
              step="0.05"
              value={vadSensitivity}
              onChange={(e) => updateVoiceSettings(undefined, parseFloat(e.target.value))}
              className="w-full accent-cyan-500 cursor-pointer h-1.5 bg-slate-700 rounded-lg"
            />
            <div className="flex justify-between text-[10px] text-slate-500 font-mono">
              <span>0.1 (Loud Speech Only)</span>
              <span>0.5 (Balanced)</span>
              <span>0.9 (Sensitive Whispers)</span>
            </div>
          </div>
        </div>
      </div>

      {/* Offline Speech-to-Text (whisper.cpp) Engine & Model Manager (Phase 3.3) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center justify-between border-b border-white/5 pb-3">
          <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm">
            <AudioLines className="w-4 h-4 text-cyan-400" />
            <span>Offline Speech-to-Text (whisper.cpp CPU Engine)</span>
          </div>
          <div className="flex items-center space-x-2">
            {sttStatus && sttStatus.ram_used_mb > 0 && (
              <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-cyan-500/10 text-cyan-300 border border-cyan-500/20">
                {sttStatus.ram_used_mb.toFixed(0)} MB RSS
              </span>
            )}
            <span
              className={`text-[10px] font-mono px-2.5 py-0.5 rounded-full border uppercase ${
                sttStatus?.state === 'ready' || sttStatus?.state === 'transcribing'
                  ? 'bg-emerald-500/10 text-emerald-300 border-emerald-500/30'
                  : sttStatus?.state === 'error'
                  ? 'bg-red-500/10 text-red-300 border-red-500/30'
                  : 'bg-white/5 text-slate-400 border-white/10'
              }`}
            >
              {sttStatus ? sttStatus.state.replace('_', ' ') : 'UNLOADED'}
            </span>
          </div>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Strictly local 16kHz in-memory transcription using quantized multilingual Whisper GGML models on CPU (AVX2). Zero cloud APIs, zero automatic downloads, and zero audio files stored on disk.
        </p>

        {sttError && (
          <div className="p-3 rounded-xl bg-red-500/10 border border-red-500/30 text-red-300 text-xs flex items-center space-x-2">
            <AlertTriangle className="w-4 h-4 shrink-0" />
            <span>{sttError}</span>
          </div>
        )}

        {/* Language Mode Selection */}
        <div className="space-y-1.5">
          <label className="text-xs font-medium text-slate-300 flex items-center justify-between">
            <span className="flex items-center space-x-1.5">
              <Globe className="w-3.5 h-3.5 text-cyan-400" />
              <span>Recognition Language Profile</span>
            </span>
            <span className="text-[10px] text-slate-400 font-mono">
              Threads: {sttStatus?.threads ?? 2} CPU
            </span>
          </label>
          <select
            value={sttLanguage}
            onChange={(e) => updateSttLanguage(e.target.value as SttLanguage)}
            className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-cyan-500 font-mono"
          >
            <option value="auto">Auto-Detect (Multilingual English / Tamil / Code-Switching)</option>
            <option value="english">English (en) — Optimized Latin Script</option>
            <option value="tamil">Tamil (ta) — Tamil Script & Regional Phrasing</option>
          </select>
          <p className="text-[11px] text-fluent-muted">
            Note: Whisper Small (Q5_1) improves Tamil and Tanglish recognition over Tiny/Base at higher RAM (~480 MB) and decode latency.
          </p>
        </div>

        {/* Quantized Whisper Model Catalogue */}
        <div className="space-y-3 pt-2 border-t border-white/5">
          <div className="flex items-center justify-between text-xs text-slate-300 font-medium">
            <span>Quantized Multilingual STT Models (.bin GGML)</span>
            <span className="text-[10px] text-emerald-400 flex items-center space-x-1">
              <ShieldCheck className="w-3 h-3" />
              <span>SHA-256 Verified Downloads</span>
            </span>
          </div>

          <div className="space-y-2.5">
            {sttModels.map((model) => {
              const sizeMb = (model.file_size_bytes / (1024 * 1024)).toFixed(0);
              const dlProg = sttDownloadProgress[model.id];
              const isDownloading = dlProg?.status === 'downloading' || dlProg?.status === 'verifying';

              return (
                <div
                  key={model.id}
                  className={`p-3.5 rounded-xl border transition-all ${
                    model.is_active
                      ? 'bg-cyan-950/30 border-cyan-500/40'
                      : 'bg-fluent-surface/40 border-white/10'
                  }`}
                >
                  <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                    <div className="space-y-1">
                      <div className="flex items-center space-x-2">
                        <span className="text-xs font-bold text-white">{model.name}</span>
                        {model.is_active && (
                          <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/20 text-cyan-300 border border-cyan-500/30 font-semibold">
                            Loaded
                          </span>
                        )}
                        {model.is_installed && !model.is_valid && (
                          <span className="text-[10px] px-2 py-0.5 rounded-full bg-red-500/20 text-red-300 border border-red-500/30 font-semibold">
                            Corrupted / Incomplete
                          </span>
                        )}
                      </div>
                      <p className="text-[11px] text-slate-400">{model.description}</p>
                      <div className="flex flex-wrap gap-2 text-[10px] text-slate-400 font-mono">
                        <span>Disk: {sizeMb} MB</span>
                        <span>•</span>
                        <span>Est. RAM: {model.ram_required_mb} MB</span>
                        <span>•</span>
                        <span>{model.recommended_for}</span>
                      </div>
                    </div>

                    <div className="flex items-center space-x-2 shrink-0">
                      {model.is_installed && model.is_valid ? (
                        <>
                          {model.is_active ? (
                            <button
                              type="button"
                              disabled={isSttBusy}
                              onClick={async () => {
                                setIsSttBusy(true);
                                try {
                                  await unloadSttModel();
                                } finally {
                                  setIsSttBusy(false);
                                }
                              }}
                              className="px-3 py-1.5 rounded-lg text-xs font-medium bg-amber-500/20 border border-amber-500/40 text-amber-300 hover:bg-amber-500/30 flex items-center space-x-1"
                            >
                              <Square className="w-3 h-3" />
                              <span>Unload</span>
                            </button>
                          ) : (
                            <button
                              type="button"
                              disabled={isSttBusy || sttStatus?.state === 'loading_model'}
                              onClick={async () => {
                                setIsSttBusy(true);
                                try {
                                  await loadSttModel(model.id);
                                } catch {
                                  // handled by store sttError banner
                                } finally {
                                  setIsSttBusy(false);
                                }
                              }}
                              className="px-3 py-1.5 rounded-lg text-xs font-medium bg-blue-600 hover:bg-blue-500 text-white flex items-center space-x-1"
                            >
                              <Play className="w-3 h-3" />
                              <span>Load</span>
                            </button>
                          )}

                          <button
                            type="button"
                            disabled={isSttBusy}
                            onClick={() => removeSttModel(model.id)}
                            className="p-1.5 rounded-lg text-slate-400 hover:text-red-400 hover:bg-red-500/10 border border-white/10"
                            title="Delete STT model from disk"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </>
                      ) : isDownloading ? (
                        <div className="flex items-center space-x-2">
                          <span className="text-[11px] font-mono text-cyan-300 flex items-center space-x-1">
                            <Loader2 className="w-3.5 h-3.5 animate-spin" />
                            <span>
                              {dlProg.status === 'verifying'
                                ? 'Verifying SHA-256...'
                                : `${dlProg.percent.toFixed(0)}%`}
                            </span>
                          </span>
                          <button
                            type="button"
                            onClick={() => cancelSttDownload(model.id)}
                            className="px-2 py-1 rounded bg-red-500/20 text-red-300 border border-red-500/30 text-[10px]"
                          >
                            Cancel
                          </button>
                        </div>
                      ) : (
                        <div className="flex items-center space-x-2">
                          {model.is_installed && !model.is_valid && (
                            <button
                              type="button"
                              onClick={() => removeSttModel(model.id)}
                              className="px-2.5 py-1.5 rounded-lg text-xs bg-red-500/20 text-red-300 border border-red-500/30"
                            >
                              Clean Broken File
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => setConfirmSttDownload(model)}
                            className="px-3 py-1.5 rounded-lg text-xs font-medium bg-emerald-600 hover:bg-emerald-500 text-white flex items-center space-x-1.5"
                          >
                            <Download className="w-3.5 h-3.5" />
                            <span>Download ({sizeMb} MB)</span>
                          </button>
                        </div>
                      )}
                    </div>
                  </div>

                  {isDownloading && (
                    <div className="mt-2.5 w-full bg-white/5 h-1.5 rounded-full overflow-hidden">
                      <div
                        className="bg-cyan-400 h-full transition-all duration-200"
                        style={{ width: `${Math.min(100, Math.max(2, dlProg.percent))}%` }}
                      />
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </div>

      {/* User Consent Modal for STT Model Download */}
      {confirmSttDownload && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/70 backdrop-blur-sm">
          <div className="w-full max-w-md acrylic-card rounded-2xl p-6 border border-white/20 space-y-4 shadow-2xl">
            <div className="flex items-center space-x-3 text-amber-400">
              <AlertTriangle className="w-5 h-5 shrink-0" />
              <h4 className="font-bold text-white text-base">Authorize Offline STT Model Download</h4>
            </div>
            <p className="text-xs text-slate-300 leading-relaxed">
              You are initiating download of <span className="text-white font-semibold">{confirmSttDownload.name}</span> (~{(confirmSttDownload.file_size_bytes / (1024 * 1024)).toFixed(0)} MB) from HuggingFace (`ggerganov/whisper.cpp`).
            </p>
            <div className="p-3 rounded-xl bg-white/5 border border-white/10 text-[11px] text-slate-300 space-y-1 font-mono">
              <div>File: {confirmSttDownload.file_name}</div>
              <div>Est. RAM: {confirmSttDownload.ram_required_mb} MB</div>
              <div className="truncate">SHA-256: {confirmSttDownload.sha256}</div>
            </div>
            <div className="flex items-center justify-end space-x-3 pt-2">
              <button
                type="button"
                onClick={() => setConfirmSttDownload(null)}
                className="px-4 py-2 rounded-xl text-xs text-slate-400 hover:text-white border border-white/10"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const m = confirmSttDownload;
                  setConfirmSttDownload(null);
                  downloadSttModel(m.id).catch(() => {});
                }}
                className="px-4 py-2 rounded-xl text-xs font-semibold bg-emerald-600 hover:bg-emerald-500 text-white"
              >
                Confirm & Download
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Offline Text-to-Speech (Windows OneCore) (Phase 3.4) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center justify-between border-b border-white/5 pb-3">
          <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm">
            <Volume2 className="w-4 h-4 text-indigo-400" />
            <span>Offline Text-to-Speech (Windows OneCore)</span>
          </div>
          <div className="flex items-center space-x-2">
            {ttsStatus?.last_synthesis_ms != null && (
              <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-indigo-500/10 text-indigo-300 border border-indigo-500/20">
                {ttsStatus.last_synthesis_ms}ms synth
              </span>
            )}
            <span
              className={`text-[10px] font-mono px-2.5 py-0.5 rounded-full border uppercase ${
                !ttsStatus?.output_available
                  ? 'bg-red-500/10 text-red-300 border-red-500/30'
                  : ttsStatus?.state === 'speaking' || ttsStatus?.state === 'synthesizing'
                  ? 'bg-indigo-500/15 text-indigo-200 border-indigo-500/40'
                  : ttsStatus?.enabled
                  ? 'bg-emerald-500/10 text-emerald-300 border-emerald-500/30'
                  : 'bg-white/5 text-slate-400 border-white/10'
              }`}
            >
              {!ttsStatus?.output_available
                ? 'NO SPEAKER'
                : ttsStatus?.enabled
                ? ttsStatus.state.toUpperCase()
                : 'DISABLED'}
            </span>
          </div>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Strictly local speech synthesis using pre-installed Windows OneCore offline voices streamed through isolated CPAL WASAPI output. Zero cloud APIs, zero external neural downloads required, and manual user-triggered playback only.
        </p>

        {/* Availability Summary Badges */}
        <div className="grid grid-cols-1 md:grid-cols-3 gap-2 text-[11px] font-mono">
          <div
            className={`px-3 py-2 rounded-xl border ${
              ttsStatus?.english_voice_available
                ? 'bg-emerald-500/10 border-emerald-500/20 text-emerald-300'
                : 'bg-red-500/10 border-red-500/20 text-red-300'
            }`}
          >
            English Voices:{' '}
            {ttsVoices.filter((v) => v.is_english).length > 0
              ? `${ttsVoices.filter((v) => v.is_english).length} Installed`
              : ttsStatus?.english_voice_available
              ? 'Available'
              : 'Unavailable'}
          </div>
          <div
            className={`px-3 py-2 rounded-xl border ${
              ttsStatus?.tamil_voice_available
                ? 'bg-emerald-500/10 border-emerald-500/20 text-emerald-300'
                : 'bg-amber-500/10 border-amber-500/20 text-amber-300'
            }`}
          >
            Tamil Voice:{' '}
            {ttsStatus?.tamil_voice_available
              ? 'Microsoft Valluvar (ta-IN)'
              : 'Not Installed'}
          </div>
          <div
            className={`px-3 py-2 rounded-xl border truncate ${
              ttsStatus?.output_available
                ? 'bg-blue-500/10 border-blue-500/20 text-blue-300'
                : 'bg-red-500/10 border-red-500/20 text-red-300'
            }`}
            title={ttsStatus?.playback_device_name || 'Default Audio Output'}
          >
            Output: {ttsStatus?.playback_device_name || 'Default Windows Speaker'}
          </div>
        </div>

        {ttsError && (
          <div className="p-3 rounded-xl bg-red-500/10 border border-red-500/30 text-red-300 text-xs flex items-center justify-between space-x-2">
            <div className="flex items-center space-x-2 min-w-0">
              <VolumeX className="w-4 h-4 shrink-0" />
              <span className="truncate">{ttsError}</span>
            </div>
            <button
              type="button"
              onClick={() => clearTtsError()}
              className="text-xs underline shrink-0"
            >
              Dismiss
            </button>
          </div>
        )}

        {/* Enable Toggle */}
        <div className="flex items-center justify-between">
          <div>
            <p className="text-xs font-medium text-slate-200">Enable Offline TTS Subsystem</p>
            <p className="text-[11px] text-fluent-muted">
              Allow manual Speak triggers from Chat, HUD, and transcribed utterances.
            </p>
          </div>
          <button
            type="button"
            onClick={() => updateTtsConfig({ enabled: !ttsConfig.enabled }).catch(() => {})}
            className={`w-11 h-6 rounded-full transition-colors p-0.5 flex items-center ${
              ttsConfig.enabled ? 'bg-indigo-600 justify-end' : 'bg-slate-700 justify-start'
            }`}
          >
            <div className="w-4 h-4 rounded-full bg-white shadow-md" />
          </button>
        </div>

        {/* Language & Voice Controls */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="space-y-1.5">
            <label className="text-xs font-medium text-slate-300">Default Script Routing</label>
            <select
              aria-label="TTS Default Language"
              value={ttsConfig.language}
              onChange={(e) =>
                updateTtsConfig({
                  language: e.target.value as TtsLanguage,
                  clearVoiceOverride: true,
                }).catch(() => {})
              }
              className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-indigo-500 font-mono"
            >
              <option value="auto">Auto by Script (Tamil → Valluvar, English → Preferred)</option>
              <option value="english">English Only (en-US / en-IN)</option>
              <option value="tamil">Tamil Only (ta-IN Valluvar)</option>
            </select>
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-medium text-slate-300">
              Installed Offline Voice ({ttsVoices.length})
            </label>
            <select
              aria-label="TTS Installed Voice"
              value={ttsConfig.voice_id || ''}
              onChange={(e) => {
                const v = e.target.value;
                updateTtsConfig(
                  v ? { voiceId: v } : { clearVoiceOverride: true }
                ).catch(() => {});
              }}
              className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-indigo-500 font-mono"
            >
              <option value="">Automatic Best Match for Language</option>
              {ttsVoices.map((voice) => (
                <option key={voice.id} value={voice.id}>
                  [{voice.language}] {voice.name} ({voice.gender})
                </option>
              ))}
            </select>
          </div>
        </div>

        {/* Rate & Volume Sliders */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4 pt-2 border-t border-white/5">
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-slate-200">Speech Rate</span>
              <span className="font-mono text-indigo-300 font-bold">
                {ttsConfig.rate > 0 ? `+${ttsConfig.rate}` : ttsConfig.rate}
              </span>
            </div>
            <input
              aria-label="TTS Speech Rate"
              type="range"
              min="-5"
              max="5"
              step="1"
              value={ttsConfig.rate}
              onChange={(e) =>
                updateTtsConfig({ rate: parseInt(e.target.value, 10) }).catch(() => {})
              }
              className="w-full accent-indigo-500 cursor-pointer h-1.5 bg-slate-700 rounded-lg"
            />
            <div className="flex justify-between text-[10px] text-slate-500 font-mono">
              <span>-5 (Slower)</span>
              <span>0 (Normal)</span>
              <span>+5 (Faster)</span>
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-slate-200">Output Volume</span>
              <span className="font-mono text-indigo-300 font-bold">{ttsConfig.volume}%</span>
            </div>
            <input
              aria-label="TTS Volume"
              type="range"
              min="0"
              max="100"
              step="5"
              value={ttsConfig.volume}
              onChange={(e) =>
                updateTtsConfig({ volume: parseInt(e.target.value, 10) }).catch(() => {})
              }
              className="w-full accent-indigo-500 cursor-pointer h-1.5 bg-slate-700 rounded-lg"
            />
            <div className="flex justify-between text-[10px] text-slate-500 font-mono">
              <span>0% (Mute)</span>
              <span>50%</span>
              <span>100%</span>
            </div>
          </div>
        </div>

        {/* Manual Test & Playback Controls */}
        <div className="pt-3 border-t border-white/5 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={!ttsConfig.enabled}
              onClick={() =>
                speakText(
                  'NEXORA AI offline voice test operating normally on Windows OneCore.',
                  { language: 'english', interrupt: true }
                ).catch(() => {})
              }
              className="px-3 py-1.5 rounded-lg text-xs font-medium bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white flex items-center space-x-1.5"
            >
              <Play className="w-3 h-3" />
              <span>Test English</span>
            </button>
            <button
              type="button"
              disabled={!ttsConfig.enabled || !ttsStatus?.tamil_voice_available}
              onClick={() =>
                speakText('வணக்கம், நான் நெக்ஸோரா ஆஃப்லைன் குரல் உதவியாளர்.', {
                  language: 'tamil',
                  interrupt: true,
                }).catch(() => {})
              }
              className="px-3 py-1.5 rounded-lg text-xs font-medium bg-cyan-700 hover:bg-cyan-600 disabled:opacity-40 text-white flex items-center space-x-1.5"
            >
              <Play className="w-3 h-3" />
              <span>Test Tamil</span>
            </button>
          </div>

          <div className="flex items-center space-x-2">
            {ttsStatus?.state === 'paused' ? (
              <button
                type="button"
                onClick={() => resumeSpeech()}
                className="px-2.5 py-1.5 rounded-lg text-xs bg-emerald-600 hover:bg-emerald-500 text-white flex items-center space-x-1"
              >
                <Play className="w-3 h-3" />
                <span>Resume</span>
              </button>
            ) : (
              ttsStatus?.state === 'speaking' && (
                <button
                  type="button"
                  onClick={() => pauseSpeech()}
                  className="px-2.5 py-1.5 rounded-lg text-xs bg-amber-600 hover:bg-amber-500 text-white flex items-center space-x-1"
                >
                  <Pause className="w-3 h-3" />
                  <span>Pause</span>
                </button>
              )
            )}
            <button
              type="button"
              onClick={() => stopSpeech()}
              className="px-2.5 py-1.5 rounded-lg text-xs bg-red-600/80 hover:bg-red-500 text-white flex items-center space-x-1"
            >
              <Square className="w-3 h-3" />
              <span>Stop Speech</span>
            </button>
          </div>
        </div>

        <p className="text-[11px] text-fluent-muted leading-relaxed">
          Honest limitation: English voices (`David`, `Zira`, `Mark`, `Ravi`, `Heera`) silently skip Tamil Unicode script, so Auto mode automatically routes Tamil script to `Microsoft Valluvar (ta-IN)`. Mixed Tanglish uses `Valluvar`, whose Latin-word pronunciation has a noticeable Indian-Tamil accent compared to dedicated neural models.
        </p>
      </div>

      {/* Barge-In & Voice Conversation Controls (Phase 3.5) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center justify-between border-b border-white/5 pb-3">
          <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm">
            <Zap className="w-4 h-4 text-amber-400" />
            <span>Barge-In &amp; Voice Conversation Control</span>
          </div>
          <span className="text-[10px] font-mono px-2.5 py-0.5 rounded-full border uppercase bg-amber-500/10 text-amber-300 border-amber-500/30">
            {conversationStatus ? conversationStatus.state.replace('_', ' ') : 'IDLE'}
          </span>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Monitors microphone audio during active TTS playback using RNNoise, VAD, impulse/click filtering, and playback-reference envelope gating so genuine human interruptions immediately halt TTS (&lt; 300ms target) and route cleanly into offline STT.
        </p>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2 text-[11px] font-mono">
          <div className="px-3 py-2 rounded-xl border bg-amber-500/10 border-amber-500/20 text-amber-200">
            Interruptions: {conversationStatus?.interruption_count ?? 0}
          </div>
          <div className="px-3 py-2 rounded-xl border bg-emerald-500/10 border-emerald-500/20 text-emerald-200">
            False Triggers Blocked: {conversationStatus?.false_trigger_suppressed_count ?? 0}
          </div>
          <div className="px-3 py-2 rounded-xl border bg-cyan-500/10 border-cyan-500/20 text-cyan-200">
            Last Cancel:{' '}
            {conversationStatus?.last_interruption_latency_ms != null
              ? `${conversationStatus.last_interruption_latency_ms} ms`
              : 'N/A'}
          </div>
        </div>

        <div className="flex items-center justify-between">
          <div>
            <p className="text-xs font-medium text-slate-200">Enable Playback Barge-In</p>
            <p className="text-[11px] text-fluent-muted">
              Allow human speech detected during active TTS playback to cancel audio and capture command.
            </p>
          </div>
          <button
            type="button"
            onClick={() =>
              updateBargeInConfig({
                enabled: !(conversationStatus?.barge_in_enabled ?? true),
              })
            }
            className={`w-11 h-6 rounded-full transition-colors p-0.5 flex items-center ${
              conversationStatus?.barge_in_enabled ?? true
                ? 'bg-amber-500 justify-end'
                : 'bg-slate-700 justify-start'
            }`}
          >
            <div className="w-4 h-4 rounded-full bg-white shadow-md" />
          </button>
        </div>

        <div className="flex items-center justify-between">
          <div>
            <p className="text-xs font-medium text-slate-200">Automatic AI Voice Reply (Phase 3.6)</p>
            <p className="text-[11px] text-fluent-muted">
              Automatically route transcribed voice turns into NEXORA AI &amp; speak replies offline while resuming listening.
            </p>
          </div>
          <button
            type="button"
            onClick={() =>
              setVoiceAutoReply(!(conversationStatus?.auto_voice_reply ?? true))
            }
            className={`w-11 h-6 rounded-full transition-colors p-0.5 flex items-center ${
              conversationStatus?.auto_voice_reply ?? true
                ? 'bg-cyan-500 justify-end'
                : 'bg-slate-700 justify-start'
            }`}
          >
            <div className="w-4 h-4 rounded-full bg-white shadow-md" />
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="space-y-1.5">
            <label className="text-xs font-medium text-slate-300">Acoustic Output Profile</label>
            <select
              aria-label="Barge-In Environment Mode"
              value={conversationStatus?.environment_mode || 'headset'}
              onChange={(e) =>
                updateBargeInConfig({
                  environmentMode: e.target.value as BargeInEnvironmentMode,
                })
              }
              className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 focus:outline-none focus:border-amber-500 font-mono"
            >
              <option value="headset">USB / Wired Headset (Recommended — Fast Trigger)</option>
              <option value="speaker">Open Laptop Speakers (Strict Playback Masking)</option>
            </select>
          </div>

          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-slate-200">Interruption Sensitivity</span>
              <span className="font-mono text-amber-300 font-bold">
                {Math.round((conversationStatus?.barge_in_sensitivity ?? 0.55) * 100)}%
              </span>
            </div>
            <input
              aria-label="Barge-In Sensitivity"
              type="range"
              min="0.1"
              max="0.95"
              step="0.05"
              value={conversationStatus?.barge_in_sensitivity ?? 0.55}
              onChange={(e) =>
                updateBargeInConfig({ sensitivity: parseFloat(e.target.value) })
              }
              className="w-full accent-amber-500 cursor-pointer h-1.5 bg-slate-700 rounded-lg"
            />
            <div className="flex justify-between text-[10px] text-slate-500 font-mono">
              <span>Strict (Blocks Noise)</span>
              <span>Balanced (55%)</span>
              <span>Fast (120ms)</span>
            </div>
          </div>
        </div>

        <p className="text-[11px] text-fluent-muted leading-relaxed">
          Engineering disclosure: Speaker mode uses playback-envelope masking and echo-tail suppression rather than nonlinear adaptive acoustic echo cancellation (NLMS AEC). Use a USB headset for optimal barge-in responsiveness without speaker bleed.
        </p>
      </div>

      {/* Windows Credential Manager Security Vault */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm border-b border-white/5 pb-3">
          <KeyRound className="w-4 h-4 text-emerald-400" />
          <span>Windows Credential Manager (Zero Plaintext Vault)</span>
        </div>

        <p className="text-xs text-slate-300 leading-relaxed">
          Cloud provider API keys are written directly to the Windows OS credential storage (`wincred`). Keys never touch configuration files, databases, or logs in plaintext.
        </p>

        <form onSubmit={handleSaveCredential} className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            {(['openai', 'anthropic', 'gemini'] as const).map((prov) => (
              <button
                type="button"
                key={prov}
                onClick={() => setProvider(prov)}
                className={`py-2 px-3 rounded-xl border text-xs font-medium capitalize transition-all ${
                  provider === prov
                    ? 'bg-blue-600/20 border-blue-500/50 text-blue-400 shadow-sm'
                    : 'bg-white/5 border-white/10 text-slate-400 hover:text-white'
                }`}
              >
                {prov}
              </button>
            ))}
          </div>

          <div className="space-y-1">
            <label className="text-xs font-medium text-slate-300">
              {provider.toUpperCase()} API Key
            </label>
            <div className="flex items-center space-x-2">
              <div className="relative flex-1">
                <Lock className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-3" />
                <input
                  type="password"
                  value={apiKeyInput}
                  onChange={(e) => setApiKeyInput(e.target.value)}
                  placeholder={`Enter ${provider.toUpperCase()} Secret Key`}
                  className="w-full bg-fluent-surface/80 border border-white/10 rounded-xl pl-9 pr-4 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-blue-500 font-mono"
                />
              </div>
              <button
                type="submit"
                className="bg-emerald-600 hover:bg-emerald-500 text-white px-4 py-2 rounded-xl text-xs font-medium flex items-center space-x-1.5 transition-colors shadow-sm"
              >
                <Save className="w-3.5 h-3.5" />
                <span>Save to WinCred</span>
              </button>
            </div>
          </div>

          {statusMessage && (
            <div
              className={`p-3 rounded-xl text-xs flex items-center space-x-2 ${
                saveSuccess
                  ? 'bg-emerald-500/10 text-emerald-300 border border-emerald-500/20'
                  : 'bg-red-500/10 text-red-300 border border-red-500/20'
              }`}
            >
              {saveSuccess && <Check className="w-4 h-4 text-emerald-400" />}
              <span>{statusMessage}</span>
            </div>
          )}
        </form>
      </div>
    </div>
  );
};
