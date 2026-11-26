import React from 'react';
import { useAppStore } from '../store/useAppStore';
import {
  LayoutDashboard,
  Layers,
  MessageSquare,
  Settings,
  Cpu,
  CheckSquare,
} from 'lucide-react';

export const Sidebar: React.FC = () => {
  const { activeTab, setActiveTab, tasks, pendingConfirmations } = useAppStore();

  const pendingTaskCount = tasks.filter((t) => t.status === 'pending').length;

  const navItems = [
    { id: 'dashboard', label: 'Dashboard', icon: LayoutDashboard },
    { id: 'chat', label: 'AI Workspace', icon: MessageSquare },
    { id: 'workspace', label: 'Tasks & OS', icon: CheckSquare },
    { id: 'models', label: 'Model Manager', icon: Cpu },
    { id: 'modules', label: 'Module Hub', icon: Layers },
    { id: 'settings', label: 'Settings', icon: Settings },
  ] as const;

  return (
    <aside className="w-56 border-r border-white/10 bg-fluent-dark/95 flex flex-col justify-between p-3 select-none">
      <nav className="space-y-1">
        {navItems.map((item) => {
          const Icon = item.icon;
          const isActive = activeTab === item.id;
          return (
            <button
              key={item.id}
              onClick={() => setActiveTab(item.id)}
              className={`w-full flex items-center justify-between px-3 py-2.5 rounded-lg text-sm font-medium transition-colors ${
                isActive
                  ? 'bg-blue-600/20 text-blue-400 border border-blue-500/30'
                  : 'text-slate-400 hover:text-slate-200 hover:bg-white/5'
              }`}
            >
              <span className="flex items-center space-x-3">
                <Icon className={`w-4 h-4 ${isActive ? 'text-blue-400' : 'text-slate-400'}`} />
                <span>{item.label}</span>
              </span>
              {item.id === 'workspace' && (pendingConfirmations.length > 0 || pendingTaskCount > 0) && (
                <span
                  className={`text-[10px] px-1.5 py-0.5 rounded-full font-mono ${
                    pendingConfirmations.length > 0
                      ? 'bg-amber-500/25 text-amber-300 border border-amber-400/40'
                      : 'bg-blue-500/20 text-blue-300'
                  }`}
                >
                  {pendingConfirmations.length > 0 ? pendingConfirmations.length : pendingTaskCount}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="p-3 bg-fluent-card/40 rounded-xl border border-white/5 text-[11px] text-slate-400">
        <div className="flex items-center space-x-2 text-emerald-400 font-semibold mb-1">
          <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
          <span>Offline Guard: Active</span>
        </div>
        <p className="text-[10px] text-slate-500 leading-tight">
          Local models execute within hardware boundaries.
        </p>
      </div>
    </aside>
  );
};
