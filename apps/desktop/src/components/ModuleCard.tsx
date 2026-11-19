import React from 'react';
import { ModuleSummary } from '@nexora/shared-types';
import { useAppStore } from '../store/useAppStore';
import { Activity, Database, Mic, ShieldAlert, Cpu } from 'lucide-react';

interface ModuleCardProps {
  module: ModuleSummary;
}

const iconMap: Record<string, React.ComponentType<{ className?: string }>> = {
  Activity,
  Database,
  Mic,
  Cpu,
};

export const ModuleCard: React.FC<ModuleCardProps> = ({ module }) => {
  const { toggleModule } = useAppStore();
  const IconComponent = iconMap[module.manifest.iconName] || Activity;
  const isActive = module.state === 'active';

  return (
    <div className="acrylic-card rounded-2xl p-5 border border-white/10 flex flex-col justify-between hover:border-white/20 transition-all duration-300">
      <div>
        <div className="flex items-center justify-between mb-3">
          <div className="w-10 h-10 rounded-xl bg-blue-500/10 border border-blue-500/20 flex items-center justify-center text-blue-400">
            <IconComponent className="w-5 h-5" />
          </div>
          <button
            onClick={() => toggleModule(module.manifest.id, !isActive)}
            className={`w-11 h-6 flex items-center rounded-full p-1 transition-colors duration-300 ${
              isActive ? 'bg-blue-600 justify-end' : 'bg-slate-700 justify-start'
            }`}
            title={isActive ? 'Deactivate Module' : 'Activate Module'}
          >
            <div className="w-4 h-4 rounded-full bg-white shadow-md transition-all" />
          </button>
        </div>

        <h4 className="font-semibold text-sm text-slate-100">{module.manifest.name}</h4>
        <p className="text-xs text-fluent-muted mt-1 leading-relaxed line-clamp-2">
          {module.manifest.description}
        </p>
      </div>

      <div className="mt-4 pt-3 border-t border-white/5 flex items-center justify-between text-[11px]">
        <span
          className={`px-2 py-0.5 rounded-full font-medium capitalize ${
            isActive
              ? 'bg-emerald-500/10 text-emerald-400 border border-emerald-500/20'
              : 'bg-slate-500/10 text-slate-400 border border-slate-500/20'
          }`}
        >
          {module.state}
        </span>
        <span className="text-fluent-muted font-mono">v{module.manifest.version}</span>
      </div>
    </div>
  );
};
