import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { IpcClient } from '../services/ipcClient';
import { RoutingMode } from '@nexora/shared-types';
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
  } = useAppStore();

  const [provider, setProvider] = useState<'openai' | 'anthropic' | 'gemini'>('openai');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [saveSuccess, setSaveSuccess] = useState(false);
  const [statusMessage, setStatusMessage] = useState('');
  const [selectedDevice, setSelectedDevice] = useState<string>('');

  useEffect(() => {
    loadRoutingMode();
    loadVoiceDevices();
  }, [loadRoutingMode, loadVoiceDevices]);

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
