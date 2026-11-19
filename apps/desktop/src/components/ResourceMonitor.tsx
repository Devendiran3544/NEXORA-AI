import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { Cpu, HardDrive, Shield } from 'lucide-react';

export const ResourceMonitor: React.FC = () => {
  const { health } = useAppStore();

  if (!health) {
    return (
      <div className="acrylic-card rounded-2xl p-5 animate-pulse text-sm text-fluent-muted">
        Loading hardware telemetry...
      </div>
    );
  }

  const memoryUsedGb = (health.memory.usedMb / 1024).toFixed(2);
  const memoryTotalGb = (health.memory.totalMb / 1024).toFixed(2);
  const memoryPct = Math.min(100, Math.max(0, health.memory.pressurePct));

  return (
    <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-4">
      <div className="flex items-center justify-between">
        <h3 className="text-sm font-semibold text-slate-200">Hardware Resource Monitor</h3>
        <span className="text-[11px] px-2 py-0.5 rounded-full bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 font-medium capitalize">
          {health.status}
        </span>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {/* CPU Meter */}
        <div className="bg-fluent-surface/40 p-3.5 rounded-xl border border-white/5 space-y-2">
          <div className="flex items-center justify-between text-xs">
            <div className="flex items-center space-x-2 text-slate-300">
              <Cpu className="w-4 h-4 text-cyan-400" />
              <span className="font-medium">AMD Ryzen 3 3300U</span>
            </div>
            <span className="text-cyan-400 font-semibold">{health.cpu.usagePct.toFixed(1)}%</span>
          </div>
          <div className="w-full bg-white/5 h-2 rounded-full overflow-hidden">
            <div
              className="bg-gradient-to-r from-cyan-500 to-blue-500 h-full rounded-full transition-all duration-500"
              style={{ width: `${Math.max(5, health.cpu.usagePct)}%` }}
            />
          </div>
          <p className="text-[10px] text-fluent-muted">
            {health.cpu.logicalProcessors} Logical Cores (3 allocated to AI, 1 reserved for OS)
          </p>
        </div>

        {/* RAM Meter */}
        <div className="bg-fluent-surface/40 p-3.5 rounded-xl border border-white/5 space-y-2">
          <div className="flex items-center justify-between text-xs">
            <div className="flex items-center space-x-2 text-slate-300">
              <HardDrive className="w-4 h-4 text-emerald-400" />
              <span className="font-medium">System RAM</span>
            </div>
            <span className="text-emerald-400 font-semibold">{memoryPct.toFixed(0)}%</span>
          </div>
          <div className="w-full bg-white/5 h-2 rounded-full overflow-hidden">
            <div
              className={`h-full rounded-full transition-all duration-500 ${
                memoryPct > 85
                  ? 'bg-red-500'
                  : memoryPct > 70
                  ? 'bg-amber-400'
                  : 'bg-gradient-to-r from-emerald-500 to-cyan-500'
              }`}
              style={{ width: `${memoryPct}%` }}
            />
          </div>
          <p className="text-[10px] text-fluent-muted">
            {memoryUsedGb} GB used / {memoryTotalGb} GB usable (~2GB VRAM reserved)
          </p>
        </div>
      </div>

      <div className="flex items-center space-x-2 text-[11px] text-slate-400 pt-1">
        <Shield className="w-3.5 h-3.5 text-blue-400" />
        <span>Enforced ceiling: 1500 MB memory pool limit active.</span>
      </div>
    </div>
  );
};
