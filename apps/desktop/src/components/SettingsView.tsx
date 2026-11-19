import React, { useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { IpcClient } from '../services/ipcClient';
import { KeyRound, Shield, Cpu, HardDrive, Check, Lock, Save } from 'lucide-react';

export const SettingsView: React.FC = () => {
  const { config, updateConfig } = useAppStore();

  const [provider, setProvider] = useState<'openai' | 'anthropic' | 'gemini'>('openai');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [saveSuccess, setSaveSuccess] = useState(false);
  const [statusMessage, setStatusMessage] = useState('');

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

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6 max-w-4xl">
      <div>
        <h2 className="text-xl font-bold text-white">Platform Settings & Security Vault</h2>
        <p className="text-xs text-fluent-muted">
          Configure hardware boundaries, AI routing, and Windows Credential Manager storage.
        </p>
      </div>

      {/* Hardware Limits (Tuned for AMD 3300U) */}
      <div className="acrylic-card rounded-2xl p-6 border border-white/10 space-y-5">
        <div className="flex items-center space-x-3 text-slate-100 font-semibold text-sm border-b border-white/5 pb-3">
          <Cpu className="w-4 h-4 text-cyan-400" />
          <span>Hardware & Thread Governance (AMD Ryzen 3 3300U)</span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          <div className="space-y-2">
            <div className="flex justify-between text-xs">
              <span className="text-slate-300 font-medium">Inference Thread Ceiling</span>
              <span className="text-cyan-400 font-mono font-bold">{config.maxCpuInferenceThreads} Threads</span>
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
              Capped at 3 to preserve Core 0 for OS audio, mouse, and WebView2 responsiveness.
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
              max="4096"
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
            <span className="text-xs font-medium text-slate-200">Enforce Offline-Only Mode</span>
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
