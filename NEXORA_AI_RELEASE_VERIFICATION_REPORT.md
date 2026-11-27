# NEXORA AI — Windows Release Verification Report

**Date:** 2026-11-27  
**Platform:** Windows 11 x64 (`AMD Ryzen 3 3300U`, 4 logical CPU threads, 12 GB physical RAM / 10,151 MB OS-visible RAM with integrated Radeon Vega allocation)  
**Baseline Commit:** `4563866` (`master`)

---

## 1. Windows Release Build & Installer Packaging

Rebuilt after applying all runtime, packaging, intent, discovery, and clean-exit fixes:

- **Command:** `cargo tauri build` (from `apps/desktop`, executing `npm run build` -> `tsc && vite build` + optimized Rust release compile + WiX MSI + NSIS setup).
- **Frontend Production Bundle:** `dist/` built in `17.16s` (`dist/index.html` 0.58 kB, `dist/assets/index-CxyGsDWu.css` 39.81 kB, `dist/assets/index-BeD-WOvz.js` 340.96 kB).
- **Rust Release Compilation:** Finished `release` profile in `7m 54s`.
- **Generated Artifacts:**
  - Release Executable: `E:\NEXORA AI\target\release\nexora-desktop.exe` (`22,164,992` bytes)
  - Windows MSI Installer: `E:\NEXORA AI\target\release\bundle\msi\NEXORA AI_0.1.0_x64_en-US.msi` (`34,979,840` bytes / `33.36 MiB`)
  - Windows NSIS Installer: `E:\NEXORA AI\target\release\bundle\nsis\NEXORA AI_0.1.0_x64-setup.exe` (`19,521,579` bytes / `18.62 MiB`)
- **Bundled Sidecar Resources (`tauri.conf.json`):** `services/ai_sidecar/server.py`, `bin/llama-server.exe` + GGML/LLaMA DLLs, and `bin/whisper/whisper-server.exe` + Whisper/SDL2 DLLs. Large model weights (`.gguf` / `.bin`) remain externalized and gitignored.

---

## 2. Genuine Issues Found & Fixed During Release Verification

1. **Windows Sidecar & Bundled Resource Resolution (`local.rs`, `sidecar.rs`, `server.py`, `stt.rs`, `tauri.conf.json`):**
   - Disabled HTTP proxy interference on loopback requests (`.no_proxy()` in `LocalSidecarProvider`).
   - Added SSE line trimming (`strip_prefix("data:")`) and outer loop exit on `[DONE]` in `stream_complete`.
   - Resolved `server.py` and `whisper-server.exe` across dev workspace, `NEXORA_SIDECAR_SCRIPT` / `NEXORA_LLAMA_BIN`, and installed Tauri bundle resource locations (`exe_dir/services/ai_sidecar/...`), added `CREATE_NO_WINDOW` (`0x08000000`) on Windows subprocess spawns (`server.py` and `llama-server.exe`), and configured explicit Python executable lookup.
2. **Model Auto-Discovery & Startup Sync (`model_manager.rs`, `stt_model.rs`, `commands.rs`, `main.rs`):**
   - Extended `ModelManager::new(None)` and `SttModelManager::new(None)` to scan `exe_dir/models`, `%USERPROFILE%\.nexora\models`, and writable `%APPDATA%\nexora\NEXORA AI\data\models` (keeping explicit `Some(dir)` isolated for automated tests), and automatically select `qwen-2.5-1.5b-instruct` if the default catalogue entry is not installed.
   - Wired `start_local_sidecar` / `set_active_model` and `conversation_start` to load active LLM and installed Whisper (`whisper-base-q5_1` preferred) models automatically, plus non-blocking background sidecar warm-start on app launch.
3. **Desktop Window Close & Clean Zero-Orphan Shutdown (`apps/desktop/src-tauri/src/main.rs`):**
   - Testing `CloseMainWindow` / `WM_CLOSE` against the initial installed build timed out with lingering `nexora-desktop.exe` / `server.py` processes due to `#[tokio::main]` conflicting with Tauri's `tauri::async_runtime` and missing explicit `WindowEvent::CloseRequested` exit dispatch.
   - Switched `fn main()` to synchronous `tauri::async_runtime::block_on(...)` initialization, added `WindowEvent::CloseRequested => app_handle.exit(0)`, and bounded shutdown waits in `RunEvent::Exit` / `ExitRequested` while always invoking `SidecarProcessManager::stop()`. Re-verified clean exit (`ExitCode=0`) with zero leftover processes.
4. **Natural-Language Assistant Intent Matching (`crates/nexora-assistant/src/intent.rs`):**
   - Live E2E runs revealed `"search my knowledge for ALPHA_9981"`, `"lock my workstation"`, and `"cancel"` fell through to general LLM chat instead of deterministic local handlers. Added exact intent matches and unit regression tests in `intent.rs`.

---

## 3. Installation, Startup, Persistence & Shutdown Verification

Executed against the rebuilt NSIS installer (`NEXORA AI_0.1.0_x64-setup.exe /S`):

- **Silent Installation:** Exit code `0` to `C:\Users\mdev5\AppData\Local\NEXORA AI\`. Verified `nexora-desktop.exe`, `uninstall.exe`, `services\ai_sidecar\server.py`, `bin\llama-server.exe`, and `bin\whisper\whisper-server.exe` present on disk. (Installation left intact on machine with working `uninstall.exe`.)
- **Neutral-CWD Cold Launch (`C:\Users\mdev5`):** Process stayed alive; automatically created `%APPDATA%\nexora\NEXORA AI\config\config.json` and encrypted SQLite vault `%APPDATA%\nexora\NEXORA AI\data\nexora_vault.db`.
- **Clean Close #1 (`WM_CLOSE` to `NEXORA AI` HWND):** `WM_CLOSE_Sent=True`, `ExitedCleanly=True`, `ExitCode=0`, zero orphan processes.
- **Settings Persistence & Sidecar Recovery Relaunch:** Persisted `"offline_only_mode": true` in `config.json` and relaunched installed `nexora-desktop.exe` with `NEXORA_MODELS_DIR=E:\NEXORA AI\.nexora\models`; verified config persisted across restart (`OfflinePersisted=True`), Python sidecar listened on `127.0.0.1:8080`, `WM_CLOSE` exited cleanly (`ExitCode=0`), and zero `nexora-desktop.exe` / `server.py` / `llama-server.exe` / `whisper-server.exe` processes remained (original `offline_only_mode: false` restored afterward).

---

## 4. Real Local AI Inference Verification

Verified live end-to-end against `E:\NEXORA AI\.nexora\models\qwen2.5-1.5b-instruct-q4_k_m.gguf` (`1,117,320,736` bytes, `n_threads=3`, `n_ctx=2048`):

- **Sidecar & GGUF Load Timing:** `SidecarProcessManager::start()` + `load_model("qwen-2.5-1.5b-instruct")` loaded cleanly via `server.py` -> `llama-server.exe` in `24,424 ms` (and `16,257 ms` under direct warm sidecar load). Sidecar reported `estimated_ram_mb=1575` (`job_object_assigned=true`, runtime watchdog ceiling `2200.0 MB`).
- **Real Streamed Completion:** Prompt `"Reply in one short sentence: what is the capital of France?"` routed to `local_sidecar` (`is_local=true`), completed in `6,376 ms` (`2,741 ms` in previous clean warm run), emitted `7` SSE streamed chunks (`tokens_in=48`, `tokens_out=7`): `"The capital of France is Paris."`.
- **Strict `LOCAL_ONLY` Enforcement:** Stopping the local sidecar while `RoutingMode::LocalOnly` & `offline_only_mode=true` (even with `is_internet_available=true`) rejected routing with `LocalWorkerOffline("Routing mode is strictly LOCAL_ONLY, but the local model is not loaded or offline. Cloud fallback is prohibited by policy.")` — zero cloud requests made.
- **Resource Governance Under Low Free RAM:** In the active dev session where host apps left `2,279–2,410 MB` physical free RAM out of `10,151 MB` usable RAM, `ResourceManager::validate_admission(1650)` properly enforced the mandatory `1,500 MB` Windows stability buffer (`1650 + 1500 = 3150 > 2410`).

---

## 5. Real Offline Voice Conversation Pipeline Verification

Verified live against system audio hardware, `whisper-server.exe` + `ggml-base-q5_1.bin` (`59,707,625` bytes), `AssistantCoordinator` (Qwen 2.5 1.5B), and Windows OneCore TTS:

- **Audio Capture Hardware:** Enumerated `3` real Windows input devices (`Microphone (3- USB PnP Sound Device)` default, `Microphone Array (Realtek(R) Audio)`, `CABLE Output (VB-Audio Virtual Cable)`). Verified live `start_capture` (`SpeechDetected`, RNNoise active), `stop_capture` (`Idle`), and clean mic restart.
- **Windows OneCore Voices:** Enumerated `6` installed voices — `5` English (`Microsoft Heera(en-IN)`, `Microsoft Ravi(en-IN)`, `Microsoft David(en-US)`, `Microsoft Mark(en-US)`, `Microsoft Zira(en-US)`) and `1` Tamil (`Microsoft Valluvar(ta-IN)`).
- **STT Model Load:** `whisper-base-q5_1` loaded in `5,381 ms` (`SttState::Ready`) with `ResourceManager` admission check passing prior to concurrent Qwen load (`validate_stt_admission` properly rejected concurrent load only when Qwen + host apps reduced free RAM to `631 MB < 1685 MB`).
- **End-to-End Conversational Turns & Recovery:**
  - **English Turn 1:** `"What is 2 plus 2?"` -> Whisper transcribed `'What is 2 plus 2?'` -> Qwen replied `'2 plus 2 equals 4.'` -> OneCore spoke reply -> resumed `ConversationState::Listening` (`27,611 ms` end-to-end).
  - **Repeated Turn 2:** `"Check System Status"` -> Whisper transcribed `'Check System Status'` -> executed Windows telemetry -> resumed `Listening` (`voice_turn_count=2`).
  - **Multilingual / Tamil & Tanglish:** Auto mode transcribed `"Hello, please open Notepad or tell me Hello in Tamil."` (`language=english`). Real Tamil voice (`Microsoft Valluvar(ta-IN)`) synthesized `"வணக்கம் நண்பா"`, and Whisper Base in Tamil mode transcribed `'வணக்கம் நன்றுவா'` (phonetic match on first word, minor syllable drift on second word). Tamil OneCore TTS queued cleanly via `Microsoft Valluvar (ta-IN)`.
  - **Mid-TTS Barge-In:** While `ConversationState::Speaking`, interruption speech cancelled active TTS playback with `cancel_latency=7 ms`, transcribed `'What is 5 plus 5?'`, generated `'5 plus 5 equals 10.'`, and resumed `Listening`.
  - **Error Recovery & Stop/Restart:** Offline AI turn error recovered cleanly back to `ConversationState::Listening`; `stop_conversation -> Idle -> start_conversation -> Listening -> stop_conversation` verified cleanly.
  - **Subsystem Shutdown Sequence:** `cm.shutdown` (`2 ms`), `vm.stop_capture` (`0 ms`), `sm.shutdown` (`43 ms`), `tm.shutdown` (`0 ms`), `sc.stop` (`0 ms`), total `133 ms`.

---

## 6. Real Windows Operations, Productivity & Security Verification

- **Master Volume Control (Windows Core Audio COM):** Read original volume `50% (muted=false)`, set volume to `45%`, and restored original `50% (muted=false)`.
- **Live System Telemetry:** `system_status` returned live Windows CPU, RAM, C:\ drive free space, volume state, and uptime.
- **Curated App Launch:** `"open notepad"` resolved allowlisted `notepad.exe`, spawned `notepad` (`running_count_before_cleanup=1` verified), then terminated cleanly.
- **Approved Folder Boundary & Qwen Document Summarization:** Rejected unapproved `C:\Windows\System32\drivers\etc\hosts` (`SecurityViolation`), searched approved temp docs (`qwen_notes.md`), and summarized `qwen_notes.md` via live Qwen 2.5 1.5B.
- **Encrypted Tasks, Encrypted Memories & Knowledge Search:** Created task (`count=1`), stored `"remember that deployment token marker is NEXORA_SECRET_ALPHA_9981"`, verified raw SQLite vault bytes contained zero plaintext secret leak (`raw_db_plaintext_leak=false`), and recalled via `"search my knowledge for ALPHA_9981"` (`4 hits`).
- **Sensitive Action Confirmation Gate:** `"lock my workstation"` queued `PendingConfirmation` (`conf-...`) without locking Windows, and `"cancel"` resolved it cleanly (`Cancelled: Lock Windows 11 workstation session`, `remaining_pending=0`).

---

## 7. Automated Test & Static Analysis Results (After Final Code Edits)

- `cargo fmt --all` — **passed**
- `cargo clippy --workspace --all-targets --offline -- -D warnings` — **passed** (`0` warnings)
- `cargo test --workspace --offline -- --test-threads=1` — **106 passed, 0 failed, 0 ignored**:
  - `nexora-ai`: 1 unit + 18 integration tests passed
  - `nexora-assistant`: 4 unit tests passed (including new intent regression checks)
  - `nexora-core`: 4 integration tests passed
  - `nexora-modules`: 1 integration test passed
  - `nexora-security`: 5 integration tests passed
  - `nexora-storage`: 4 integration tests passed
  - `nexora-tests`: 2 credential/security + 1 IPC boundary tests passed
  - `nexora-voice`: 58 unit + 2 barge-in + 1 hardware lifecycle + 2 STT integration + 3 TTS integration tests passed
- `npm run typecheck` (`@nexora/desktop` & `@nexora/shared-types`) — **passed**
- `npm run test --workspace=@nexora/desktop` — **7 test files, 43 tests passed**

---

## 8. Known Limitations

1. **Concurrent LLM + STT RAM Headroom on 12 GB APU Systems:** With 2 GB carved out for Radeon Vega iGPU (`10,151 MB` OS-visible RAM), enforcing the mandatory `1,500 MB` OS safety buffer means loading Qwen 2.5 1.5B (`~1,575–1,650 MB`) alongside Whisper Base (`185 MB`) requires `~3.3+ GB` free physical RAM prior to startup; heavy background browsers/IDEs can trigger intended `ResourceConstraint` protection.
2. **Offline Tamil Speech Accuracy:** `ggml-base-q5_1.bin` provides working Tamil speech recognition (`ta`), with phonetic drift on colloquial/uncommon words (`நண்பா` -> `நன்றுவா`). Higher-accuracy `whisper-small-q5_1` (`480 MB`) requires raising the memory ceiling above `2048 MB` if paired concurrently with Qwen 2.5 1.5B.
3. **Externalized Models & Unsigned Installers:** Model weights are intentionally excluded from Git and the installers; users place `.gguf`/`.bin` models in `%USERPROFILE%\.nexora\models` or download via Model Manager. Windows SmartScreen warnings may appear on the unsigned local release build without an Authenticode code-signing certificate.
