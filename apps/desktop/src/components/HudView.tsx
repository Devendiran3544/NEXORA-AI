import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { SttLanguage } from '@nexora/shared-types';
import {
  Mic,
  Send,
  Radio,
  Activity,
  X,
  Volume2,
  VolumeX,
  ShieldCheck,
  AlertCircle,
  Loader2,
  Check,
  Globe,
  Pause,
  Play,
  Square,
  Zap,
  RotateCcw,
} from 'lucide-react';

export const HudView: React.FC = () => {
  const {
    messages,
    isThinking,
    streamingMessage,
    sendMessage,
    stopGeneration,
    setUiMode,
    routingMode,
    isVoiceActive,
    isSpeechDetected,
    audioLevelDbfs,
    startVoice,
    stopVoice,
    loadVoiceDevices,
    initVoiceListener,
    sttStatus,
    sttLanguage,
    lastTranscript,
    sttError,
    refreshSttStatus,
    loadSttModels,
    updateSttLanguage,
    cancelSttTranscription,
    clearTranscript,
    initSttListeners,
    ttsStatus,
    ttsError,
    ttsSpeakingProgress,
    refreshTtsStatus,
    loadTtsVoices,
    speakText,
    stopSpeech,
    pauseSpeech,
    resumeSpeech,
    clearTtsQueue,
    clearTtsError,
    initTtsListener,
    conversationStatus,
    conversationNotice,
    interruptionBannerMs,
    lastInterruptionText,
    startConversation,
    stopConversation,
    refreshConversationStatus,
    interruptConversation,
    clearConversationError,
    setVoiceAutoReply,
    initConversationListener,
    pendingConfirmations,
    resolveConfirmation,
  } = useAppStore();

  const [input, setInput] = useState('');

  useEffect(() => {
    loadVoiceDevices();
    refreshSttStatus();
    loadSttModels();
    refreshTtsStatus();
    loadTtsVoices();
    refreshConversationStatus();
    const cleanupVoice = initVoiceListener();
    const cleanupStt = initSttListeners();
    const cleanupTts = initTtsListener();
    const cleanupConv = initConversationListener();
    return () => {
      cleanupVoice.then((unlisten) => {
        if (unlisten) unlisten();
      });
      cleanupStt.then((unlisten) => {
        if (unlisten) unlisten();
      });
      cleanupTts.then((unlisten) => {
        if (unlisten) unlisten();
      });
      cleanupConv.then((unlisten) => {
        if (unlisten) unlisten();
      });
    };
  }, [
    loadVoiceDevices,
    refreshSttStatus,
    loadSttModels,
    refreshTtsStatus,
    loadTtsVoices,
    refreshConversationStatus,
    initVoiceListener,
    initSttListeners,
    initTtsListener,
    initConversationListener,
  ]);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!input.trim() || isThinking) return;
    sendMessage(input);
    setInput('');
  };

  const handleMicToggle = async () => {
    if (isVoiceActive) {
      if (conversationStatus?.is_active) {
        await stopConversation();
      } else {
        await stopVoice();
      }
    } else {
      await startVoice();
    }
  };

  const handleConversationToggle = async () => {
    if (conversationStatus?.is_active) {
      await stopConversation();
    } else {
      await startConversation();
    }
  };

  const isTranscribing = sttStatus?.state === 'transcribing';
  const isLoadingModel = sttStatus?.state === 'loading_model';
  const isSttReady = sttStatus?.state === 'ready' || isTranscribing;

  const convState = conversationStatus?.state || 'idle';
  const isConvInterrupted = convState === 'interrupted';
  const isConvRecovering = convState === 'recovering';
  const isConvProcessing = convState === 'processing_speech';
  const isConvAiResponding = convState === 'ai_responding';
  const isListeningResumed = Boolean(conversationStatus?.listening_resumed && convState === 'listening');

  const ttsState = ttsStatus?.state || 'idle';
  const isTtsSpeaking = ttsState === 'speaking' || ttsState === 'synthesizing';
  const isTtsPaused = ttsState === 'paused';
  const isTtsActive = isTtsSpeaking || isTtsPaused || (ttsStatus?.queued_count ?? 0) > 0;
  const isTtsOutputAvailable = ttsStatus?.output_available ?? true;

  // Convert dBFS (-90 to 0) to 0-100% for audio meter
  const levelPercent = Math.min(
    100,
    Math.max(0, Math.round(((audioLevelDbfs + 90) / 90) * 100))
  );

  const getVoiceStateLabel = () => {
    if (isThinking || isConvAiResponding) return 'AI THINKING // GENERATING ASSISTANT REPLY...';
    if (isConvInterrupted) return 'USER INTERRUPTION DETECTED // CANCELLING TTS...';
    if (isConvRecovering) return 'RECOVERING VOICE PIPELINE...';
    if (isConvProcessing || isTranscribing) {
      return 'SPEECH PROCESSING // WHISPER.CPP OFFLINE DECODE...';
    }
    if (ttsState === 'synthesizing') {
      return `PREPARING OFFLINE VOICE (${ttsStatus?.active_voice_name || 'ONECORE'})...`;
    }
    if (ttsState === 'speaking' || convState === 'speaking') {
      return `SPEAKING OFFLINE (${ttsStatus?.active_voice_name || 'ONECORE'}) // BARGE-IN ARMED`;
    }
    if (ttsState === 'paused') {
      return `PLAYBACK PAUSED (${ttsStatus?.active_voice_name || 'ONECORE'})`;
    }
    if (isLoadingModel) return 'LOADING OFFLINE WHISPER MODEL INTO RAM...';
    if (isSpeechDetected) return 'SPEECH DETECTED // BUFFERING WITH 240ms PRE-ROLL...';
    if (isListeningResumed) return 'LISTENING RESUMED // BARGE-IN READY';
    if (convState === 'listening' || isVoiceActive) {
      return 'LISTENING (RNNOISE + VAD + BARGE-IN MONITOR)...';
    }
    if (conversationNotice?.toLowerCase().includes('stopped') || conversationNotice?.toLowerCase().includes('cancelled')) {
      return 'STOPPED / CANCELLED — READY';
    }
    return 'AWAITING DIRECTIVE';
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
              <div className="flex flex-wrap items-center gap-x-2 text-[10px] text-cyan-500/80 font-mono">
                <span>STATUS: ONLINE</span>
                <span>•</span>
                <span>ROUTING: {routingMode.toUpperCase()}</span>
                <span>•</span>
                <span className={isSttReady ? 'text-cyan-300' : 'text-amber-400'}>
                  STT: {isSttReady ? sttStatus?.active_model_id?.toUpperCase() || 'READY' : 'UNLOADED'}
                </span>
                <span>•</span>
                <span
                  className={
                    !isTtsOutputAvailable || ttsState === 'error'
                      ? 'text-red-400'
                      : isTtsSpeaking
                      ? 'text-indigo-300 font-bold'
                      : isTtsPaused
                      ? 'text-amber-300'
                      : 'text-cyan-300'
                  }
                >
                  TTS:{' '}
                  {!isTtsOutputAvailable
                    ? 'NO OUTPUT'
                    : !ttsStatus?.enabled
                    ? 'DISABLED'
                    : ttsState.toUpperCase()}
                </span>
                <span>•</span>
                <span
                  className={
                    isConvInterrupted
                      ? 'text-amber-300 font-bold animate-pulse'
                      : isConvRecovering
                      ? 'text-orange-300 font-bold'
                      : isConvProcessing
                      ? 'text-amber-200 font-bold'
                      : isConvAiResponding
                      ? 'text-cyan-300 font-bold animate-pulse'
                      : convState === 'speaking'
                      ? 'text-indigo-300 font-bold'
                      : convState === 'listening'
                      ? 'text-emerald-300 font-bold'
                      : 'text-slate-400'
                  }
                >
                  CONV: {convState.toUpperCase().replace('_', ' ')}
                </span>
                <span>•</span>
                <span className="flex items-center space-x-1 text-emerald-400">
                  <ShieldCheck className="w-3 h-3 inline" />
                  <span>LOCAL AUDIO ISOLATION</span>
                </span>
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

        {/* Center Futuristic AI Visualization Orb & Audio State Badge */}
        <div className="py-4 flex flex-col items-center justify-center">
          <div className="relative flex items-center justify-center w-28 h-28 my-2">
            <div
              className={`absolute inset-0 rounded-full border border-cyan-500/30 transition-all duration-300 ${
                isThinking
                  ? 'animate-spin border-cyan-400'
                  : isConvInterrupted
                  ? 'scale-125 border-amber-400 animate-ping'
                  : isConvRecovering
                  ? 'scale-110 border-orange-400 animate-pulse'
                  : isTtsSpeaking
                  ? 'scale-120 border-indigo-400/90 animate-pulse'
                  : isSpeechDetected
                  ? 'scale-125 border-emerald-400/80 animate-pulse'
                  : isVoiceActive
                  ? 'scale-110 border-cyan-400/60'
                  : ''
              }`}
            />
            <div
              className={`absolute inset-2 rounded-full border border-dashed border-blue-400/40 ${
                isThinking || isConvProcessing ? 'animate-reverse-spin' : ''
              }`}
            />
            <div
              className={`w-16 h-16 rounded-full bg-gradient-to-tr flex items-center justify-center shadow-lg transition-all duration-300 ${
                isConvInterrupted
                  ? 'from-amber-400 to-orange-500 scale-125 shadow-amber-500/70 animate-pulse'
                  : isConvRecovering
                  ? 'from-orange-500 to-red-500 scale-110 shadow-orange-500/50 animate-pulse'
                  : isSpeechDetected
                  ? 'from-emerald-400 to-teal-500 scale-125 shadow-emerald-500/60 animate-pulse'
                  : isTtsSpeaking
                  ? 'from-indigo-400 to-cyan-400 scale-110 shadow-indigo-500/60 animate-pulse'
                  : isVoiceActive
                  ? 'from-cyan-400 to-blue-500 scale-110 shadow-cyan-500/50'
                  : isThinking
                  ? 'from-cyan-500 to-blue-600 scale-110 shadow-cyan-500/60 animate-pulse'
                  : 'from-cyan-600 to-blue-700 shadow-cyan-500/20'
              }`}
            >
              <Radio
                className={`w-8 h-8 text-black transition-all ${
                  isSpeechDetected
                    ? 'scale-125'
                    : isVoiceActive
                    ? 'animate-bounce'
                    : ''
                }`}
              />
            </div>
          </div>

          <div className="flex flex-col items-center space-y-1">
            <span
              className={`text-[11px] font-mono tracking-wider transition-colors ${
                isTranscribing
                  ? 'text-amber-300 font-bold'
                  : isSpeechDetected
                  ? 'text-emerald-300 font-bold'
                  : isVoiceActive
                  ? 'text-cyan-300'
                  : 'text-cyan-400/80'
              }`}
            >
              {getVoiceStateLabel()}
            </span>

            {/* Live Audio Level Meter & Decibels */}
            {isVoiceActive && (
              <div className="flex items-center space-x-2 pt-1">
                <Volume2 className="w-3.5 h-3.5 text-cyan-400" />
                <div className="w-32 h-1.5 bg-black/60 rounded-full overflow-hidden border border-cyan-500/30">
                  <div
                    className={`h-full transition-all duration-75 rounded-full ${
                      isSpeechDetected
                        ? 'bg-gradient-to-r from-emerald-400 to-teal-300'
                        : 'bg-cyan-500'
                    }`}
                    style={{ width: `${levelPercent}%` }}
                  />
                </div>
                <span className="text-[10px] font-mono text-cyan-400/70">
                  {audioLevelDbfs > -99 ? `${audioLevelDbfs.toFixed(1)} dBFS` : 'SILENCE'}
                </span>
              </div>
            )}

            {(conversationNotice || interruptionBannerMs !== null || isConvInterrupted || isConvRecovering) && (
              <div
                className={`mt-2 w-full max-w-xl px-3 py-1.5 rounded-lg border text-[11px] font-mono flex items-center justify-between gap-2 ${
                  isConvInterrupted || interruptionBannerMs !== null
                    ? 'bg-amber-950/60 border-amber-400/50 text-amber-200'
                    : isConvRecovering
                    ? 'bg-orange-950/60 border-orange-400/50 text-orange-200'
                    : isListeningResumed
                    ? 'bg-emerald-950/50 border-emerald-400/40 text-emerald-200'
                    : 'bg-slate-900/70 border-cyan-500/30 text-cyan-200'
                }`}
              >
                <div className="flex items-center space-x-2 min-w-0">
                  {isConvRecovering ? (
                    <RotateCcw className="w-3.5 h-3.5 shrink-0 animate-spin" />
                  ) : (
                    <Zap className="w-3.5 h-3.5 shrink-0" />
                  )}
                  <span className="truncate">
                    {conversationNotice || 'Barge-in status updated'}
                    {interruptionBannerMs !== null && ` • ${interruptionBannerMs}ms cancel`}
                    {lastInterruptionText ? ` • "${lastInterruptionText}"` : ''}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => clearConversationError()}
                  className="text-xs opacity-75 hover:opacity-100 shrink-0"
                  title="Dismiss conversation notice"
                >
                  <X className="w-3 h-3" />
                </button>
              </div>
            )}

            {ttsError && (
              <div className="mt-2 px-3 py-1.5 rounded-lg bg-red-950/60 border border-red-500/40 text-red-300 text-[11px] font-mono flex items-center space-x-2 max-w-xl">
                <VolumeX className="w-3.5 h-3.5 shrink-0" />
                <span className="truncate">{ttsError}</span>
                <button
                  type="button"
                  onClick={() => clearTtsError()}
                  className="text-red-200 hover:text-white"
                  title="Dismiss TTS error"
                >
                  <X className="w-3 h-3" />
                </button>
              </div>
            )}

            {isTtsActive && (
              <div className="mt-2 w-full max-w-xl px-3 py-2 rounded-xl bg-indigo-950/50 border border-indigo-400/40 text-indigo-100 text-[11px] font-mono flex items-center justify-between gap-2">
                <div className="flex items-center space-x-2 min-w-0 flex-1">
                  <Volume2 className="w-3.5 h-3.5 text-indigo-300 shrink-0" />
                  <span className="truncate">
                    {ttsStatus?.active_voice_name || 'OneCore Voice'} •{' '}
                    {Math.round(ttsSpeakingProgress)}%
                    {(ttsStatus?.queued_count ?? 0) > 0 && ` (+${ttsStatus?.queued_count} queued)`}
                  </span>
                </div>
                <div className="flex items-center space-x-1.5 shrink-0">
                  {isTtsPaused ? (
                    <button
                      type="button"
                      onClick={() => resumeSpeech()}
                      className="px-2 py-0.5 rounded bg-emerald-500/20 border border-emerald-400/40 text-emerald-200 hover:bg-emerald-500/30 flex items-center space-x-1"
                    >
                      <Play className="w-3 h-3" />
                      <span>RESUME</span>
                    </button>
                  ) : (
                    ttsState === 'speaking' && (
                      <button
                        type="button"
                        onClick={() => pauseSpeech()}
                        className="px-2 py-0.5 rounded bg-amber-500/20 border border-amber-400/40 text-amber-200 hover:bg-amber-500/30 flex items-center space-x-1"
                      >
                        <Pause className="w-3 h-3" />
                        <span>PAUSE</span>
                      </button>
                    )
                  )}
                  {isTtsSpeaking && (
                    <button
                      type="button"
                      onClick={() => interruptConversation()}
                      className="px-2 py-0.5 rounded bg-amber-500/25 border border-amber-400/50 text-amber-200 hover:bg-amber-500/35 flex items-center space-x-1"
                      title="Interrupt active speech and resume listening"
                    >
                      <Zap className="w-3 h-3" />
                      <span>BARGE-IN</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => stopSpeech()}
                    className="px-2 py-0.5 rounded bg-red-500/20 border border-red-400/40 text-red-200 hover:bg-red-500/30 flex items-center space-x-1"
                  >
                    <Square className="w-3 h-3" />
                    <span>STOP</span>
                  </button>
                  {(ttsStatus?.queued_count ?? 0) > 0 && (
                    <button
                      type="button"
                      onClick={() => clearTtsQueue()}
                      className="px-2 py-0.5 rounded bg-white/10 border border-white/20 text-slate-300 hover:text-white text-[10px]"
                    >
                      CLEAR Q
                    </button>
                  )}
                </div>
              </div>
            )}

            {/* Offline STT Active Status / Error / Transcript Box */}
            {sttError && (
              <div className="mt-2 px-3 py-1.5 rounded-lg bg-red-950/60 border border-red-500/40 text-red-300 text-[11px] font-mono flex items-center space-x-2 max-w-xl">
                <AlertCircle className="w-3.5 h-3.5 shrink-0" />
                <span className="truncate">{sttError}</span>
              </div>
            )}

            {isTranscribing && (
              <div className="mt-2 px-3 py-1.5 rounded-lg bg-amber-950/50 border border-amber-500/40 text-amber-200 text-[11px] font-mono flex items-center space-x-2">
                <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" />
                <span>Decoding 16kHz PCM offline via whisper.cpp...</span>
                <button
                  type="button"
                  onClick={() => cancelSttTranscription()}
                  className="ml-2 px-2 py-0.5 rounded bg-red-500/20 border border-red-500/40 text-red-300 hover:bg-red-500/30 text-[10px]"
                >
                  CANCEL
                </button>
              </div>
            )}

            {lastTranscript && !isTranscribing && (
              <div className="mt-2 w-full max-w-xl p-2.5 rounded-xl bg-cyan-950/40 border border-cyan-500/30 text-xs font-mono space-y-1.5">
                <div className="flex items-center justify-between text-[10px] text-cyan-400">
                  <span>
                    OFFLINE TRANSCRIPT // {lastTranscript.language.toUpperCase()} • {lastTranscript.inference_ms}ms (RTF {lastTranscript.real_time_factor.toFixed(2)})
                  </span>
                  <div className="flex items-center space-x-2">
                    {!lastTranscript.is_blank_or_noise && lastTranscript.text && (
                      <>
                        <button
                          type="button"
                          onClick={() =>
                            speakText(lastTranscript.text, { interrupt: false }).catch(() => {})
                          }
                          className="px-2 py-0.5 rounded bg-indigo-500/20 border border-indigo-400/40 text-indigo-200 hover:bg-indigo-500/30 flex items-center space-x-1"
                          title="Speak transcript offline"
                        >
                          <Volume2 className="w-3 h-3" />
                          <span>SPEAK</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            setInput((prev) =>
                              prev ? `${prev} ${lastTranscript.text}` : lastTranscript.text
                            )
                          }
                          className="px-2 py-0.5 rounded bg-cyan-500/20 border border-cyan-500/40 text-cyan-200 hover:bg-cyan-500/30 flex items-center space-x-1"
                        >
                          <Check className="w-3 h-3" />
                          <span>USE TEXT</span>
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      onClick={() => clearTranscript()}
                      className="text-slate-400 hover:text-white"
                      title="Clear Transcript"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
                <p className="text-cyan-100 leading-snug">
                  {lastTranscript.is_blank_or_noise || !lastTranscript.text
                    ? '[Silence / non-speech audio ignored]'
                    : lastTranscript.text}
                </p>
              </div>
            )}
          </div>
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
              <div className="text-[10px] text-cyan-400 font-bold mb-1 uppercase flex items-center justify-between gap-2">
                <span>{msg.role === 'user' ? 'OPERATOR' : 'NEXORA CORE'}</span>
                <div className="flex items-center space-x-2">
                  {msg.routing && (
                    <span className="text-[9px] text-slate-400 font-normal">
                      {msg.routing.provider} // {msg.routing.model}
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={() => speakText(msg.content, { interrupt: true }).catch(() => {})}
                    className="px-1.5 py-0.5 rounded bg-white/5 hover:bg-indigo-500/20 text-indigo-300 border border-white/10 flex items-center space-x-1 text-[9px] normal-case"
                    title="Speak message offline"
                  >
                    <Volume2 className="w-2.5 h-2.5" />
                    <span>Speak</span>
                  </button>
                </div>
              </div>
              <p className="leading-relaxed">{msg.content}</p>
            </div>
          ))}
          {isThinking && streamingMessage && (
            <div className="p-3 rounded-xl border bg-black/60 border-cyan-500/40 text-cyan-100 mr-12">
              <div className="text-[10px] text-cyan-400 font-bold mb-1 uppercase">
                NEXORA CORE // STREAMING
              </div>
              <p className="leading-relaxed whitespace-pre-wrap">{streamingMessage}</p>
            </div>
          )}
        </div>

        {/* Tactical Confirmation Gate */}
        {pendingConfirmations.length > 0 && (
          <div className="my-2 px-3 py-2 rounded-xl bg-amber-950/60 border border-amber-400/50 text-[11px] font-mono flex flex-wrap items-center justify-between gap-2 text-amber-200">
            <span className="truncate">{pendingConfirmations[0].description}</span>
            <div className="flex items-center space-x-2 shrink-0">
              <button
                type="button"
                onClick={() => resolveConfirmation(true, pendingConfirmations[0].action_id)}
                className="px-2 py-0.5 rounded bg-amber-400 text-black font-bold hover:bg-amber-300"
              >
                CONFIRM
              </button>
              <button
                type="button"
                onClick={() => resolveConfirmation(false, pendingConfirmations[0].action_id)}
                className="px-2 py-0.5 rounded bg-white/10 text-slate-200 hover:bg-white/20"
              >
                ABORT
              </button>
            </div>
          </div>
        )}

        {/* HUD Command Console Input */}
        <form onSubmit={handleSubmit} className="pt-3 border-t border-cyan-500/20 flex items-center space-x-2">
          <button
            type="button"
            onClick={() => setVoiceAutoReply(!(conversationStatus?.auto_voice_reply ?? true))}
            className={`p-2.5 rounded-xl border transition-all flex items-center space-x-1 ${
              (conversationStatus?.auto_voice_reply ?? true)
                ? 'bg-cyan-500/20 border-cyan-400/50 text-cyan-200'
                : 'bg-slate-900/60 border-white/10 text-slate-400'
            }`}
            title="Toggle Automatic Voice AI Reply & TTS Playback"
          >
            <span className="text-[10px] font-mono uppercase">
              {(conversationStatus?.auto_voice_reply ?? true) ? 'AUTO' : 'STT'}
            </span>
          </button>
          <button
            type="button"
            onClick={handleConversationToggle}
            className={`p-2.5 rounded-xl border transition-all flex items-center space-x-1.5 ${
              conversationStatus?.is_active
                ? 'bg-emerald-500/20 border-emerald-400/60 text-emerald-200 shadow-sm shadow-emerald-500/20'
                : 'bg-indigo-950/40 border-indigo-500/30 text-indigo-300 hover:bg-indigo-500/20'
            }`}
            title={
              conversationStatus?.is_active
                ? 'Stop Continuous Listening & Barge-In Session'
                : 'Start Voice Conversation Mode (Continuous Listening + Barge-In Interruption)'
            }
          >
            <Zap className="w-4 h-4" />
            <span className="text-[10px] font-mono uppercase">
              {conversationStatus?.is_active ? 'CONV ON' : 'BARGE-IN'}
            </span>
          </button>

          <button
            type="button"
            onClick={handleMicToggle}
            className={`p-2.5 rounded-xl border transition-all flex items-center space-x-1.5 ${
              isSpeechDetected
                ? 'bg-emerald-500/20 border-emerald-500 text-emerald-300 animate-pulse'
                : isVoiceActive
                ? 'bg-red-500/20 border-red-500/50 text-red-400'
                : 'bg-cyan-950/40 border-cyan-500/30 text-cyan-400 hover:bg-cyan-500/20'
            }`}
            title={
              isVoiceActive
                ? 'Stop Microphone Capture'
                : isSttReady
                ? 'Start Offline Voice Capture & STT'
                : 'Start Voice Capture (Load STT Model in Settings for Transcription)'
            }
          >
            <Mic className="w-4 h-4" />
            <span className="text-[10px] font-mono uppercase">
              {isVoiceActive ? 'REC' : 'MIC'}
            </span>
          </button>

          <div className="flex items-center space-x-1 px-2 py-2 rounded-xl bg-black/60 border border-cyan-500/30 text-cyan-300">
            <Globe className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
            <select
              aria-label="STT Language"
              value={sttLanguage}
              onChange={(e) => updateSttLanguage(e.target.value as SttLanguage)}
              className="bg-transparent text-[10px] font-mono uppercase focus:outline-none cursor-pointer text-cyan-200"
            >
              <option value="auto" className="bg-slate-900">AUTO</option>
              <option value="english" className="bg-slate-900">EN</option>
              <option value="tamil" className="bg-slate-900">TA</option>
            </select>
          </div>

          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="ENTER TACTICAL DIRECTIVE..."
            className="flex-1 bg-black/60 border border-cyan-500/30 rounded-xl px-4 py-2.5 text-xs text-cyan-200 placeholder:text-cyan-800 focus:outline-none focus:border-cyan-400 font-mono tracking-wider"
          />

          {isThinking ? (
            <button
              type="button"
              onClick={stopGeneration}
              className="bg-red-500 hover:bg-red-400 text-black px-4 py-2.5 rounded-xl text-xs font-mono font-bold flex items-center space-x-1.5 transition-all"
            >
              <Square className="w-3.5 h-3.5" />
              <span>HALT</span>
            </button>
          ) : (
            <button
              type="submit"
              disabled={!input.trim()}
              className="bg-cyan-500 hover:bg-cyan-400 disabled:opacity-30 text-black px-4 py-2.5 rounded-xl text-xs font-mono font-bold flex items-center space-x-1.5 transition-all shadow-md shadow-cyan-500/30"
            >
              <span>EXEC</span>
              <Send className="w-3.5 h-3.5" />
            </button>
          )}
        </form>
      </div>
    </div>
  );
};
