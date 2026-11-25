# NEXORA AI — PHASE 3.5: BARGE-IN & VOICE CONVERSATION INFRASTRUCTURE
## FINAL ACCEPTANCE, ARCHITECTURE & HARDWARE VERIFICATION REPORT

**Target Platform:** Windows 11 x64  
**Target Hardware:** AMD Ryzen 3 3300U (4 Cores / 4 Threads), 12 GB RAM, AMD Radeon Vega Integrated Graphics  
**Baseline Git Commit:** `fb657b605073a24b404fa08a8c1ecff4aa3aac38` (`feat(tts): implement offline speech synthesis and playback`)  
**Phase Status:** **COMPLETE & VERIFIED (`PHASE 3.5 OVERALL RESULT: PASS`)**  
**Prohibited Scope Confirmed Excluded:** Zero wake-word detection, zero autonomous LLM response/TTS reply loops, zero full adaptive NLMS acoustic echo cancellation (AEC) claims, and zero cloud STT/TTS endpoints or silent cloud fallback.

---

## 1. Executive Summary

Phase 3.5 connects NEXORA AI's existing offline voice components (`cpal`/WASAPI capture, RNNoise `AudioDenoiser`, `VoiceActivityDetector`, local `whisper.cpp` STT, Windows OneCore offline TTS, `ResourceManager`, and `PermissionGuard`) into a controlled, privacy-preserving voice conversation loop supporting real-time user barge-in during TTS playback.

Key verified outcomes on target Windows 11 hardware (`scripts/phase3_5_results.json`):
- **Unified Conversation State Machine:** `ConversationManager` enforces explicit states (`Idle`, `Listening`, `ProcessingSpeech`, `Speaking`, `Interrupted`, `Recovering`) unified with `AudioState`, `SttState`, and `TtsState` through a single utterance sink (`conversation_manager.ensure_started()`).
- **Rapid TTS Cancellation:** Real CPAL/WASAPI hardware cancellation on `Speakers (3- USB PnP Sound Device)` measured **15 ms max observed latency** (`Cycle 1: 15 ms` / `4 ms` reported; `Cycle 2: 10 ms` / `8 ms` reported), clearing active playback and queued TTS items cleanly without deadlocks or restarts.
- **Interrupted Speech Preservation & Offline STT:** 240 ms circular pre-roll (`PRE_ROLL_FRAMES = 8`, 3,840 samples at 16 kHz) retains opening speech frames across barge-in transitions, and live OneCore -> 16 kHz resample -> `whisper-server.exe` (`whisper-base-q5_1`) transcription decoded `"Stop reading now."` locally in `12,350 ms` (`is_local: true`) with duplicate utterance rejection.
- **Full Validation Clean Pass:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (**96 passed across 24 test binaries, 0 failed, 0 ignored**), `barge_in_integration` (`exit=0`), `npm run typecheck`, Vitest (`exit=0`), Vite production build (`exit=0`), and privacy/boundary audits (`passed=True`).

---

## 2. Unified Voice Conversation Architecture & State Machine

Phase 3.5 eliminates split capture/STT routing by placing `ConversationManager` (`crates/nexora-voice/src/conversation.rs`) in front of `VoiceManager`, `TtsManager`, and `SttManager`:

```
  [User Control: HUD Mic/Barge-In/Interrupt or Manual TTS Speak]
                 │  (PermissionGuard Capability::VoiceAudioIo + LOCAL_ONLY)
                 ▼
  [ConversationManager (nexora-voice)]  <── Lifecycle Monitor & ResourceManager
     │  States: Idle | Listening | ProcessingSpeech | Speaking | Interrupted | Recovering
     ├─► VoiceManager (cpal WASAPI Capture -> RNNoise -> AudioResampler 16kHz -> VoiceFramePipeline)
     │      ├─ 240ms Circular Pre-Roll (8 x 30ms frames)
     │      ├─ BargeInDetector + PlaybackReferenceState (lock-free RMS & echo-tail timer)
     │      └─ Single Unified Utterance Sink ──► SttManager (whisper-server.exe, 45s timeout, dedup)
     └─► TtsManager (WindowsOneCoreBackend COM -> play_cpal_owned_thread)
            └─ Generation counter + Notify stop (< 15ms hardware pause & queue clear)
```

### 2.1 State Transition Rules (`ConversationState`)
Implemented in `ConversationState::can_transition_to`:
- `Idle` $\leftrightarrow$ `Listening`, `Idle` $\rightarrow$ `Speaking`, `Idle` $\rightarrow$ `Recovering`
- `Listening` $\leftrightarrow$ `ProcessingSpeech`, `Listening` $\leftrightarrow$ `Speaking`, `Listening` $\rightarrow$ `Interrupted`, `Listening` $\rightarrow$ `Recovering`, `Listening` $\rightarrow$ `Idle`
- `Speaking` $\rightarrow$ `Interrupted` $\rightarrow$ `Listening` / `ProcessingSpeech`
- `Recovering` $\rightarrow$ `Listening` / `Idle` (device-disconnect recovery stops capture safely and transitions to `Recovering`, clearing transient error states once hardware settles, while `AudioState::Error -> AudioState::Stopping` in `crates/nexora-voice/src/state.rs` prevents stuck teardown transitions).

### 2.2 Desktop Integration & Shutdown Safety
- `apps/desktop/src-tauri/src/main.rs` removes direct raw `stt_sink` wiring and installs `conversation_manager.ensure_started()` as the sole utterance sink, emitting `"conversation-telemetry"` events to the WebView.
- `RunEvent::Exit` explicitly invokes `conversation_manager.shutdown().await` in addition to TTS, STT, voice, and AI shutdown hooks.
- Six capability-guarded Tauri commands were added in `apps/desktop/src-tauri/src/commands.rs`: `conversation_start`, `conversation_stop`, `conversation_get_status`, `conversation_interrupt`, `conversation_update_barge_in_config`, and `conversation_clear_error`. All mutating routes validate `PermissionGuard` (`check_tts_permissions`).
- Existing `tts_speak` routes through `conversation_manager.speak(...)` so conversation state tracks `Speaking` accurately whenever TTS plays.

---

## 3. Playback-Aware Barge-In Detection & Echo/False-Trigger Protection

Implemented in `crates/nexora-voice/src/barge_in.rs`, `crates/nexora-voice/src/tts_playback.rs`, and `crates/nexora-voice/src/manager.rs`.

### 3.1 Real-Time Playback Reference Telemetry
- `PlaybackReferenceState` records atomic state (`is_playing`, `rms_dbfs_x10`, `last_active_ms`) directly inside `fill_output_buffer` on every CPAL output callback using zero allocations and zero locks.
- `clear_for_interruption()` resets playback reference flags immediately when barge-in cancellation starts so incoming user speech frames are never masked after TTS stops.

### 3.2 Multi-Gate `BargeInDetector`
Operating on 30 ms RNNoise-denoised 16 kHz canonical mono frames (`480` samples), `BargeInDetector::evaluate_frame` combines five checks before firing `BargeInEvent`:
1. **Quiet-Only Ambient Floor Adaptation:** Updates `ambient_floor_dbfs` (`[-80.0, -38.0]` dBFS) only when playback is inactive and VAD is non-speech, keeping fan/room noise above false-trigger range without raising the floor during speech or speaker bleed.
2. **Environment Mode (`Headset` vs `Speaker`):**
   - `BargeInEnvironmentMode::Headset` (default): `4..7` confirmation frames (`120..210 ms` depending on sensitivity), minimum `-48.0` dBFS, playback masking `playback.rms_dbfs - 28.0`, configurable `echo_tail_suppression_ms` (`[80, 1000]` ms, default `200` ms).
   - `BargeInEnvironmentMode::Speaker`: `6..9` confirmation frames (`180..270 ms`), higher `-40.0` dBFS minimum floor, stricter playback masking (`playback.rms_dbfs - 14.0 + (4.0 - 3.0 * sensitivity)`), and minimum `300` ms (`[300, 1200]` ms) echo-tail suppression.
3. **Impulsive Transient Rejection:** Rejects single-frame desk taps/clicks (`crest_factor >= 7.5`, or `> 18.0 dB` frame energy jump combined with `crest_factor >= 4.8`).
4. **Vocal Zero-Crossing Rate Gate:** Requires ZCR inside human articulation bounds `[0.008, 0.35]` to filter high-frequency hiss and metallic artifacts.
5. **Streak Confirmation & Post-Interrupt Cooldown:** Requires consecutive qualifying frames without resetting on silence (`cooldown_until` enforced via `post_interrupt_cooldown_ms`, default `600` ms clamped `[200, 3000]`).

> [!NOTE]
> NEXORA AI Phase 3.5 uses **playback-aware energy/envelope masking, RNNoise denoising, spectral/impulse rejection, and echo-tail suppression**. It does **not** perform full-duplex adaptive nonlinear acoustic echo cancellation (NLMS AEC). `Headset` mode is recommended for lowest barge-in threshold; `Speaker` mode suppresses moderate speaker-to-mic bleed but cannot cancel heavy acoustic feedback at high speaker volume close to an unshielded combo microphone.

### 3.3 Engineering Fixes Discovered During Hardware Verification
1. **Non-Blocking WASAPI Teardown (`tts_playback.rs` & `tts.rs`):** Initial hardware testing showed cold first-stream USB WASAPI `stream.pause()` / `drop(stream)` plus a 120 ms polling sleep in `TtsManager::stop()` could stall cancellation up to `338–546 ms`. Caching initial WASAPI device metadata in `TtsManager::get_status()`, replacing polling loops with `Notify` (`progress_notify` and `playback_idle_notify`), moving CPAL `Stream` ownership into `play_cpal_owned_thread`, and signaling `Err(VoiceError::TtsCancelled)` immediately after `fill_output_buffer` zeroes samples and before `stream.pause()`/`drop(stream)` reduced live hardware cancellation to **`10–15 ms`**.
2. **Loopback Port Probing Without Listening Bind (`stt.rs`):** `TcpListener::bind("127.0.0.1:0")` in newly linked Rust test executables stalled on this Windows 11 environment prior to spawning `whisper-server.exe`. Replacing host-side listening binds in `WhisperServerBackend::allocate_loopback_port()` with non-listening loopback `TcpStream::connect_timeout` port probing (`19_200..`) resolved the hang while `whisper-server.exe` continued binding its assigned `127.0.0.1` loopback port cleanly.
3. **Ryzen 3 3300U CPU Whisper Timeout Calibration (`conversation.rs`):** Raised `DEFAULT_CONVERSATION_STT_TIMEOUT_MS` from `20,000 ms` to `45,000 ms` after observing loaded CPU `whisper-base-q5_1` decode latencies reaching `12.3–22.6 s`.

---

## 4. Verification Summary (Simulated vs Hardware Results)

All results below were recorded cleanly after the final code edit via `python scripts/acceptance_test_phase3_5.py` and saved in `scripts/phase3_5_results.json`:

### 4.1 Automated Software & UI Checks (Simulated / Unit / Build)
| Check | Scope & Coverage | Result | Duration |
| :--- | :--- | :---: | :---: |
| `cargo fmt --all -- --check` | Full Rust workspace formatting | **PASS** | 2.55 s |
| `cargo clippy --workspace --all-targets -- -D warnings` | Zero-warning strict lint across all crates & tests | **PASS** | 88.19 s |
| `cargo test --workspace -- --test-threads=1` | 96 tests across 24 binaries (including 4 `barge_in.rs`, 8 `conversation.rs`, 2 `manager.rs` Phase 3.5 tests + `nexora-ai`, `nexora-security`, `nexora-storage`, `nexora-voice`, `nexora-tests`) | **PASS (96/96, 0 ignored)** | 360.77 s |
| `npm run typecheck` | Shared TypeScript types, IPC client, Zustand store, HUD & Settings React views | **PASS** | 31.71 s |
| `npm run test --workspace=@nexora/desktop` | Frontend Vitest suite (includes `apps/desktop/src/__tests__/conversation.test.ts` testing store telemetry, sensitivity clamp, HUD `"BARGE-IN"` / `"CONV:"` rendering, and `SettingsView`) | **PASS** | 31.19 s |
| `npm run build` | Production Vite bundle | **PASS** | 58.47 s |

### 4.2 Real Hardware Barge-In & Offline Whisper Checks
- **Detected Audio Hardware:**
  - Default Mic: `Microphone (3- USB PnP Sound Device)` (`48,000 Hz`, `2 ch`)
  - Other Inputs: `CABLE Output (VB-Audio Virtual Cable)` (`48,000 Hz`, `2 ch`), `Microphone Array (Realtek(R) Audio)` (`48,000 Hz`, `2 ch`)
  - Output Device: `Speakers (3- USB PnP Sound Device)` (`available=true`)
- **Live OneCore + CPAL Cancellation Integration (`test_hardware_barge_in_lifecycle_and_rapid_tts_cancellation`):**
  - Cycle 1: Cancelled in **`15 ms` observed** (`4 ms` reported), post-state `Listening`, audio state `Listening`
  - Cycle 2: Cancelled in **`10 ms` observed** (`8 ms` reported), post-state `Listening`, audio state `Listening`
  - Clean `stop_conversation()` -> `Idle` -> `start_conversation()` -> `Listening` -> `shutdown()` -> `Idle`.
- **Live OneCore -> 16 kHz -> `whisper-server.exe` Interrupted Utterance Test (`test_interrupted_pcm_pipeline_with_real_whisper_server_if_available`):**
  - Synthesized `"Stop reading now."` via Windows OneCore, resampled to 16 kHz (`AudioUtterance::from_interruption_pcm`), decoded locally on `whisper-base-q5_1`:
    - `text`: `"Stop reading now."`
    - `language`: `"english"`
    - `inference_ms`: `12350`
    - `is_local`: `true`
  - Confirmed exact duplicate utterance ID was deduplicated (`Ok(None)`).

> [!IMPORTANT]
> **Simulated vs Physical Spoken Testing Boundary:** Live hardware tests exercised real Windows OneCore synthesis, real WASAPI/CPAL capture and output audio streams, and real `whisper-server.exe` CPU inference, with interruption notification triggered programmatically in the hardware harness (`vm.barge_in_notifier().notify_one()`). Vocal rejection/trigger selectivity (`test_short_impulse_click_and_high_zcr_noise_rejected_during_playback`, `test_stationary_fan_noise_and_speaker_bleed_rejected`, `test_genuine_human_speech_triggers_barge_in_under_300ms_budget`, `test_two_isolated_short_bursts_do_not_accumulate_into_false_interrupt`, `test_pre_roll_preserves_opening_words_and_utterance_bounded`, and `test_barge_in_suppresses_echo_then_captures_interruption_end_to_end`) was verified via deterministic PCM test vectors rather than unscripted human acoustic room trials.

---

## 5. Security, Privacy & UI Controls

### 5.1 Privacy & Capability Audit (`privacy_and_architecture.passed = true`)
- **Zero persistent audio files:** Repo audit confirmed `0` `.wav`, `.mp3`, `.ogg`, `.flac`, `.aac`, or `.m4a` files written inside workspace directories (`leaked_audio_files: []`); PCM buffers use in-memory `Zeroize`.
- **Zero cloud endpoints or silent fallback:** Audited `barge_in.rs`, `conversation.rs`, `manager.rs`, and `commands.rs` (`cloud_hits: []`); STT binds exclusively to `127.0.0.1` with `.no_proxy()` and TTS runs strictly via in-process Windows OneCore COM.
- **Permission & scope enforcement:** Verified `check_tts_permissions` on all `conversation_*` Tauri IPC entrypoints and confirmed zero automatic LLM/chat prompt dispatch (`no_auto_llm_or_wakeword: true`).

### 5.2 UI Visibility (`HudView.tsx` & `SettingsView.tsx`)
- **`HudView.tsx`:** Displays live conversation badges (`LISTENING`, `SPEAKING`, `INTERRUPTED`, `SPEECH PROCESSING`, `RECOVERING`, `STOPPED`), interruption cancellation banner latency (`ms`), captured interruption preview, quick `BARGE-IN` session toggle, and manual `INTERRUPT` button when TTS is speaking.
- **`SettingsView.tsx`:** Exposes `Barge-In & Interruption Protection` settings (Enable/Disable toggle, `Headset` vs `Speaker (Echo Protection)` mode selector, sensitivity slider `[0.00, 1.00]`, live telemetry counters for interruptions and suppressed false triggers, and explicit privacy/NLMS-free scope disclosure).

---

## 6. Known Limitations & Future Roadmap

1. **Acoustic Coupling on Unshielded Speakers:** Without full NLMS AEC, very loud speaker playback close to a built-in laptop/combo USB microphone may still leak past envelope masking unless `Speaker` mode and conservative sensitivity (`<= 0.45`) or headphones are used.
2. **CPU Whisper Latency Budget:** Under high system load on Ryzen 3 3300U, `whisper-base-q5_1` CPU decode latency (`12.3–22.6 s`) leaves noticeable pause between spoken interruption completion and transcript arrival; GPU/OpenVINO acceleration or streaming partial decode belongs to later optimization.
3. **Deferred to Phase 3.6+:**
   - Optional user-controlled connection from confirmed STT transcripts into AI Router prompt execution and automatic spoken responses.
   - Optional adaptive acoustic echo cancellation (AEC) if open-speaker hands-free use cases require it.
