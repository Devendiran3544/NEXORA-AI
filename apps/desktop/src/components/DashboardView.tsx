import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { ResourceMonitor } from './ResourceMonitor';
import { ModuleCard } from './ModuleCard';
import {
  Sparkles,
  ShieldCheck,
  ArrowRight,
  ShieldAlert,
  Check,
  X,
  CheckSquare,
  HardDrive,
} from 'lucide-react';

export const DashboardView: React.FC = () => {
  const {
    modules,
    setActiveTab,
    sendMessage,
    pendingConfirmations,
    resolveConfirmation,
    tasks,
    windowsOverview,
  } = useAppStore();
  const [quickPrompt, setQuickPrompt] = React.useState('');

  const pendingTasks = tasks.filter((t) => t.status === 'pending').length;

  const handleQuickSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickPrompt.trim()) return;
    sendMessage(quickPrompt);
    setQuickPrompt('');
    setActiveTab('chat');
  };

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6">
      {pendingConfirmations.length > 0 && (
        <div className="space-y-2">
          {pendingConfirmations.map((conf) => (
            <div
              key={conf.action_id}
              className="rounded-2xl p-4 bg-amber-500/10 border border-amber-500/40 flex flex-wrap items-center justify-between gap-3"
            >
              <div className="flex items-start space-x-3">
                <ShieldAlert className="w-5 h-5 text-amber-400 shrink-0 mt-0.5" />
                <div>
                  <div className="text-xs font-semibold text-amber-300 uppercase">
                    Pending Confirmation ({conf.intent_kind})
                  </div>
                  <p className="text-sm text-slate-100">{conf.description}</p>
                </div>
              </div>
              <div className="flex items-center space-x-2">
                <button
                  type="button"
                  onClick={() => resolveConfirmation(true, conf.action_id)}
                  className="px-3 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-400 text-black text-xs font-semibold flex items-center space-x-1"
                >
                  <Check className="w-3.5 h-3.5" />
                  <span>Confirm</span>
                </button>
                <button
                  type="button"
                  onClick={() => resolveConfirmation(false, conf.action_id)}
                  className="px-3 py-1.5 rounded-xl bg-white/10 hover:bg-white/20 text-slate-200 text-xs flex items-center space-x-1"
                >
                  <X className="w-3.5 h-3.5" />
                  <span>Cancel</span>
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
      {/* Welcome Banner */}
      <div className="acrylic-card rounded-3xl p-6 border border-white/10 relative overflow-hidden bg-gradient-to-r from-blue-900/30 via-fluent-card to-slate-900/60">
        <div className="max-w-2xl space-y-2 relative z-10">
          <div className="inline-flex items-center space-x-2 px-3 py-1 rounded-full bg-blue-500/10 text-blue-400 text-xs font-medium border border-blue-500/20">
            <Sparkles className="w-3.5 h-3.5" />
            <span>Commercial Foundation Phase Initialized</span>
          </div>
          <h2 className="text-2xl font-bold tracking-tight text-white">
            NEXORA AI Command Center
          </h2>
          <p className="text-sm text-slate-300 leading-relaxed">
            Offline-first hybrid intelligence designed for Windows 11. Orchestrating local edge models and secure cloud services with hardware-bounded resource control.
          </p>

          <form onSubmit={handleQuickSubmit} className="pt-2 flex items-center space-x-2">
            <input
              type="text"
              value={quickPrompt}
              onChange={(e) => setQuickPrompt(e.target.value)}
              placeholder="Ask anything or enter a system command..."
              className="flex-1 bg-fluent-surface/80 border border-white/15 rounded-xl px-4 py-2.5 text-sm text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-blue-500 transition-colors"
            />
            <button
              type="submit"
              className="bg-blue-600 hover:bg-blue-500 text-white px-4 py-2.5 rounded-xl text-sm font-medium flex items-center space-x-1.5 transition-colors shadow-lg shadow-blue-600/30"
            >
              <span>Execute</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </form>
        </div>
      </div>

      {/* Hardware Telemetry Section */}
      <ResourceMonitor />

      {/* Productivity & Windows Quick Strip */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <button
          type="button"
          onClick={() => setActiveTab('workspace')}
          className="text-left acrylic-card rounded-2xl p-4 border border-white/10 hover:border-blue-500/40 transition-colors flex items-center justify-between"
        >
          <div className="flex items-center space-x-3">
            <div className="w-9 h-9 rounded-xl bg-blue-500/15 border border-blue-500/30 flex items-center justify-center text-blue-400">
              <CheckSquare className="w-4 h-4" />
            </div>
            <div>
              <div className="text-sm font-semibold text-white">Tasks, Encrypted Memory & Docs</div>
              <div className="text-xs text-fluent-muted">
                {pendingTasks} active task{pendingTasks === 1 ? '' : 's'} • Offline knowledge search
              </div>
            </div>
          </div>
          <ArrowRight className="w-4 h-4 text-slate-400" />
        </button>

        <button
          type="button"
          onClick={() => setActiveTab('workspace')}
          className="text-left acrylic-card rounded-2xl p-4 border border-white/10 hover:border-cyan-500/40 transition-colors flex items-center justify-between"
        >
          <div className="flex items-center space-x-3">
            <div className="w-9 h-9 rounded-xl bg-cyan-500/15 border border-cyan-500/30 flex items-center justify-center text-cyan-400">
              <HardDrive className="w-4 h-4" />
            </div>
            <div>
              <div className="text-sm font-semibold text-white">Windows Controls & Telemetry</div>
              <div className="text-xs text-fluent-muted">
                {windowsOverview
                  ? `C: ${windowsOverview.system_drive_free_gb.toFixed(1)} GB free • Vol ${
                      windowsOverview.volume_percent ?? '--'
                    }%`
                  : 'Curated app launcher & master volume'}
              </div>
            </div>
          </div>
          <ArrowRight className="w-4 h-4 text-slate-400" />
        </button>
      </div>

      {/* Installed AI Modules */}
      <div className="space-y-3">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-sm font-semibold text-slate-200">Registered Modules</h3>
            <p className="text-xs text-fluent-muted">Extensible capability components running within isolated sandboxes</p>
          </div>
          <button
            onClick={() => setActiveTab('modules')}
            className="text-xs text-blue-400 hover:text-blue-300 font-medium"
          >
            View All ({modules.length})
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {modules.map((mod) => (
            <ModuleCard key={mod.manifest.id} module={mod} />
          ))}
        </div>
      </div>

      {/* Security Engine Status */}
      <div className="acrylic-card rounded-2xl p-5 border border-white/10 flex items-center justify-between">
        <div className="flex items-center space-x-3">
          <div className="w-10 h-10 rounded-xl bg-emerald-500/10 border border-emerald-500/20 flex items-center justify-center text-emerald-400">
            <ShieldCheck className="w-5 h-5" />
          </div>
          <div>
            <h4 className="text-sm font-semibold text-slate-200">Security Engine Active</h4>
            <p className="text-xs text-fluent-muted">
              Windows Credential Manager integration active • Tamper-evident SHA-256 audit log enabled • Zero plaintext keys
            </p>
          </div>
        </div>
        <span className="text-xs bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 px-3 py-1 rounded-full font-medium">
          Verified
        </span>
      </div>
    </div>
  );
};
