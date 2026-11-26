# NEXORA AI

> **One AI. Complete Digital Intelligence.**  
> *Commercial-grade, offline-first, security-hardened artificial intelligence platform for Windows 11.*

---

## 1. Overview

**NEXORA AI** is an enterprise-ready, modular desktop AI platform engineered to operate securely on Windows 11 (x64). Designed from the ground up to respect hardware limits—specifically optimized for baseline hardware such as the **AMD Ryzen 3 3300U** with **12 GB RAM** and **AMD Radeon Vega Integrated Graphics**—NEXORA AI unifies local edge inference with transparent, user-consented cloud AI routing.

Unlike resource-heavy Electron applications, NEXORA AI combines a high-performance **Rust 2021** native systems core with **Tauri 2.x** and a **React 18 / TypeScript 5.6** Windows 11 Fluent Design interface.

---

## 2. Key Architecture Pillars

- **Zero-Plaintext Security Vault:** Native integration with **Windows Credential Manager (`wincred`)** backed by Windows DPAPI. API tokens never touch config files, databases, or logs in plaintext.
- **Hardware-Bounded Execution:** Thread affinity capped at 3 worker threads on quad-core APUs to ensure the Windows OS and UI remain 100% fluid. Memory pool ceiling strictly enforced (< 1.5 GB total footprint).
- **Tamper-Evident Audit Logging:** Cryptographic SHA-256 hash chaining detects any unauthorized database modification or entry deletion.
- **Envelope-Encrypted Local Storage:** SQLite operating in WAL mode with **AES-256-GCM** field encryption for conversation transcripts and sensitive states.
- **Dual Visual Modes:**
  - **Mode A: Windows 11 Fluent Desktop** — Full-featured dashboard, module cards, hardware meters, and settings.
  - **Mode B: Futuristic HUD** — Floating compact tactical interface with audio/voice visualization and prompt streaming.
- **Micro-Kernel Module System:** Pluggable capabilities (System Intelligence, Digital Memory, Voice, Document Intelligence) governed by a fine-grained capability matrix.

---

## 3. Project Structure

```
NEXORA-AI/
|-- apps/
|   |-- desktop/                      # Tauri 2.x + React + TypeScript Desktop App
|       |-- src/                      # Fluent UI & HUD Components, Zustand Store
|       |-- src-tauri/                # Tauri Rust Shell, IPC Commands, Window Config
|-- crates/
|   |-- nexora-core/                  # Core Lifecycle, Config, Hardware Watchdog, Events
|   |-- nexora-security/              # WinCred Vault, Permissions, Audit Logger, Input Sanitizer
|   |-- nexora-storage/               # SQLite WAL Engine, AES-256-GCM Envelope Encryption
|   |-- nexora-ai/                    # Hybrid AI Orchestrator, Cloud & Sidecar Connectors
|   |-- nexora-modules/               # Module Registry, Lifecycle Controller, Manifests
|   |-- nexora-voice/                 # Audio Capture, RNNoise, VAD, Whisper STT, OneCore TTS, Barge-In & Voice Loop
|   |-- nexora-assistant/             # Unified Intent Classifier, Productivity, Docs & Guarded Windows Ops
|-- services/
|   |-- ai-engine/                    # Python Local Inference Microservice (ONNX / GGUF)
|-- packages/
|   |-- shared-types/                 # Shared TypeScript Type Definitions
|-- tests/
|   |-- unit/                         # Unit Test Suites
|   |-- integration/                  # IPC Boundary & Telemetry Integration Tests
|   |-- security/                     # Credential Leak & Shell Injection Security Tests
|-- docs/                             # Full Architectural & Engineering Specifications
|-- scripts/                          # Automated Verification & Build Scripts
|-- Cargo.toml                        # Multi-Crate Rust Cargo Workspace
|-- package.json                      # NPM Workspace Definition
|-- README.md
```

---

## 4. Documentation Index

- [Architecture Specification](docs/SYSTEM_ARCHITECTURE.md)
- [Technology Stack Matrix](docs/TECH_STACK.md)
- [Database Schema & Cryptography](docs/DATABASE_DESIGN.md)
- [Security Threat Model (STRIDE)](docs/SECURITY_THREAT_MODEL.md)
- [Hardware Compatibility Report (AMD 3300U)](docs/HARDWARE_COMPATIBILITY.md)
- [Module Interface Specification](docs/MODULE_INTERFACE_SPEC.md)
- [Development Guide](docs/DEVELOPMENT_GUIDE.md)
- [Build Guide](docs/BUILD_GUIDE.md)
- [Security Policy](docs/SECURITY_POLICY.md)
- [Architecture Decision Records (ADRs)](docs/ARCHITECTURE_DECISIONS.md)
- [Foundation Phase Final Report](docs/FOUNDATION_PHASE_REPORT.md)
- [Phase 3.5 Barge-In Implementation Report](docs/PHASE_3_5_BARGE_IN_IMPLEMENTATION_REPORT.md)
- [Final Development Report](FINAL_DEVELOPMENT_REPORT.md)

---

## 5. License

Proprietary Commercial Software. Copyright © 2026 NEXORA Engineering Team. All rights reserved.
