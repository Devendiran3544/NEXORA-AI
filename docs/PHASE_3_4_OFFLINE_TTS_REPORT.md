# NEXORA AI — PHASE 3.4: OFFLINE TEXT-TO-SPEECH (TTS)
## FINAL ACCEPTANCE, ENGINE EVALUATION & ARCHITECTURAL REPORT

**Target Platform:** Windows 11 x64  
**Target Hardware:** AMD Ryzen 3 3300U (4 Cores / 4 Threads), 12 GB RAM, AMD Radeon Vega Integrated Graphics  
**Baseline Git Commit:** `f70d3c3c48a45d26f2347e8726231b69ef92f5e9` (`feat(stt): implement offline whisper speech recognition`)  
**Phase Status:** **COMPLETE & VERIFIED**  
**Prohibited Scope Confirmed Excluded:** Zero wake-word detection, zero automatic AI conversational speech output, zero full-duplex barge-in interruption, and zero cloud TTS APIs or silent fallback.

---

## 1. Executive Summary & Engine Evaluation

Phase 3.4 implements a resource-efficient, strictly offline Text-to-Speech (TTS) subsystem in `nexora-voice` integrated cleanly with `ResourceManager`, `PermissionGuard`, Tauri IPC/telemetry, and React HUD/Chat/Settings views.

### 1.1 Engine Evaluation on Ryzen 3 3300U

| Candidate Engine | Disk Footprint | Transient RAM | Voices Found on Test Hardware | Pause / Stop Control | Verdict |
| :--- | :---: | :---: | :--- | :--- | :--- |
| **Windows OneCore COM (`Speech_OneCore\Voices`) + `cpal` Sink** | **0 MB** (OS pre-installed) | **~15–32 MB** | **6 offline voices** (`David`, `Zira`, `Mark`, `Ravi`, `Heera`, `Valluvar`) | **Instantaneous (`< 300 ms`) + Sample-Exact Pause/Resume** | **SELECTED (Implemented)** |
| Classic SAPI5 Desktop (`System.Speech` / `SPCAT_VOICES`) | 0 MB | ~15 MB | Only 2 (`Microsoft David Desktop`, `Microsoft Zira Desktop`) — lacks Tamil | Coarse SAPI queue purge | Used only as registry fallback if OneCore empty |
| Piper Neural ONNX TTS | ~60–180 MB per voice + ONNX Runtime | ~150–350 MB | Requires external model & binary download; official Tamil support limited/experimental | Process kill / pipe abort | Deferred as optional future enhancement to avoid heavy RAM/binary bloat |

**Why OneCore In-Memory Synthesis + `cpal` Output Was Chosen:**
1. Accessing `HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech_OneCore\Voices` directly via Win32 COM (`ISpObjectTokenCategory` + `ISpVoice` + `ISpStream` backed by `CreateStreamOnHGlobal`) exposes all **6 pre-installed offline Windows 11 voices**, including **Tamil (`Microsoft Valluvar - ta-IN`)**, with zero external binaries or model downloads.
2. Rendering directly into an in-memory COM `IStream` (`22,050 Hz`, 16-bit mono PCM) with `SPF_IS_NOT_XML` and streaming through an isolated `cpal` WASAPI output thread gives sample-exact Pause/Resume, sub-300ms hardware cancellation, automatic resampling (`AudioResampler` $\rightarrow$ device `48,000 Hz` stereo), zero SSML/XML injection risk, and complete isolation from microphone capture and the WebView UI thread.

---

## 2. Pipeline Architecture & Security Guarantees

```
  [Manual User Trigger: HUD "Speak" / Transcript "SPEAK" / Settings "Test"]
                 │  (Strict Capability::VoiceAudioIo check, ZERO auto-AI-reply)
                 ▼
  [TtsManager (nexora-voice)]
    ├─ validate_tts_text() — reject empty/control/oversized (> 4,000 chars)
    ├─ ResourceManager::validate_tts_admission(32 MB) — pool ceiling + 512 MB OS reserve
    ├─ Bounded Queue (MAX_TTS_QUEUE_CAPACITY = 8, non-overlapping sequential worker)
    └─ Script Auto-Router (contains_tamil_script '\u{0B80}'..='\u{0BFF}')
                 │
                 ▼
  [Isolated COM STA Thread: WindowsOneCoreBackend]
    ├─ SpObjectTokenCategory (OneCore) -> ISpVoice::Speak(SPF_IS_NOT_XML)
    └─ CreateStreamOnHGlobal -> fixed 22,050 Hz i16 mono PCM in RAM (cap ~7.9 MB)
                 │ (Generation guard discards stale buffers on immediate Stop)
                 ▼
  [Isolated CPAL Playback Thread: CpalPlaybackSink]
    ├─ prepare_mono_playback_samples() (i16 -> f32, volume gain, AudioResampler -> 48kHz)
    ├─ ZeroizingPlaybackBuffer (lock-free atomic cursor shared with audio callback)
    └─ Atomic stop/pause control + Tauri "tts-telemetry" progress events
```

### Privacy, Resource & Isolation Invariants
- **Zero Cloud Egress:** No HTTP clients or cloud API endpoints exist anywhere in TTS paths.
- **Zero Plaintext Persistence or Logging:** `tts_speak` records only metadata (`chars`, `language`, `queue_pos`) in `AuditLogger`; spoken text never touches logs or SQLite TTS history, and zero audio files (`.wav`, `.mp3`, etc.) are written to disk. PCM buffers and queued strings are zeroized via `zeroize`.
- **Microphone Isolation:** `TtsManager` holds zero references to `VoiceManager`; starting TTS never activates microphone capture.
- **UI Manual Trigger Policy:** Verified by automated test (`strictly prohibits automatic AI reply TTS playback when sending messages`) that `useAppStore.sendMessage` never invokes `IpcClient.speakTts`.

---

## 3. Enumerated Pre-Installed Offline Voices

Verified live on Windows 11 x64 (`crates/nexora-voice/tests/tts_integration.rs`):

| Voice Name | BCP-47 Lang | Gender | Engine Source | Registry Token ID |
| :--- | :---: | :---: | :--- | :--- |
| `Microsoft David` | `en-US` | Male | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_enUS_DavidM` |
| `Microsoft Mark` | `en-US` | Male | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_enUS_MarkM` |
| `Microsoft Zira` | `en-US` | Female | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_enUS_ZiraM` |
| `Microsoft Heera` | `en-IN` | Female | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_enIN_HeeraM` |
| `Microsoft Ravi` | `en-IN` | Male | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_enIN_RaviM` |
| `Microsoft Valluvar` | `ta-IN` | Male | Windows OneCore | `...\Speech_OneCore\Voices\Tokens\MSTTS_V110_taIN_ValluvarM` |

---

## 4. Verification Results (Strictly Categorized)

All automated, simulated, hardware synthesis, and live playback checks ran cleanly via [`scripts/acceptance_test_phase3_4.py`](file:///E:/NEXORA%20AI/scripts/acceptance_test_phase3_4.py) with results recorded in [`scripts/phase3_4_results.json`](file:///E:/NEXORA%20AI/scripts/phase3_4_results.json).

### 4.1 Automated Rust Unit, Resource Governance & Workspace Tests

| Check | Result | Scope & Measured Time |
| :--- | :---: | :--- |
| `cargo fmt --all -- --check` | **PASS** | All workspace crates (3.91 s) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | Zero warnings across libs, bins, Tauri desktop, and tests (111.43 s) |
| `cargo test --workspace -- --test-threads=1` | **PASS** | **80 tests passed, 0 failed, 0 ignored across 23 test binaries** (330.90 s) |

*Covered TTS unit & governance suites:* empty/oversized input rejection, queue capacity limit (`8`), queue clearing, pause/resume cursor hold in `PlaybackControl`, unavailable audio device errors, backend failure recovery, simultaneous generation cancellation, and `ResourceManager::validate_tts_headroom` pool/buffer enforcement.

### 4.2 Automated Frontend Checks & Simulated Browser Fallbacks

| Check | Result | Scope & Measured Time |
| :--- | :---: | :--- |
| `npm run typecheck` | **PASS** | `@nexora/shared-types` & `@nexora/desktop` (32.00 s) |
| `npm run test --workspace=@nexora/desktop` | **PASS** | **34 tests passed across 5 Vitest files** including 7 new tests in `tts.test.ts` (30.77 s) |
| `npm run build` | **PASS** | Production `tsc` + Vite bundle build (43.01 s) |

*Note on simulation vs native:* Vitest suites validate TypeScript IPC contracts, simulated `IpcClient` dev fallbacks, Zustand store pause/resume/stop/config/error transitions, `tts-telemetry` handling, SSR render safety (`HudView`, `ChatView`, `SettingsView`), and strict absence of auto-TTS inside `sendMessage`. Actual COM synthesis and speaker output are exercised in Sections 4.3–4.4.

### 4.3 Real Windows OneCore In-Memory Synthesis Benchmarks

Measured on real COM `SpVoice` instances writing fixed `22,050 Hz, 16-bit, Mono PCM` into RAM (`test_real_english_and_tamil_in_memory_synthesis_metrics`):

| Test Case | Voice Used | Synth Time | Audio Duration | Samples | Peak PCM (`i16`) | RMS Level |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **English (`en-US`)** | `Microsoft David` | **586 ms** | 5,708 ms | 125,870 | 31,545 | -19.9 dBFS |
| **Indian English (`en-IN`)** | `Microsoft Heera` | **551 ms** | 6,386 ms | 140,815 | 20,356 | -18.1 dBFS |
| **Pure Tamil (`ta-IN`)** | `Microsoft Valluvar` | **370 ms** | 7,298 ms | 160,929 | 19,769 | -22.7 dBFS |
| **Mixed Tanglish (`Auto->ta-IN`)** | `Microsoft Valluvar` | **330 ms** | 5,218 ms | 115,077 | 16,622 | -23.7 dBFS |
| **Cross-Script Probe (Tamil -> English Voice)** | `Microsoft David` | 390 ms | **0 ms** | **0** | **0** | **-100.0 dBFS (Silent)** |

### 4.4 Real Physical Audio Output Playback Verification (`cpal` WASAPI)

Verified directly against physical hardware output (`Speakers (3- USB PnP Sound Device)`, `output_available = true`):
- **Complete English Utterance (`utt1`):** Auto-selected `Microsoft Heera (en-IN)`, cold COM init + synthesis (`1,949 ms`) + hardware playback (`2,945 ms`) completed cleanly back to `Idle`.
- **Tamil Script Auto-Routing + Live Pause / Resume / Stop (`utt2`):** Tamil text automatically resolved to `Microsoft Valluvar (ta-IN)`, transitioned `Idle` $\rightarrow$ `Speaking` $\rightarrow$ `Paused` (120 ms hold) $\rightarrow$ `Speaking` (resume) $\rightarrow$ mid-utterance **`stop()` completed in `299 ms`** cleanly back to `Idle` with zero crashes or hung audio handles.

### 4.5 Privacy & Security Static Audit

All 5 automated checks in `acceptance_test_phase3_4.py` passed (`passed: true`):
- Zero `.wav`/`.mp3`/`.ogg`/`.flac`/`.aac`/`.m4a` artifacts created in source tree.
- Zero cloud TTS endpoints (`elevenlabs`, OpenAI speech, Google Cloud TTS, Azure Cognitive Speech, Polly) present.
- `Capability::VoiceAudioIo` checked by `check_tts_permissions` on all active TTS IPC commands.
- `tts_speak` audits character counts & resolved language metadata only — never spoken plaintext.
- Zero automatic `speakTts` calls in chat response pipeline (`sendMessage`).

---

## 5. Documented Language & Hardware Limitations

1. **Cross-Script Silence on Non-Tamil Voices:** As demonstrated empirically in Section 4.3, sending Tamil Unicode (`\u0B80..\u0BFF`) to English OneCore voices (`David`, `Mark`, `Zira`, `Ravi`, `Heera`) yields `0` PCM frames (`-100.0 dBFS`). NEXORA mitigates this via automatic Unicode script routing (`TtsLanguage::Auto` selects `Microsoft Valluvar` whenever Tamil characters are present) and explicit error reporting (`Voice '...' produced empty audio`) if a user manually overrides an incompatible voice.
2. **Concatenative OneCore Prosody & Mixed Tanglish:** `Microsoft Valluvar` (`ta-IN`) is a Windows OneCore concatenative/parametric voice rather than a modern large neural transformer TTS model. Pure Tamil sentences synthesize cleanly (~370 ms for ~7.3 s speech), while embedded English words in Tanglish sentences are pronounced with Tamil phonetic approximation.
3. **Cold COM Engine Warm-up:** The first synthesis call after process launch incurs ~1.9 s one-time OneCore voice loading overhead (`1,949 ms` observed on `utt1`), while warm subsequent utterances synthesize in ~330–590 ms (~10–15× faster than real time).

---

## 6. Files Added / Modified in Phase 3.4

- `crates/nexora-voice/Cargo.toml` — Windows COM SAPI & StructuredStorage feature wiring (`windows 0.62`).
- `crates/nexora-voice/src/error.rs` & `lib.rs` — TTS error variants and public re-exports.
- `crates/nexora-voice/src/tts_playback.rs` — Isolated CPAL output sink, `PlaybackControl`, resampling, pause/resume/stop, `zeroize` cleanup, and playback unit tests.
- `crates/nexora-voice/src/tts.rs` — Windows OneCore COM synthesizer (`WindowsOneCoreBackend`), bounded queue `TtsManager`, `TtsLanguage::Auto` script detector, and unit/lifecycle tests.
- `crates/nexora-voice/tests/tts_integration.rs` — Real OneCore voice enumeration, English/Tamil/Tanglish synthesis benchmarks, and real CPAL playback lifecycle tests.
- `crates/nexora-ai/src/resource_manager.rs` — `validate_tts_headroom` / `validate_tts_admission` memory governance + unit tests.
- `apps/desktop/src-tauri/src/commands.rs` & `main.rs` — 8 `tts_*` Tauri IPC commands, `"tts-telemetry"` broadcast forwarding, permission checks, metadata-only audit logs, and graceful `RunEvent::Exit` shutdown.
- `packages/shared-types/src/index.ts`, `apps/desktop/src/services/ipcClient.ts`, `apps/desktop/src/store/useAppStore.ts`, `HudView.tsx`, `ChatView.tsx`, `SettingsView.tsx`, `apps/desktop/src/__tests__/tts.test.ts` — Full UI/store integration (strictly manual Speak controls).
- `scripts/acceptance_test_phase3_4.py`, `scripts/phase3_4_results.json`, `docs/PHASE_3_4_OFFLINE_TTS_REPORT.md` — Verification harness, empirical results, and final report.
