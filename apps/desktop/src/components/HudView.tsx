import React, { useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { Mic, Send, Radio, Activity, X } from 'lucide-react';

export const HudView: React.FC = () => {
  const { messages, isThinking, sendMessage, setUiMode, routingMode } = useAppStore();
  const [input, setInput] = useState('');
  const [isListening, setIsListening] = useState(false);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!input.trim() || isThinking) return;
    sendMessage(input);
    setInput('');
  };

  return (
    <div className="flex-1 relative overflow-hidden flex items-center justify-center p-6 bg-[radial-gradient(ellipse_at_center,_var(--tw-gradient-stops))] from-slate-900 via-[#060a12] to-black">
      {/* Background Holographic Grid Effect */}
      <div className="absolute inset-0 bg-[linear-gradient(to_right,#00d2ff0a_1px,transparent_1px),linear-gradient(to_bottom,#00d2ff0a_1px,transparent_1px)] bg-[size:32px_32px]" />

      {/* Floating HUD Container */}
      <div className="w-full max-w-3xl hud-panel rounded-3xl p-6 relative z-10 flex flex-col h-[82vh] justify-between">
        {/* HUD Top Bar */}
        <div className="flex items-center justify-between border-b border-cyan-500/20 pb-4">
          <div className="flex items-center space-x-3">
            <div className="relative">
              <div className="w-4 h-4 rounded-full bg-cyan-400 animate-ping absolute inset-0 opacity-40" />
              <div className="w-4 h-4 rounded-full bg-cyan-400 relative flex items-center justify-center">
                <div className="w-1.5 h-1.5 rounded-full bg-black" />
              </div>
            </div>
            <div>
              <span className="text-xs font-mono font-bold tracking-widest text-cyan-300 uppercase">
                NEXORA HUD // TACTICAL INTELLIGENCE
              </span>
              <div className="flex items-center space-x-2 text-[10px] text-cyan-500/80 font-mono">
                <span>STATUS: ONLINE</span>
                <span>•</span>
                <span>ROUTING: {routingMode.toUpperCase()}</span>
                <span>•</span>
                <span>AFFINITY: 3/4 CORES</span>
              </div>
            </div>
          </div>

          <div className="flex items-center space-x-2">
            <div className="flex items-center space-x-1 px-2.5 py-1 rounded bg-cyan-950/60 border border-cyan-500/30 text-cyan-400 text-xs font-mono">
              <Activity className="w-3.5 h-3.5" />
              <span>LOW LATENCY</span>
            </div>
            <button
              onClick={() => setUiMode('fluent_desktop')}
              className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 transition-colors"
              title="Return to Fluent Desktop"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Center Futuristic AI Visualization Orb */}
        <div className="py-4 flex flex-col items-center justify-center">
          <div className="relative flex items-center justify-center w-28 h-28 my-2">
            <div className={`absolute inset-0 rounded-full border border-cyan-500/30 ${isThinking ? 'animate-spin' : ''}`} />
            <div className={`absolute inset-2 rounded-full border border-dashed border-blue-400/40 ${isThinking ? 'animate-reverse-spin' : ''}`} />
            <div
              className={`w-16 h-16 rounded-full bg-gradient-to-tr from-cyan-500 to-blue-600 flex items-center justify-center shadow-lg transition-all duration-500 ${
                isThinking
                  ? 'scale-110 shadow-cyan-500/60 animate-pulse'
                  : 'shadow-cyan-500/20'
              }`}
            >
              <Radio className={`w-8 h-8 text-black ${isListening ? 'animate-bounce' : ''}`} />
            </div>
          </div>
          <span className="text-[11px] font-mono text-cyan-400/80 tracking-wider">
            {isThinking ? 'AI SYNTHESIZING ON RYZEN 3 3300U...' : isListening ? 'LISTENING (NOISE CANCELLATION ON)...' : 'AWAITING DIRECTIVE'}
          </span>
        </div>

        {/* Conversation Stream */}
        <div className="flex-1 overflow-y-auto space-y-3 px-2 py-3 font-mono text-xs">
          {messages.slice(-4).map((msg) => (
            <div
              key={msg.id}
              className={`p-3 rounded-xl border ${
                msg.role === 'user'
                  ? 'bg-cyan-950/40 border-cyan-500/40 text-cyan-100 ml-12'
                  : 'bg-black/60 border-white/10 text-slate-200 mr-12'
              }`}
            >
              <div className="text-[10px] text-cyan-400 font-bold mb-1 uppercase flex items-center justify-between">
                <span>{msg.role === 'user' ? 'OPERATOR' : 'NEXORA CORE'}</span>
                {msg.routing && (
                  <span className="text-[9px] text-slate-400 font-normal">
                    {msg.routing.provider} // {msg.routing.model}
                  </span>
                )}
              </div>
              <p className="leading-relaxed">{msg.content}</p>
            </div>
          ))}
        </div>

        {/* HUD Command Console Input */}
        <form onSubmit={handleSubmit} className="pt-3 border-t border-cyan-500/20 flex items-center space-x-2">
          <button
            type="button"
            onClick={() => setIsListening(!isListening)}
            className={`p-2.5 rounded-xl border transition-colors ${
              isListening
                ? 'bg-red-500/20 border-red-500/50 text-red-400 animate-pulse'
                : 'bg-cyan-950/40 border-cyan-500/30 text-cyan-400 hover:bg-cyan-500/20'
            }`}
            title="Toggle Voice Input"
          >
            <Mic className="w-4 h-4" />
          </button>

          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="ENTER TACTICAL DIRECTIVE..."
            className="flex-1 bg-black/60 border border-cyan-500/30 rounded-xl px-4 py-2.5 text-xs text-cyan-200 placeholder:text-cyan-800 focus:outline-none focus:border-cyan-400 font-mono tracking-wider"
          />

          <button
            type="submit"
            disabled={isThinking || !input.trim()}
            className="bg-cyan-500 hover:bg-cyan-400 disabled:opacity-30 text-black px-4 py-2.5 rounded-xl text-xs font-mono font-bold flex items-center space-x-1.5 transition-all shadow-md shadow-cyan-500/30"
          >
            <span>EXEC</span>
            <Send className="w-3.5 h-3.5" />
          </button>
        </form>
      </div>
    </div>
  );
};
