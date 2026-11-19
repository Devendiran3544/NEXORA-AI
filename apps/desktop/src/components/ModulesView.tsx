import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { ModuleCard } from './ModuleCard';
import { Layers, ShieldCheck } from 'lucide-react';

export const ModulesView: React.FC = () => {
  const { modules } = useAppStore();

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6 max-w-6xl">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white flex items-center space-x-2">
            <Layers className="w-5 h-5 text-blue-400" />
            <span>NEXORA Module Registry</span>
          </h2>
          <p className="text-xs text-fluent-muted">
            Micro-kernel modules governed by capability permissions and lifecycle state boundaries.
          </p>
        </div>
        <div className="flex items-center space-x-1.5 text-xs text-emerald-400 bg-emerald-500/10 px-3 py-1.5 rounded-full border border-emerald-500/20 font-medium">
          <ShieldCheck className="w-4 h-4" />
          <span>Capability Sandbox Enforced</span>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
        {modules.map((mod) => (
          <ModuleCard key={mod.manifest.id} module={mod} />
        ))}
      </div>
    </div>
  );
};
