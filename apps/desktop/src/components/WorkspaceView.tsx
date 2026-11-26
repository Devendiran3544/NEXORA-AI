import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import {
  CheckSquare,
  Square,
  Plus,
  Trash2,
  Brain,
  FolderCheck,
  Search,
  FileText,
  ExternalLink,
  Volume2,
  VolumeX,
  Monitor,
  HardDrive,
  Cpu,
  ShieldAlert,
  Check,
  X,
  History,
  RefreshCw,
  Sparkles,
} from 'lucide-react';

export const WorkspaceView: React.FC = () => {
  const {
    tasks,
    memories,
    approvedRoots,
    actions,
    pendingConfirmations,
    windowsOverview,
    appCatalog,
    volumeState,
    fileSearchResults,
    lastDocSummary,
    knowledgeSearchResult,
    assistantBusy,
    assistantError,
    loadAssistantWorkspace,
    refreshWindowsOverview,
    resolveConfirmation,
    createTask,
    toggleTaskStatus,
    deleteTask,
    addMemory,
    deleteMemory,
    addApprovedRoot,
    removeApprovedRoot,
    searchFiles,
    summarizeFile,
    openApprovedPath,
    launchApp,
    controlVolume,
    searchKnowledge,
    clearAssistantError,
  } = useAppStore();

  const [taskTitle, setTaskTitle] = useState('');
  const [taskPriority, setTaskPriority] = useState<'normal' | 'high' | 'low'>('normal');
  const [memoryContent, setMemoryContent] = useState('');
  const [memoryCategory, setMemoryCategory] = useState('note');
  const [rootPath, setRootPath] = useState('');
  const [rootLabel, setRootLabel] = useState('');
  const [fileQuery, setFileQuery] = useState('');
  const [knowledgeQuery, setKnowledgeQuery] = useState('');
  const [volumeSlider, setVolumeSlider] = useState<number>(volumeState?.percent ?? 50);

  useEffect(() => {
    loadAssistantWorkspace();
  }, [loadAssistantWorkspace]);

  useEffect(() => {
    if (volumeState) {
      setVolumeSlider(volumeState.percent);
    }
  }, [volumeState]);

  const handleAddTask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!taskTitle.trim()) return;
    await createTask(taskTitle.trim(), { priority: taskPriority });
    setTaskTitle('');
  };

  const handleAddMemory = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!memoryContent.trim()) return;
    await addMemory(memoryContent.trim(), { category: memoryCategory });
    setMemoryContent('');
  };

  const handleAddRoot = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!rootPath.trim()) return;
    try {
      await addApprovedRoot(rootPath.trim(), rootLabel.trim() || undefined);
      setRootPath('');
      setRootLabel('');
    } catch {
      // Error surfaced via assistantError banner
    }
  };

  const handleSearchFiles = async (e: React.FormEvent) => {
    e.preventDefault();
    await searchFiles(fileQuery.trim());
  };

  const handleSearchKnowledge = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!knowledgeQuery.trim()) return;
    await searchKnowledge(knowledgeQuery.trim());
  };

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-bold text-white">Productivity & Windows Workspace</h2>
          <p className="text-xs text-fluent-muted">
            Encrypted local tasks, memories, approved-folder document intelligence, and capability-guarded Windows controls.
          </p>
        </div>
        <button
          type="button"
          onClick={() => {
            loadAssistantWorkspace();
            refreshWindowsOverview();
          }}
          disabled={assistantBusy}
          className="px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs text-slate-200 flex items-center space-x-1.5 transition-colors"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${assistantBusy ? 'animate-spin text-cyan-400' : ''}`} />
          <span>Refresh All</span>
        </button>
      </div>

      {/* Confirmation Gate Banner */}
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
                  <div className="text-xs font-semibold text-amber-300 uppercase tracking-wider">
                    Explicit Confirmation Required ({conf.intent_kind})
                  </div>
                  <p className="text-sm text-slate-100 mt-0.5">{conf.description}</p>
                </div>
              </div>
              <div className="flex items-center space-x-2">
                <button
                  type="button"
                  onClick={() => resolveConfirmation(true, conf.action_id)}
                  className="px-3 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-400 text-black text-xs font-semibold flex items-center space-x-1"
                >
                  <Check className="w-3.5 h-3.5" />
                  <span>Confirm Action</span>
                </button>
                <button
                  type="button"
                  onClick={() => resolveConfirmation(false, conf.action_id)}
                  className="px-3 py-1.5 rounded-xl bg-white/10 hover:bg-white/20 text-slate-200 text-xs font-medium flex items-center space-x-1"
                >
                  <X className="w-3.5 h-3.5" />
                  <span>Cancel</span>
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Assistant Error Banner */}
      {assistantError && (
        <div className="rounded-xl p-3 bg-red-500/10 border border-red-500/30 text-xs text-red-200 flex items-center justify-between gap-2">
          <span>{assistantError}</span>
          <button
            type="button"
            onClick={clearAssistantError}
            className="text-red-300 hover:text-white"
            title="Dismiss"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Windows System Overview, Volume & Curated Apps */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center space-x-2 text-sm font-semibold text-slate-100">
              <Monitor className="w-4 h-4 text-cyan-400" />
              <span>Windows System Snapshot</span>
            </div>
            <span className="text-[11px] font-mono text-cyan-300">
              {windowsOverview?.hostname || 'WIN11'}
            </span>
          </div>
          <div className="grid grid-cols-2 gap-2.5 text-xs">
            <div className="p-2.5 rounded-xl bg-white/5 border border-white/5">
              <div className="text-fluent-muted flex items-center space-x-1">
                <Cpu className="w-3 h-3 text-cyan-400" />
                <span>CPU Usage</span>
              </div>
              <div className="text-base font-bold text-white mt-0.5">
                {windowsOverview ? `${windowsOverview.cpu_usage_pct.toFixed(1)}%` : '--'}
              </div>
              <div className="text-[10px] text-slate-400">
                {windowsOverview?.logical_processors ?? 4} logical cores
              </div>
            </div>
            <div className="p-2.5 rounded-xl bg-white/5 border border-white/5">
              <div className="text-fluent-muted flex items-center space-x-1">
                <HardDrive className="w-3 h-3 text-emerald-400" />
                <span>System C: Free</span>
              </div>
              <div className="text-base font-bold text-white mt-0.5">
                {windowsOverview ? `${windowsOverview.system_drive_free_gb.toFixed(1)} GB` : '--'}
              </div>
              <div className="text-[10px] text-slate-400">
                of {windowsOverview ? `${windowsOverview.system_drive_total_gb.toFixed(0)} GB` : '--'}
              </div>
            </div>
          </div>
          <div className="text-[11px] text-slate-400 flex justify-between pt-1 border-t border-white/5">
            <span>
              RAM Free:{' '}
              <strong className="text-slate-200">
                {windowsOverview ? `${(windowsOverview.ram_free_mb / 1024).toFixed(1)} GB` : '--'}
              </strong>
            </span>
            <span>
              Uptime:{' '}
              <strong className="text-slate-200">
                {windowsOverview ? `${Math.floor(windowsOverview.uptime_seconds / 60)}m` : '--'}
              </strong>
            </span>
          </div>
        </div>

        {/* Audio Endpoint Volume */}
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center space-x-2 text-sm font-semibold text-slate-100">
              {volumeState?.muted ? (
                <VolumeX className="w-4 h-4 text-red-400" />
              ) : (
                <Volume2 className="w-4 h-4 text-indigo-400" />
              )}
              <span>Windows Master Audio</span>
            </div>
            <span className="text-xs font-mono text-indigo-300">
              {volumeState?.supported
                ? `${volumeState.percent}%${volumeState.muted ? ' (MUTED)' : ''}`
                : 'Unsupported'}
            </span>
          </div>
          <input
            aria-label="Windows Master Volume"
            type="range"
            min="0"
            max="100"
            value={volumeSlider}
            onChange={(e) => setVolumeSlider(parseInt(e.target.value, 10))}
            onMouseUp={() => controlVolume('set', volumeSlider)}
            onTouchEnd={() => controlVolume('set', volumeSlider)}
            className="w-full accent-indigo-500 cursor-pointer h-1.5 bg-slate-700 rounded-lg"
          />
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => controlVolume('set', volumeSlider)}
              className="px-2.5 py-1 rounded-lg bg-indigo-600/20 hover:bg-indigo-600/30 border border-indigo-500/30 text-indigo-200 text-xs"
            >
              Apply {volumeSlider}%
            </button>
            <button
              type="button"
              onClick={() => controlVolume(volumeState?.muted ? 'unmute' : 'mute')}
              className="px-2.5 py-1 rounded-lg bg-white/5 hover:bg-white/10 border border-white/10 text-slate-200 text-xs"
            >
              {volumeState?.muted ? 'Unmute' : 'Mute'}
            </button>
            <button
              type="button"
              onClick={() => controlVolume('down', 10)}
              className="px-2.5 py-1 rounded-lg bg-white/5 hover:bg-white/10 border border-white/10 text-slate-300 text-xs"
            >
              -10%
            </button>
            <button
              type="button"
              onClick={() => controlVolume('up', 10)}
              className="px-2.5 py-1 rounded-lg bg-white/5 hover:bg-white/10 border border-white/10 text-slate-300 text-xs"
            >
              +10%
            </button>
          </div>
        </div>

        {/* Curated Safe Windows Apps */}
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center space-x-2 text-sm font-semibold text-slate-100">
              <Sparkles className="w-4 h-4 text-emerald-400" />
              <span>Allowlisted App Launcher</span>
            </div>
            <span className="text-[10px] text-emerald-400 font-mono">NO SHELL</span>
          </div>
          <div className="flex flex-wrap gap-2 max-h-28 overflow-y-auto">
            {appCatalog
              .filter((a) => a.available)
              .map((app) => (
                <button
                  key={app.id}
                  type="button"
                  onClick={() => launchApp(app.id)}
                  className="px-2.5 py-1.5 rounded-lg bg-white/5 hover:bg-blue-600/20 border border-white/10 hover:border-blue-500/40 text-xs text-slate-200 flex items-center space-x-1.5 transition-colors"
                >
                  <span>{app.display_name}</span>
                  <ExternalLink className="w-3 h-3 text-slate-400" />
                </button>
              ))}
          </div>
        </div>
      </div>

      {/* Tasks & Encrypted Personal Memory */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        {/* Tasks Panel */}
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-4">
          <div className="flex items-center justify-between border-b border-white/5 pb-3">
            <div className="flex items-center space-x-2 text-sm font-semibold text-white">
              <CheckSquare className="w-4 h-4 text-blue-400" />
              <span>Local Tasks & Reminders ({tasks.length})</span>
            </div>
          </div>

          <form onSubmit={handleAddTask} className="flex items-center space-x-2">
            <input
              type="text"
              value={taskTitle}
              onChange={(e) => setTaskTitle(e.target.value)}
              placeholder="Add task or reminder..."
              className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-blue-500"
            />
            <select
              aria-label="Task Priority"
              value={taskPriority}
              onChange={(e) => setTaskPriority(e.target.value as 'normal' | 'high' | 'low')}
              className="bg-fluent-surface/80 border border-white/10 rounded-xl px-2 py-2 text-xs text-slate-200 focus:outline-none"
            >
              <option value="normal">Normal</option>
              <option value="high">High</option>
              <option value="low">Low</option>
            </select>
            <button
              type="submit"
              className="px-3 py-2 rounded-xl bg-blue-600 hover:bg-blue-500 text-white text-xs font-medium flex items-center space-x-1"
            >
              <Plus className="w-3.5 h-3.5" />
              <span>Add</span>
            </button>
          </form>

          <div className="space-y-2 max-h-64 overflow-y-auto pr-1">
            {tasks.length === 0 ? (
              <p className="text-xs text-slate-500 py-4 text-center">
                No tasks yet. Add one above or ask Nexora in chat/voice ("Add task ...").
              </p>
            ) : (
              tasks.map((t) => {
                const done = t.status === 'completed';
                return (
                  <div
                    key={t.task_id}
                    className="p-2.5 rounded-xl bg-white/5 border border-white/5 flex items-center justify-between gap-2"
                  >
                    <button
                      type="button"
                      onClick={() => toggleTaskStatus(t)}
                      className="flex items-center space-x-2.5 text-left min-w-0 flex-1"
                    >
                      {done ? (
                        <CheckSquare className="w-4 h-4 text-emerald-400 shrink-0" />
                      ) : (
                        <Square className="w-4 h-4 text-slate-400 shrink-0" />
                      )}
                      <span
                        className={`text-xs truncate ${
                          done ? 'line-through text-slate-500' : 'text-slate-100'
                        }`}
                      >
                        {t.title}
                      </span>
                    </button>
                    <div className="flex items-center space-x-2 shrink-0">
                      <span
                        className={`text-[10px] px-1.5 py-0.5 rounded uppercase ${
                          t.priority === 'high'
                            ? 'bg-amber-500/20 text-amber-300'
                            : 'bg-white/5 text-slate-400'
                        }`}
                      >
                        {t.priority}
                      </span>
                      <button
                        type="button"
                        onClick={() => deleteTask(t.task_id)}
                        className="text-slate-500 hover:text-red-400"
                        title="Delete task"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>

        {/* Encrypted Memory Vault */}
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-4">
          <div className="flex items-center justify-between border-b border-white/5 pb-3">
            <div className="flex items-center space-x-2 text-sm font-semibold text-white">
              <Brain className="w-4 h-4 text-purple-400" />
              <span>Encrypted Personal Memory ({memories.length})</span>
            </div>
            <span className="text-[10px] font-mono text-emerald-400">AES-256-GCM</span>
          </div>

          <form onSubmit={handleAddMemory} className="flex items-center space-x-2">
            <input
              type="text"
              value={memoryContent}
              onChange={(e) => setMemoryContent(e.target.value)}
              placeholder="Save a fact or preference locally..."
              className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-purple-500"
            />
            <select
              aria-label="Memory Category"
              value={memoryCategory}
              onChange={(e) => setMemoryCategory(e.target.value)}
              className="bg-fluent-surface/80 border border-white/10 rounded-xl px-2 py-2 text-xs text-slate-200 focus:outline-none"
            >
              <option value="note">Note</option>
              <option value="preference">Preference</option>
              <option value="fact">Fact</option>
              <option value="project">Project</option>
            </select>
            <button
              type="submit"
              className="px-3 py-2 rounded-xl bg-purple-600 hover:bg-purple-500 text-white text-xs font-medium flex items-center space-x-1"
            >
              <Plus className="w-3.5 h-3.5" />
              <span>Save</span>
            </button>
          </form>

          <div className="space-y-2 max-h-64 overflow-y-auto pr-1">
            {memories.length === 0 ? (
              <p className="text-xs text-slate-500 py-4 text-center">
                No encrypted memories saved yet. Say "Remember that ..." in chat or voice.
              </p>
            ) : (
              memories.map((m) => (
                <div
                  key={m.memory_id}
                  className="p-2.5 rounded-xl bg-white/5 border border-white/5 flex items-start justify-between gap-2"
                >
                  <div className="min-w-0">
                    <div className="flex items-center space-x-2">
                      <span className="text-[10px] px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-300 uppercase">
                        {m.category}
                      </span>
                      <span className="text-xs font-medium text-slate-200 truncate">
                        {m.title}
                      </span>
                    </div>
                    <p className="text-xs text-slate-400 mt-1 line-clamp-2">{m.content}</p>
                  </div>
                  <button
                    type="button"
                    onClick={() => deleteMemory(m.memory_id)}
                    className="text-slate-500 hover:text-red-400 shrink-0"
                    title="Delete memory"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      </div>

      {/* Approved Folders, File Search & Document Summarization + Knowledge Search */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-4">
          <div className="flex items-center justify-between border-b border-white/5 pb-3">
            <div className="flex items-center space-x-2 text-sm font-semibold text-white">
              <FolderCheck className="w-4 h-4 text-cyan-400" />
              <span>Approved Folders & Local Documents</span>
            </div>
            <span className="text-[10px] font-mono text-cyan-300">SANDBOXED</span>
          </div>

          <form onSubmit={handleAddRoot} className="grid grid-cols-1 sm:grid-cols-3 gap-2">
            <input
              type="text"
              value={rootPath}
              onChange={(e) => setRootPath(e.target.value)}
              placeholder="C:\Users\...\Documents"
              className="sm:col-span-2 bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-cyan-500 font-mono"
            />
            <div className="flex space-x-2">
              <input
                type="text"
                value={rootLabel}
                onChange={(e) => setRootLabel(e.target.value)}
                placeholder="Label"
                className="flex-1 min-w-0 bg-fluent-surface/80 border border-white/10 rounded-xl px-2.5 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none"
              />
              <button
                type="submit"
                className="px-3 py-2 rounded-xl bg-cyan-600 hover:bg-cyan-500 text-white text-xs font-medium shrink-0"
              >
                Allow
              </button>
            </div>
          </form>

          {approvedRoots.length > 0 && (
            <div className="flex flex-wrap gap-2">
              {approvedRoots.map((root) => (
                <div
                  key={root.root_id}
                  className="px-2.5 py-1 rounded-lg bg-cyan-500/10 border border-cyan-500/30 text-xs text-cyan-200 flex items-center space-x-2"
                >
                  <button
                    type="button"
                    onClick={() => openApprovedPath(root.path)}
                    className="hover:underline flex items-center space-x-1"
                    title={root.path}
                  >
                    <span>{root.label}</span>
                    <ExternalLink className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => removeApprovedRoot(root.root_id)}
                    className="text-cyan-400 hover:text-red-400"
                    title="Revoke folder access"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
          )}

          <form onSubmit={handleSearchFiles} className="flex items-center space-x-2">
            <input
              type="text"
              value={fileQuery}
              onChange={(e) => setFileQuery(e.target.value)}
              placeholder="Search filenames or text inside approved folders..."
              className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-cyan-500"
            />
            <button
              type="submit"
              className="px-3 py-2 rounded-xl bg-white/10 hover:bg-white/15 text-slate-100 text-xs flex items-center space-x-1"
            >
              <Search className="w-3.5 h-3.5" />
              <span>Find</span>
            </button>
          </form>

          <div className="space-y-2 max-h-48 overflow-y-auto">
            {fileSearchResults.map((hit) => (
              <div
                key={hit.path}
                className="p-2.5 rounded-xl bg-white/5 border border-white/5 flex items-center justify-between gap-2 text-xs"
              >
                <div className="min-w-0 flex-1">
                  <div className="font-medium text-slate-100 truncate">{hit.file_name}</div>
                  <div className="text-[10px] text-slate-400 font-mono truncate">{hit.path}</div>
                </div>
                <div className="flex items-center space-x-1.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => summarizeFile(hit.path)}
                    className="px-2 py-1 rounded-lg bg-blue-600/20 hover:bg-blue-600/30 text-blue-300 border border-blue-500/30 flex items-center space-x-1"
                  >
                    <FileText className="w-3 h-3" />
                    <span>Summarize</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => openApprovedPath(hit.path)}
                    className="px-2 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300"
                    title="Open file"
                  >
                    <ExternalLink className="w-3 h-3" />
                  </button>
                </div>
              </div>
            ))}
          </div>

          {lastDocSummary && (
            <div className="p-3 rounded-xl bg-blue-950/30 border border-blue-500/30 space-y-1.5 text-xs">
              <div className="flex items-center justify-between text-blue-300 font-semibold">
                <span>Summary: {lastDocSummary.file_name}</span>
                <span className="text-[10px] font-mono">
                  {lastDocSummary.line_count} lines •{' '}
                  {lastDocSummary.used_llm ? 'Local LLM' : 'Offline Extractive'}
                </span>
              </div>
              <p className="text-slate-200 whitespace-pre-wrap leading-relaxed">
                {lastDocSummary.summary}
              </p>
            </div>
          )}
        </div>

        {/* Cross-Source Knowledge Search & Action History */}
        <div className="acrylic-card rounded-2xl p-5 border border-white/10 space-y-4">
          <div className="flex items-center justify-between border-b border-white/5 pb-3">
            <div className="flex items-center space-x-2 text-sm font-semibold text-white">
              <History className="w-4 h-4 text-emerald-400" />
              <span>Knowledge Search & Action Log</span>
            </div>
          </div>

          <form onSubmit={handleSearchKnowledge} className="flex items-center space-x-2">
            <input
              type="text"
              value={knowledgeQuery}
              onChange={(e) => setKnowledgeQuery(e.target.value)}
              placeholder="Search across tasks, memories, messages & files..."
              className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-3 py-2 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-emerald-500"
            />
            <button
              type="submit"
              className="px-3 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-medium"
            >
              Search
            </button>
          </form>

          {knowledgeSearchResult && (
            <div className="p-3 rounded-xl bg-emerald-950/20 border border-emerald-500/20 text-xs space-y-1.5">
              <div className="text-emerald-300 font-semibold">
                Results for "{knowledgeSearchResult.query}"
              </div>
              <div className="text-slate-300">
                Memories: {knowledgeSearchResult.memories.length} • Tasks:{' '}
                {knowledgeSearchResult.tasks.length} • Messages:{' '}
                {knowledgeSearchResult.messages.length} • Files:{' '}
                {knowledgeSearchResult.files.length}
              </div>
            </div>
          )}

          <div className="space-y-2 max-h-56 overflow-y-auto pr-1">
            {actions.length === 0 ? (
              <p className="text-xs text-slate-500 py-4 text-center">
                No assistant actions recorded in this session yet.
              </p>
            ) : (
              actions.map((act) => (
                <div
                  key={act.action_id}
                  className="p-2 rounded-xl bg-white/5 border border-white/5 flex items-center justify-between gap-2 text-xs"
                >
                  <div className="min-w-0">
                    <span className="text-[10px] font-mono text-cyan-300 mr-2">
                      {act.intent_kind}
                    </span>
                    <span className="text-slate-200">{act.summary}</span>
                  </div>
                  <span
                    className={`text-[10px] px-1.5 py-0.5 rounded uppercase shrink-0 ${
                      act.status === 'completed'
                        ? 'bg-emerald-500/20 text-emerald-300'
                        : act.status === 'awaiting_confirmation'
                        ? 'bg-amber-500/20 text-amber-300'
                        : 'bg-slate-700 text-slate-300'
                    }`}
                  >
                    {act.status}
                  </span>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
