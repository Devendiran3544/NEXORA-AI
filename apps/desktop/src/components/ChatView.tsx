import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import {
  Send,
  Bot,
  User,
  Clock,
  ShieldCheck,
  Sparkles,
  Plus,
  Trash2,
  Download,
  Square,
  Cpu,
  Cloud,
  ChevronLeft,
  ChevronRight,
  MessageSquare,
  Edit2,
  Check,
  Volume2,
  Pause,
  Play,
  Mic,
  Zap,
  ShieldAlert,
  X,
} from 'lucide-react';

export const ChatView: React.FC = () => {
  const {
    messages,
    isThinking,
    streamingMessage,
    sendMessage,
    stopGeneration,
    conversations,
    activeConversationId,
    loadConversations,
    selectConversation,
    createNewConversation,
    deleteConversation,
    renameConversation,
    exportConversation,
    routingMode,
    ttsStatus,
    ttsError,
    speakText,
    stopSpeech,
    pauseSpeech,
    resumeSpeech,
    refreshTtsStatus,
    conversationStatus,
    startConversation,
    stopConversation,
    setVoiceAutoReply,
    pendingConfirmations,
    resolveConfirmation,
  } = useAppStore();

  const [input, setInput] = useState('');
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [isRenaming, setIsRenaming] = useState(false);
  const [renameTitle, setRenameTitle] = useState('');
  const [exportNotice, setExportNotice] = useState<string | null>(null);

  useEffect(() => {
    loadConversations();
    refreshTtsStatus();
  }, [loadConversations, refreshTtsStatus]);

  const activeConv = conversations.find((c) => c.conversation_id === activeConversationId);

  const handleSend = (e: React.FormEvent) => {
    e.preventDefault();
    if (!input.trim() || isThinking) return;
    sendMessage(input);
    setInput('');
  };

  const handleNewChat = async () => {
    await createNewConversation('New Conversation');
  };

  const handleExport = async (format: 'markdown' | 'json') => {
    if (!activeConversationId) return;
    try {
      const exported = await exportConversation(activeConversationId, format);
      const blob = new Blob([exported], {
        type: format === 'json' ? 'application/json' : 'text/markdown',
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `nexora-conversation-${activeConversationId}.${format === 'json' ? 'json' : 'md'}`;
      a.click();
      URL.revokeObjectURL(url);
      setExportNotice(`Exported as ${format.toUpperCase()}`);
      setTimeout(() => setExportNotice(null), 3000);
    } catch (err) {
      console.error('Export error:', err);
    }
  };

  const handleRenameSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeConversationId || !renameTitle.trim()) return;
    await renameConversation(activeConversationId, renameTitle.trim());
    setIsRenaming(false);
  };

  return (
    <div className="flex-1 flex h-full overflow-hidden bg-fluent-dark">
      {/* Collapsible Conversation History Drawer */}
      <div
        className={`${
          sidebarOpen ? 'w-64' : 'w-0'
        } shrink-0 transition-all duration-300 border-r border-white/5 bg-fluent-dark/95 flex flex-col overflow-hidden`}
      >
        <div className="p-3 border-b border-white/5 flex items-center justify-between">
          <span className="text-xs font-semibold text-slate-300 uppercase tracking-wider">
            Conversations
          </span>
          <button
            onClick={handleNewChat}
            className="p-1.5 rounded-lg bg-blue-600 hover:bg-blue-500 text-white transition-colors"
            title="Create New Conversation"
          >
            <Plus className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-2 space-y-1">
          {conversations.map((conv) => {
            const isSelected = conv.conversation_id === activeConversationId;
            return (
              <div
                key={conv.conversation_id}
                onClick={() => selectConversation(conv.conversation_id)}
                className={`group flex items-center justify-between p-2.5 rounded-xl cursor-pointer text-xs transition-colors ${
                  isSelected
                    ? 'bg-blue-600/20 border border-blue-500/30 text-white'
                    : 'text-slate-400 hover:text-slate-200 hover:bg-white/5'
                }`}
              >
                <div className="flex items-center space-x-2 truncate flex-1">
                  <MessageSquare className="w-3.5 h-3.5 shrink-0 text-slate-400" />
                  <span className="truncate">{conv.title}</span>
                </div>
                <div className="flex items-center space-x-1 opacity-0 group-hover:opacity-100 transition-opacity">
                  <button
                    onClick={(e) => {
                      e.stopPropagation();
                      deleteConversation(conv.conversation_id);
                    }}
                    className="p-1 rounded hover:text-red-400 hover:bg-red-500/10"
                    title="Delete Conversation"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Main Chat Interface */}
      <div className="flex-1 flex flex-col h-full overflow-hidden">
        {/* Messages Header */}
        <div className="h-13 border-b border-white/5 px-4 sm:px-6 flex items-center justify-between text-xs text-fluent-muted bg-fluent-card/30">
          <div className="flex items-center space-x-3">
            <button
              onClick={() => setSidebarOpen(!sidebarOpen)}
              className="p-1.5 rounded-lg hover:bg-white/5 text-slate-400 hover:text-white transition-colors"
              title={sidebarOpen ? 'Collapse conversation history' : 'Expand conversation history'}
            >
              {sidebarOpen ? <ChevronLeft className="w-4 h-4" /> : <ChevronRight className="w-4 h-4" />}
            </button>

            {isRenaming ? (
              <form onSubmit={handleRenameSubmit} className="flex items-center space-x-1.5">
                <input
                  type="text"
                  value={renameTitle}
                  onChange={(e) => setRenameTitle(e.target.value)}
                  className="bg-fluent-surface/80 border border-white/10 rounded px-2 py-0.5 text-xs text-white"
                  autoFocus
                />
                <button type="submit" className="p-1 text-emerald-400 hover:text-emerald-300">
                  <Check className="w-3.5 h-3.5" />
                </button>
              </form>
            ) : (
              <div className="flex items-center space-x-2">
                <span className="font-semibold text-slate-200">
                  {activeConv?.title || 'General AI Workspace'}
                </span>
                {activeConv && (
                  <button
                    onClick={() => {
                      setRenameTitle(activeConv.title);
                      setIsRenaming(true);
                    }}
                    className="text-slate-500 hover:text-slate-300"
                    title="Rename conversation"
                  >
                    <Edit2 className="w-3 h-3" />
                  </button>
                )}
              </div>
            )}
          </div>

          <div className="flex items-center space-x-2.5 flex-wrap gap-y-1">
            <button
              type="button"
              onClick={() =>
                conversationStatus?.is_active ? stopConversation() : startConversation()
              }
              className={`flex items-center space-x-1.5 px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors ${
                conversationStatus?.is_active
                  ? 'bg-emerald-500/20 border-emerald-400/50 text-emerald-200'
                  : 'bg-white/5 hover:bg-white/10 border-white/10 text-slate-300'
              }`}
              title="Toggle hands-free continuous voice conversation"
            >
              <Mic className="w-3 h-3" />
              <span>{conversationStatus?.is_active ? 'Voice Loop ON' : 'Voice Loop'}</span>
            </button>

            <button
              type="button"
              onClick={() => setVoiceAutoReply(!(conversationStatus?.auto_voice_reply ?? true))}
              className={`flex items-center space-x-1 px-2 py-1 rounded-full text-[10px] border transition-colors ${
                (conversationStatus?.auto_voice_reply ?? true)
                  ? 'bg-cyan-500/15 border-cyan-500/30 text-cyan-300'
                  : 'bg-white/5 border-white/10 text-slate-400'
              }`}
              title="Automatically send transcribed voice to AI and speak reply"
            >
              <Zap className="w-3 h-3" />
              <span>{(conversationStatus?.auto_voice_reply ?? true) ? 'Auto-Reply' : 'Dictate Only'}</span>
            </button>

            {(ttsStatus?.state === 'speaking' ||
              ttsStatus?.state === 'synthesizing' ||
              ttsStatus?.state === 'paused') && (
              <div className="flex items-center space-x-1.5 px-2.5 py-1 rounded-full bg-indigo-500/15 border border-indigo-500/30 text-indigo-200 text-[11px]">
                <Volume2 className="w-3 h-3 text-indigo-300" />
                <span className="max-w-28 truncate">
                  {ttsStatus.active_voice_name || 'Speaking'}
                </span>
                {ttsStatus.state === 'paused' ? (
                  <button
                    type="button"
                    onClick={() => resumeSpeech()}
                    className="p-0.5 text-emerald-300 hover:text-emerald-200"
                    title="Resume Speech"
                  >
                    <Play className="w-3 h-3" />
                  </button>
                ) : (
                  ttsStatus.state === 'speaking' && (
                    <button
                      type="button"
                      onClick={() => pauseSpeech()}
                      className="p-0.5 text-amber-300 hover:text-amber-200"
                      title="Pause Speech"
                    >
                      <Pause className="w-3 h-3" />
                    </button>
                  )
                )}
                <button
                  type="button"
                  onClick={() => stopSpeech()}
                  className="p-0.5 text-red-300 hover:text-red-200"
                  title="Stop Speech"
                >
                  <Square className="w-3 h-3" />
                </button>
              </div>
            )}

            {/* Routing Mode Badge */}
            <div
              className={`flex items-center space-x-1.5 px-2.5 py-1 rounded-full text-[11px] font-medium border ${
                routingMode === 'local_only'
                  ? 'bg-emerald-500/10 border-emerald-500/30 text-emerald-300'
                  : routingMode === 'cloud_only'
                  ? 'bg-purple-500/10 border-purple-500/30 text-purple-300'
                  : 'bg-blue-500/10 border-blue-500/30 text-cyan-300'
              }`}
            >
              {routingMode === 'local_only' ? (
                <>
                  <ShieldCheck className="w-3 h-3 text-emerald-400" />
                  <span>Local Privacy Lock</span>
                </>
              ) : routingMode === 'cloud_only' ? (
                <>
                  <Cloud className="w-3 h-3 text-purple-400" />
                  <span>Cloud Reasoning</span>
                </>
              ) : (
                <>
                  <Cpu className="w-3 h-3 text-cyan-400" />
                  <span>Auto-Hybrid Router</span>
                </>
              )}
            </div>

            {/* Export Dropdown / Action */}
            <div className="flex items-center space-x-1">
              <button
                onClick={() => handleExport('markdown')}
                className="flex items-center space-x-1 px-2.5 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300 text-[11px] transition-colors"
                title="Export conversation as Markdown"
              >
                <Download className="w-3 h-3" />
                <span>Export MD</span>
              </button>
              <button
                onClick={() => handleExport('json')}
                className="px-2 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300 text-[11px] transition-colors"
                title="Export conversation as JSON"
              >
                JSON
              </button>
            </div>
          </div>
        </div>

        {exportNotice && (
          <div className="bg-emerald-500/20 text-emerald-300 text-xs px-4 py-1 text-center font-medium animate-fadeIn">
            {exportNotice}
          </div>
        )}

        {ttsError && (
          <div className="bg-red-500/15 border-b border-red-500/30 text-red-300 text-xs px-4 py-1.5 text-center">
            Offline TTS: {ttsError}
          </div>
        )}

        {/* Messages Scroll Area */}
        <div className="flex-1 overflow-y-auto p-4 sm:p-6 space-y-4">
          {messages.map((msg) => {
            const isUser = msg.role === 'user';
            const routing = msg.routing;

            return (
              <div
                key={msg.id}
                className={`flex items-start space-x-3 ${isUser ? 'flex-row-reverse space-x-reverse' : ''}`}
              >
                <div
                  className={`w-8 h-8 rounded-xl flex items-center justify-center shrink-0 text-xs font-bold ${
                    isUser
                      ? 'bg-blue-600 text-white'
                      : 'bg-fluent-surface text-cyan-400 border border-white/10'
                  }`}
                >
                  {isUser ? <User className="w-4 h-4" /> : <Bot className="w-4 h-4" />}
                </div>

                <div
                  className={`max-w-[78%] rounded-2xl px-4 py-3 text-sm leading-relaxed ${
                    isUser
                      ? 'bg-blue-600 text-white rounded-tr-none'
                      : 'bg-fluent-card border border-white/10 text-slate-200 rounded-tl-none shadow-sm'
                  }`}
                >
                  <p className="whitespace-pre-wrap">{msg.content}</p>

                  {/* Metadata, Routing Telemetry & Manual Offline Read-Aloud */}
                  <div className="mt-2.5 pt-2 border-t border-white/10 flex flex-wrap items-center justify-between gap-2 text-[10px] text-slate-400">
                    <div className="flex flex-wrap items-center gap-3">
                      {msg.source === 'voice' && (
                        <span className="flex items-center space-x-1 text-cyan-300 font-mono">
                          <Mic className="w-3 h-3" />
                          <span>Voice</span>
                        </span>
                      )}

                      {!isUser && msg.actionExecuted && (
                        <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 font-mono">
                          {msg.actionExecuted}
                        </span>
                      )}

                      {!isUser && routing && (
                        <span
                          className={`flex items-center space-x-1 font-medium ${
                            routing.isLocal ? 'text-emerald-400' : 'text-blue-400'
                          }`}
                        >
                          {routing.isLocal ? (
                            <ShieldCheck className="w-3 h-3" />
                          ) : (
                            <Cloud className="w-3 h-3" />
                          )}
                          <span>
                            {routing.provider} // {routing.model}
                          </span>
                        </span>
                      )}

                      {!isUser && msg.latencyMs !== undefined && (
                        <span className="flex items-center space-x-1">
                          <Clock className="w-3 h-3 text-cyan-400" />
                          <span>{msg.latencyMs} ms</span>
                        </span>
                      )}

                      {!isUser && msg.tokensIn !== undefined && (
                        <span>
                          {msg.tokensIn} in / {msg.tokensOut} out
                        </span>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => speakText(msg.content, { interrupt: true }).catch(() => {})}
                      className={`px-2 py-0.5 rounded-md flex items-center space-x-1 transition-colors ${
                        isUser
                          ? 'bg-blue-700/60 hover:bg-blue-700 text-blue-100'
                          : 'bg-white/5 hover:bg-indigo-500/20 text-indigo-300 border border-white/10'
                      }`}
                      title="Read aloud offline via Windows OneCore"
                    >
                      <Volume2 className="w-3 h-3" />
                      <span>Speak</span>
                    </button>
                  </div>
                </div>
              </div>
            );
          })}

          {isThinking && (
            <div className="flex items-start space-x-3">
              <div className="w-8 h-8 rounded-xl bg-fluent-surface text-cyan-400 border border-white/10 flex items-center justify-center shrink-0">
                <Sparkles className="w-4 h-4 animate-pulse" />
              </div>
              <div className="max-w-[78%] rounded-2xl rounded-tl-none px-4 py-3 text-sm bg-fluent-card border border-cyan-500/30 text-slate-200 space-y-1">
                <div className="text-[10px] font-mono text-cyan-400">
                  {streamingMessage ? 'Streaming response...' : 'Formulating response...'}
                </div>
                {streamingMessage && (
                  <p className="whitespace-pre-wrap leading-relaxed">{streamingMessage}</p>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Sensitive Action Confirmation Prompt */}
        {pendingConfirmations.length > 0 && (
          <div className="px-4 py-2.5 border-t border-amber-500/30 bg-amber-500/10 space-y-2">
            {pendingConfirmations.map((conf) => (
              <div
                key={conf.action_id}
                className="max-w-4xl mx-auto flex flex-wrap items-center justify-between gap-2 text-xs"
              >
                <div className="flex items-center space-x-2 text-amber-200">
                  <ShieldAlert className="w-4 h-4 text-amber-400 shrink-0" />
                  <span>{conf.description}</span>
                </div>
                <div className="flex items-center space-x-2">
                  <button
                    type="button"
                    onClick={() => resolveConfirmation(true, conf.action_id)}
                    className="px-2.5 py-1 rounded-lg bg-amber-500 hover:bg-amber-400 text-black font-semibold flex items-center space-x-1"
                  >
                    <Check className="w-3 h-3" />
                    <span>Confirm</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => resolveConfirmation(false, conf.action_id)}
                    className="px-2.5 py-1 rounded-lg bg-white/10 hover:bg-white/20 text-slate-200 flex items-center space-x-1"
                  >
                    <X className="w-3 h-3" />
                    <span>Cancel</span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Prompt Input Form */}
        <div className="p-4 border-t border-white/5 bg-fluent-card/40">
          <form onSubmit={handleSend} className="max-w-4xl mx-auto flex items-center space-x-2">
            <input
              type="text"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              placeholder="Ask anything or request a task..."
              className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-4 py-3 text-sm text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-blue-500 transition-colors"
            />

            {isThinking ? (
              <button
                type="button"
                onClick={stopGeneration}
                className="bg-red-600 hover:bg-red-500 text-white px-4 py-3 rounded-xl text-sm font-medium flex items-center space-x-1.5 transition-colors shadow-lg shadow-red-600/30"
                title="Stop generation"
              >
                <Square className="w-4 h-4" />
                <span>Stop</span>
              </button>
            ) : (
              <button
                type="submit"
                disabled={!input.trim()}
                className="bg-blue-600 hover:bg-blue-500 disabled:opacity-40 text-white px-5 py-3 rounded-xl text-sm font-medium flex items-center space-x-2 transition-colors shadow-lg shadow-blue-600/30"
              >
                <span>Send</span>
                <Send className="w-4 h-4" />
              </button>
            )}
          </form>
        </div>
      </div>
    </div>
  );
};
