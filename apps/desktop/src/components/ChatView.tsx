import React, { useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { Send, Bot, User, Clock, ShieldCheck, Sparkles } from 'lucide-react';

export const ChatView: React.FC = () => {
  const { messages, isThinking, sendMessage } = useAppStore();
  const [input, setInput] = useState('');

  const handleSend = (e: React.FormEvent) => {
    e.preventDefault();
    if (!input.trim() || isThinking) return;
    sendMessage(input);
    setInput('');
  };

  return (
    <div className="flex-1 flex flex-col h-full overflow-hidden bg-fluent-dark">
      {/* Messages Header */}
      <div className="h-12 border-b border-white/5 px-6 flex items-center justify-between text-xs text-fluent-muted">
        <div className="flex items-center space-x-2">
          <Bot className="w-4 h-4 text-blue-400" />
          <span className="font-medium text-slate-200">Active Session: Foundation Phase Workspace</span>
        </div>
        <div className="flex items-center space-x-1.5 text-emerald-400">
          <ShieldCheck className="w-3.5 h-3.5" />
          <span>Local Vault Encrypted (AES-256)</span>
        </div>
      </div>

      {/* Messages Scroll Area */}
      <div className="flex-1 overflow-y-auto p-6 space-y-4">
        {messages.map((msg) => {
          const isUser = msg.role === 'user';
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
                className={`max-w-[75%] rounded-2xl px-4 py-3 text-sm leading-relaxed ${
                  isUser
                    ? 'bg-blue-600 text-white rounded-tr-none'
                    : 'bg-fluent-card border border-white/10 text-slate-200 rounded-tl-none shadow-sm'
                }`}
              >
                <p className="whitespace-pre-wrap">{msg.content}</p>

                {msg.latencyMs !== undefined && (
                  <div className="mt-2 pt-2 border-t border-white/10 flex items-center space-x-3 text-[10px] text-slate-400">
                    <span className="flex items-center space-x-1">
                      <Clock className="w-3 h-3 text-cyan-400" />
                      <span>{msg.latencyMs} ms</span>
                    </span>
                    {msg.tokensIn !== undefined && (
                      <span>
                        Tokens: {msg.tokensIn} in / {msg.tokensOut} out
                      </span>
                    )}
                  </div>
                )}
              </div>
            </div>
          );
        })}

        {isThinking && (
          <div className="flex items-center space-x-3 text-xs text-cyan-400 animate-pulse">
            <div className="w-8 h-8 rounded-xl bg-fluent-surface border border-white/10 flex items-center justify-center">
              <Sparkles className="w-4 h-4" />
            </div>
            <span>NEXORA AI is processing query...</span>
          </div>
        )}
      </div>

      {/* Prompt Input Form */}
      <div className="p-4 border-t border-white/5 bg-fluent-card/40">
        <form onSubmit={handleSend} className="max-w-4xl mx-auto flex items-center space-x-2">
          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="Type a message or command..."
            className="flex-1 bg-fluent-surface/80 border border-white/10 rounded-xl px-4 py-3 text-sm text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-blue-500 transition-colors"
          />
          <button
            type="submit"
            disabled={isThinking || !input.trim()}
            className="bg-blue-600 hover:bg-blue-500 disabled:opacity-40 text-white px-5 py-3 rounded-xl text-sm font-medium flex items-center space-x-2 transition-colors shadow-lg shadow-blue-600/30"
          >
            <span>Send</span>
            <Send className="w-4 h-4" />
          </button>
        </form>
      </div>
    </div>
  );
};
