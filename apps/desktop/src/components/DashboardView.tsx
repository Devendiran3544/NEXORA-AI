import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { ResourceMonitor } from './ResourceMonitor';
import { ModuleCard } from './ModuleCard';
import { Sparkles, ShieldCheck, ArrowRight } from 'lucide-react';

export const DashboardView: React.FC = () => {
  const { modules, setActiveTab, sendMessage } = useAppStore();
  const [quickPrompt, setQuickPrompt] = React.useState('');

  const handleQuickSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickPrompt.trim()) return;
    sendMessage(quickPrompt);
    setQuickPrompt('');
    setActiveTab('chat');
  };

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6">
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
