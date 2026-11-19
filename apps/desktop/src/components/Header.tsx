import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { Cpu, HardDrive, ShieldCheck, Sparkles, Orbit, Layers } from 'lucide-react';

export const Header: React.FC = () => {
  const { health, uiMode, setUiMode, config, routingMode } = useAppStore();

  const isHud = uiMode === 'futuristic_hud';

  return (
    <header className="h-14 border-b border-white/10 px-6 flex items-center justify-between bg-fluent-card/80 backdrop-blur-mica z-20">
      <div className="flex items-center space-x-3">
        <div className="w-8 h-8 rounded-lg bg-gradient-to-tr from-blue-600 to-cyan-400 flex items-center justify-center font-bold text-white shadow-md shadow-blue-500/20">
          N
        </div>
        <div>
          <div className="flex items-center space-x-2">
            <span className="font-semibold text-sm tracking-wide text-white">NEXORA AI</span>
            <span className="text-[10px] bg-blue-500/20 text-blue-300 font-medium px-1.5 py-0.5 rounded border border-blue-500/30">
              v{config?.version || '0.2.0'}
            </span>
            <span className="hidden sm:inline-flex text-[10px] bg-cyan-500/10 text-cyan-400 font-mono px-2 py-0.5 rounded border border-cyan-500/20 items-center space-x-1">
              <Layers className="w-3 h-3" />
              <span className="uppercase">{routingMode.replace('_', ' ')}</span>
            </span>
          </div>
          <p className="text-[10px] text-fluent-muted hidden sm:block">One AI. Complete Digital Intelligence.</p>
        </div>
      </div>

      <div className="flex items-center space-x-4">
        {/* Hardware telemetry pills */}
        {health && (
          <div className="hidden md:flex items-center space-x-3 text-xs bg-fluent-surface/60 px-3 py-1.5 rounded-full border border-white/5">
            <div className="flex items-center space-x-1.5 text-slate-300">
              <Cpu className="w-3.5 h-3.5 text-cyan-400" />
              <span>CPU: {health.cpu.usagePct.toFixed(0)}%</span>
            </div>
            <div className="w-px h-3 bg-white/10" />
            <div className="flex items-center space-x-1.5 text-slate-300">
              <HardDrive className="w-3.5 h-3.5 text-emerald-400" />
              <span>RAM: {(health.memory.usedMb / 1024).toFixed(1)} / {(health.memory.totalMb / 1024).toFixed(1)} GB</span>
            </div>
            <div className="w-px h-3 bg-white/10" />
            <div className="flex items-center space-x-1 text-emerald-400">
              <ShieldCheck className="w-3.5 h-3.5" />
              <span className="text-[11px] font-medium">Secured</span>
            </div>
          </div>
        )}

        {/* UI Mode Toggle Button */}
        <button
          onClick={() => setUiMode(isHud ? 'fluent_desktop' : 'futuristic_hud')}
          className={`flex items-center space-x-2 text-xs px-3 py-1.5 rounded-lg border transition-all ${
            isHud
              ? 'bg-cyan-500/20 border-cyan-400/50 text-cyan-300 shadow-sm shadow-cyan-500/20'
              : 'bg-white/5 border-white/10 text-slate-300 hover:bg-white/10'
          }`}
          title="Switch between Windows 11 Fluent Desktop and Futuristic HUD"
        >
          {isHud ? <Orbit className="w-3.5 h-3.5 text-cyan-400 animate-spin" /> : <Sparkles className="w-3.5 h-3.5 text-blue-400" />}
          <span className="font-medium">{isHud ? 'HUD Mode' : 'Fluent Mode'}</span>
        </button>
      </div>
    </header>
  );
};
