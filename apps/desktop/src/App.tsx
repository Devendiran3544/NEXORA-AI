import React, { useEffect } from 'react';
import { useAppStore } from './store/useAppStore';
import { Header } from './components/Header';
import { Sidebar } from './components/Sidebar';
import { DashboardView } from './components/DashboardView';
import { ChatView } from './components/ChatView';
import { ModelManagerView } from './components/ModelManagerView';
import { ModulesView } from './components/ModulesView';
import { SettingsView } from './components/SettingsView';
import { HudView } from './components/HudView';
import { WorkspaceView } from './components/WorkspaceView';

export const App: React.FC = () => {
  const {
    uiMode,
    activeTab,
    loadConfig,
    refreshHealth,
    loadModules,
    loadConversations,
    loadModels,
    loadRoutingMode,
    refreshConversationStatus,
    loadAssistantWorkspace,
    initVoiceListener,
    initSttListeners,
    initTtsListener,
    initConversationListener,
    initAiStreamListener,
  } = useAppStore();

  useEffect(() => {
    // Initial bootstrap sequence
    loadConfig();
    refreshHealth();
    loadModules();
    loadConversations();
    loadModels();
    loadRoutingMode();
    refreshConversationStatus();
    loadAssistantWorkspace();

    const cleanups = [
      initVoiceListener(),
      initSttListeners(),
      initTtsListener(),
      initConversationListener(),
      initAiStreamListener(),
    ];

    // Heartbeat for hardware telemetry (CPU, RAM)
    const interval = setInterval(() => {
      refreshHealth();
    }, 4000);

    return () => {
      clearInterval(interval);
      cleanups.forEach((p) => {
        p.then((unlisten) => {
          if (unlisten) unlisten();
        });
      });
    };
  }, [
    loadConfig,
    refreshHealth,
    loadModules,
    loadConversations,
    loadModels,
    loadRoutingMode,
    refreshConversationStatus,
    loadAssistantWorkspace,
    initVoiceListener,
    initSttListeners,
    initTtsListener,
    initConversationListener,
    initAiStreamListener,
  ]);

  // Mode B: Futuristic Floating HUD
  if (uiMode === 'futuristic_hud') {
    return (
      <div className="w-screen h-screen flex flex-col bg-black text-slate-100 overflow-hidden">
        <Header />
        <HudView />
      </div>
    );
  }

  // Mode A: Windows 11 Fluent Desktop
  return (
    <div className="w-screen h-screen flex flex-col bg-[#0d121a] text-slate-100 overflow-hidden font-sans">
      <Header />
      <div className="flex-1 flex overflow-hidden">
        <Sidebar />
        <main className="flex-1 flex overflow-hidden bg-fluent-dark">
          {activeTab === 'dashboard' && <DashboardView />}
          {activeTab === 'chat' && <ChatView />}
          {activeTab === 'workspace' && <WorkspaceView />}
          {activeTab === 'models' && <ModelManagerView />}
          {activeTab === 'modules' && <ModulesView />}
          {activeTab === 'settings' && <SettingsView />}
        </main>
      </div>
    </div>
  );
};

export default App;
