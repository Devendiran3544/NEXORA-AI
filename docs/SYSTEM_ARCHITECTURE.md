# NEXORA AI — System Architecture Specification

**Document ID:** ARCH-CORE-001  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** APPROVED FOR IMPLEMENTATION  
**Target Platform:** Windows 11 (x64)  
**Security Classification:** Proprietary Commercial Architecture  

---

## 1. Architectural Vision & Principles

NEXORA AI is engineered as an offline-first, security-hardened, commercial desktop artificial intelligence platform. Unlike standard browser wrappers or high-overhead Electron wrappers, NEXORA AI leverages **Tauri 2.x** with a high-performance **Rust** systems core and a native **Windows 11 Fluent UI** React frontend. 

The architecture is built upon six foundational principles:

1. **Zero-Trust Local IPC Boundary:** No frontend component possesses direct OS or filesystem handles; every action passes through strongly typed, validated, and permission-checked Tauri IPC commands.
2. **Offline-First Resilience:** Core application utilities, local knowledge graphs, configuration, and security engines operate autonomously without internet connectivity.
3. **Hybrid AI Orchestration:** Transparent, policy-driven switching between lightweight local edge models (quantized for low-resource AMD APUs) and high-parameter cloud models with verifiable telemetry.
4. **Defense-in-Depth Cryptographic Vault:** Absolute prohibition of plaintext credential storage. Hardware-bound key derivation, Windows Credential Manager integration, and authenticated AES-256 database encryption.
5. **Strict Resource Isolation & Bounded Memory:** Tailored specifically for consumer-tier hardware (e.g., AMD Ryzen 3 3300U with 12 GB RAM / 9.91 GB usable RAM), enforcing lazy module loading, thread throttling, and sub-process lifecycle termination.
6. **Extensible Modular Kernel:** Modules (Voice, Memory, Document Intelligence, Automation) run as sandboxed plugins governed by explicit capability manifests.

---

## 2. High-Level Multi-Tier Architecture

```
+-----------------------------------------------------------------------------------+
|                           PRESENTATION TIER (WebView2)                            |
|                                                                                   |
|  +---------------------------+  +----------------------------+  +--------------+  |
|  | Fluent Desktop Dashboard  |  | Floating Futuristic HUD    |  | Module Views |  |
|  +---------------------------+  +----------------------------+  +--------------+  |
|  +-----------------------------------------------------------------------------+  |
|  | State Management (Zustand) & Design System (Fluent UI / Tailwind / Lucide)  |  |
|  +-----------------------------------------------------------------------------+  |
|  +-----------------------------------------------------------------------------+  |
|  | Typed IPC Client Adapter (Generated TypeScript Contracts & Zod Validation)  |  |
+--+-----------------------------------------------------------------------------+--+
                                        |  (JSON-RPC over Tauri IPC Protocol)
                                        v
+-----------------------------------------------------------------------------------+
|                        NATIVE SYSTEMS CORE (Tauri 2.x / Rust)                     |
|                                                                                   |
|  +-----------------------------------------------------------------------------+  |
|  |                    SECURE IPC DISPATCHER & AUDIT GATEWAY                    |  |
|  |     [Permission Filter]  [Payload Deserialization]  [Rate Limiter]           |  |
|  +-----------------------------------------------------------------------------+  |
|                                                                                   |
|  +---------------------+  +----------------------+  +--------------------------+  |
|  |   nexora-core       |  |   nexora-security    |  |   nexora-ai              |  |
|  | - Lifecycle Manager |  | - WinCred Vault      |  | - Hybrid Provider Router |  |
|  | - Event Bus         |  | - DPAPI Key Deriv.   |  | - Token Budget Manager   |  |
|  | - Config Store      |  | - Audit Log Engine   |  | - Cloud Connectors       |  |
|  | - Health Watchdog   |  | - Permission Guard   |  | - Local Sidecar Client   |  |
|  +---------------------+  +----------------------+  +--------------------------+  |
|                                                                                   |
|  +-----------------------------------------+  +--------------------------------+  |
|  |            nexora-storage               |  |         nexora-modules         |  |
|  | - SQLite / SQLCipher Connection Pool    |  | - Module Registry & Manifests  |  |
|  | - Zero-Plaintext Storage Engine         |  | - Capability Sandbox Guard     |  |
|  | - Schema Migrations & WAL Management    |  | - Dynamic Lifecycle Hooks     |  |
|  +-----------------------------------------+  +--------------------------------+  |
+-----------------------------------------------------------------------------------+
       |                                                 |
       v (Named Pipes / IPC)                             v (OS Win32 APIs)
+------------------------------------+   +------------------------------------------+
|      AI SIDECAR SERVICE (Python)   |   |       WINDOWS PLATFORM INTEGRATION       |
|  - ONNX Runtime (CPU / DirectML)   |   |  - Windows Credential Manager            |
|  - llama.cpp-python (GGUF Quant.)  |   |  - CryptProtectData (DPAPI)              |
|  - Zero-Network Isolated Process   |   |  - Registry, Notifications, WebView2     |
+------------------------------------+   +------------------------------------------+
```

---

## 3. Core Subsystem Responsibilities

### 3.1 NEXORA CORE (`crates/nexora-core`)
- **Lifecycle Engine:** Orchestrates application bootstrapping, graceful shutdown sequences, crash telemetry handling, and clean database unmounts.
- **Unified Event Bus:** Asynchronous broadcast channel facilitating decoupled, pub-sub style communication between internal subsystems and the frontend.
- **Configuration Management:** Strongly typed hierarchical configuration backed by atomic file writes with fallback to safe defaults.
- **Diagnostic Watchdog:** Monitors system telemetry (RAM consumption, CPU load, IPC latency) to dynamically throttle compute-heavy tasks.

### 3.2 NEXORA SECURITY (`crates/nexora-security`)
- **Credential Protection:** Direct abstraction over the Windows Credential Manager (`wincred`) for cloud provider API tokens (OpenAI, Anthropic, Gemini). No credentials ever hit the filesystem in plaintext.
- **Storage Encryption:** Uses Windows Data Protection API (DPAPI) to derive master keys for local database encryption keys.
- **Permission Guard:** Fine-grained capability matrix (e.g., `FS_READ`, `FS_WRITE`, `NETWORK_EGRESS`, `DESKTOP_AUTOMATION`). Modules must declare required permissions; the core prompts user authorization for high-risk capabilities.
- **Audit Logging:** Append-only, hash-chained tamper-evident local audit log recording all security-critical operations, authentication attempts, and external network transmissions.

### 3.3 NEXORA AI ORCHESTRATION (`crates/nexora-ai`)
- **Provider Abstraction:** Implements a unified trait `LlmProvider` supporting both streaming and unary inference across local and cloud backends.
- **Intelligent Request Router:** Evaluates prompt complexity, token estimates, offline status, and hardware load to route queries:
  - Simple commands / system management -> Local Fast SLM (SmolLM2-1.7B / Qwen2.5-1.5B).
  - High-complexity reasoning / synthesis -> Cloud LLM (if network available and user approved).
- **Token Budgeter & Rate Limiter:** Protects against excessive billing and local compute starvation.
- **Circuit Breaker:** Implements exponential backoff and automatic degradation upon API network timeouts or local worker crashes.

### 3.4 NEXORA STORAGE (`crates/nexora-storage`)
- **Persistence Engine:** Embedded SQLite database operating in Write-Ahead Logging (WAL) mode for high concurrency.
- **Security:** Integrated SQLCipher / application-layer encrypted fields for sensitive conversation transcripts, user embeddings, and system secrets.
- **Connection Management:** Managed connection pooling with connection leasing timeouts to prevent lock contention.
- **Automatic Migration:** Version-controlled database migration scripts executed deterministically during startup.

### 3.5 NEXORA MODULE SYSTEM (`crates/nexora-modules`)
- **Plugin Architecture:** Modules exist as discrete logical units adhering to the `NexoraModule` lifecycle contract:
  - `initialize(&mut self, ctx: ModuleContext) -> Result<()>`
  - `start(&mut self) -> Result<()>`
  - `stop(&mut self) -> Result<()>`
  - `manifest(&self) -> ModuleManifest`
- **Error Boundary:** Panics or errors within a module are trapped; a crashed module is quarantined without terminating the application kernel.

---

## 4. Architectural Trade-offs & Design Decisions

| Decision Topic | Selected Option | Alternative Considered | Justification for Selection |
| :--- | :--- | :--- | :--- |
| **Desktop Framework** | **Tauri 2.x** | Electron | Electron bundles an entire Chromium binary and Node.js runtime, idling at 150-250 MB RAM. Tauri relies on the existing Windows WebView2 runtime, idling at 30-60 MB RAM. On a 12 GB RAM APU laptop, this 200 MB delta is critical. |
| **Workspace Topology** | **Cargo Multi-Crate Workspace** | Single Monolithic Rust Crate | A multi-crate workspace (`nexora-core`, `nexora-security`, `nexora-ai`, `nexora-storage`, `nexora-modules`) enforces compile-time boundary encapsulation, speeds up incremental builds, and allows targeted unit testing. |
| **Credential Storage** | **Windows Credential Manager (`wincred`)** | Custom Encrypted File / Keyring crate | WinCred is native to Windows 11, integrated with user logon credentials, protected by Windows DPAPI/LSA, and does not require third-party background daemons. |
| **Local AI Execution** | **External Sidecar Process with On-Demand Lifecycle** | In-Process C++ FFI Linked to Rust | Linking heavy C++ libraries (llama.cpp or ONNX) directly into the Tauri process risks unrecoverable memory leaks and process-terminating segfaults. Running a sidecar isolates crashes and allows dynamic process termination to reclaim RAM. |
| **Database Engine** | **SQLite (WAL mode + Encryption)** | RocksDB / DuckDB | SQLite is zero-maintenance, ACID-compliant, lightweight (< 1 MB code footprint), thoroughly proven, and natively supports full-text search (FTS5) and vector extensions. |

---

## 5. Security Architecture & Boundary Isolation

```
[ Frontend: React / TypeScript ]
               |
====== TRUST BOUNDARY 1: Web Security Context ======
               | (Only Tauri IPC `invoke` calls allowed)
[ Tauri IPC Handler: Deserialization & Schema Validation ]
               |
====== TRUST BOUNDARY 2: Capability & Permission Guard ======
               | (Verify Module ID, Action Permissions, Audit Log)
[ Internal Subsystems: Storage, AI Router, Security Vault ]
               |
====== TRUST BOUNDARY 3: OS / Network Boundary ======
  +------------+------------+------------+
  |            |            |            |
WinCred       DPAPI     Local Sidecar   Cloud TLS
(OS Vault)   (Storage)  (Job Sandbox)   (Pinned HTTPS)
```

1. **Frontend Isolation:** The WebView2 context has `webSecurity: true`, disabled Node.js integration, and a strict Content Security Policy (CSP).
2. **IPC Deserialization Guard:** All IPC inputs are deserialized into strictly typed Rust structs. Any schema mismatch or malformed parameter immediately rejects with a structured error before reaching business logic.
3. **Execution Guardrails:** Shell execution of arbitrary strings is prohibited by compile-time architecture. Only pre-registered, immutable command structures with whitelisted arguments can be executed.
