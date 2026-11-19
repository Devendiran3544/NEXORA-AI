# NEXORA AI — Architecture Decision Records (ADRs)

**Document ID:** REC-ADR-001  
**Status:** APPROVED  
**Context:** Foundation Phase Master Engineering Decisions  

---

## ADR-001: Selection of Tauri 2.x Over Electron for Windows Desktop Shell

### Context
NEXORA AI is targeted at consumer Windows 11 hardware, starting with an AMD Ryzen 3 3300U APU with 12 GB RAM (9.91 GB usable). Electron ships a complete Chromium runtime and Node.js daemon with every installation, idling at 160MB - 280MB RAM.

### Decision
Adopt **Tauri 2.x** with native Rust backend and Windows WebView2 frontend.

### Consequences
- **Positive:** Idle RAM consumption drops to 35MB - 55MB (saving >200MB system memory). Native Rust enables zero-cost FFI to Windows Win32 APIs (WinCred, DPAPI). Binary distribution size is ~15MB compared to >120MB for Electron.
- **Negative:** Requires Rust compiler toolchain on developer workstations.

---

## ADR-002: Cargo Multi-Crate Workspace Topology

### Context
A commercial platform requires strong architectural boundaries between the lifecycle engine, cryptographic security vault, storage engine, AI router, and module registry.

### Decision
Structure the Rust codebase as an explicit multi-crate workspace:
- `crates/nexora-core`
- `crates/nexora-security`
- `crates/nexora-storage`
- `crates/nexora-ai`
- `crates/nexora-modules`

### Consequences
- **Positive:** Compile-time encapsulation prevents unauthorized cross-layer calls (e.g. storage cannot bypass security checks; modules cannot access core internals). Unit tests can be executed independently.
- **Negative:** Requires managing crate dependency graphs and shared workspace versions.

---

## ADR-003: Windows Credential Manager (`wincred`) for Secret Storage

### Context
Third-party AI applications frequently store cloud API tokens (OpenAI, Anthropic) in plaintext JSON files or unencrypted SQLite rows, exposing users to credential theft.

### Decision
Directly integrate with the **Windows Credential Manager (`wincred.h`)** using the Win32 API (`CredWriteW`, `CredReadW`, `CredDeleteW`).

### Consequences
- **Positive:** Hardware/OS-backed protection via Windows DPAPI and LSA. Keys are associated with the user's Windows security context. Zero plaintext tokens on disk. In-memory tokens are protected with `zeroize`.
- **Negative:** Platform-specific implementation required for Windows.

---

## ADR-004: SQLite with WAL Mode & AES-256-GCM Envelope Encryption

### Context
Conversations and knowledge graphs contain sensitive user data that must persist locally with low overhead and full ACID transactional integrity.

### Decision
Use embedded **SQLite 3.46+** operating in Write-Ahead Logging (`WAL`) mode with application-level **AES-256-GCM envelope encryption** on sensitive message content.

### Consequences
- **Positive:** WAL mode allows non-blocking concurrent readers during writes. Encryption guarantees zero readable text in database hex dumps. Tamper-evident SHA-256 hash chaining detects manual record manipulation.
- **Negative:** Slight CPU overhead during encryption/decryption of messages.

---

## ADR-005: Out-of-Process Sidecar Architecture for Edge AI

### Context
Running local quantized models (GGUF via llama.cpp or ONNX via DirectML) directly inside the native Tauri UI process risks process crashes, unrecoverable memory leaks, or UI freezing during heavy inference loops.

### Decision
Isolate local inference into an independent child microservice process (`services/ai-engine`), communicating with the native core over local IPC (`127.0.0.1:8080`).

### Consequences
- **Positive:** A crash in the AI inference engine does not crash the desktop UI. The native watchdog can dynamically terminate or suspend the sidecar process after 5 minutes of inactivity to reclaim RAM.
- **Negative:** Small IPC serialization latency (1-2 ms) between core and sidecar.

---

## ADR-006: Hardware Throttling Baseline for AMD Ryzen 3 3300U & Vega Graphics

### Context
The baseline workstation features a 4-core / 4-thread processor (AMD Ryzen 3 3300U) with shared Vega graphics. If all 4 cores run at 100% capacity during local inference, Windows 11 UI, mouse movement, and audio streaming will stutter.

### Decision
Enforce a hard ceiling of **3 worker threads (`max_threads = 3`)** for all inference jobs, permanently reserving Core 0 for the Windows OS scheduler and Tauri WebView2 event loop. Enforce an upper bound memory pool of **1.5 GB**.

### Consequences
- **Positive:** The operating system remains responsive even during sustained token generation.
- **Negative:** Slightly reduced peak inference tokens/sec compared to unconstrained 4-thread execution.
