# NEXORA AI — Host Environment Analysis & Prerequisite Audit

**Document ID:** DOC-ENV-001  
**Target Hardware:** AMD Ryzen 3 3300U | 12 GB Physical RAM | AMD Radeon Vega Integrated Graphics  
**Target Platform:** Windows 11 x64 (Build 26200.0)  
**Execution Context:** Commercial Foundation Phase  
**Audit Date:** November 2026  

---

## 1. Executive Summary

An exhaustive environment audit was conducted on the development workstation to determine readiness for building the **NEXORA AI** commercial-grade desktop platform. The platform architecture requires a modern multi-tiered stack:
- **Desktop Runtime:** Tauri 2.x (Rust Backend + WebView2)
- **Frontend Layer:** React 18 / 19, TypeScript 5.x, Vite
- **AI Microservices Layer:** Python 3.12 (ONNX Runtime, llama.cpp-python bindings)
- **Persistence Layer:** SQLite with SQLCipher encryption extensions

The audit confirms core C++ compiler infrastructure (Visual Studio 2022 Community VC Build Tools) and Windows 10/11 SDKs are present. Python 3.12 and Node.js v24 are installed. The primary missing dependency is the **Rust toolchain (`rustc`, `cargo`, `rustup`)**, which must be provisioned before building Tauri core and the Rust workspace crates.

---

## 2. Hardware Architecture & Telemetry

| Parameter | Observed Value | Specification Compliance / Analysis |
| :--- | :--- | :--- |
| **Processor (CPU)** | AMD Ryzen 3 3300U Mobile APU (4 Logical Cores, AuthenticAMD Family 23 Model 24 Stepping 1) | Meets minimum 4-core specification. Baseline AVX2 and FMA3 instruction set extensions available for accelerated ONNX Runtime CPU execution. |
| **Total Physical RAM** | 12.00 GB Installed (9.91 GB Reported Usable) | Expected behavior: ~2.09 GB is reserved as dedicated VRAM aperture for the integrated AMD Radeon Vega GPU. |
| **Available RAM** | 1.13 GB Free (At scan time) | **CRITICAL CONSTRAINT:** System is under high memory pressure. The application architecture MUST enforce strictly budgeted memory pools (lazy module loading, small-parameter quantized models, memory-mapped I/O, aggressive cache pruning). |
| **Integrated GPU** | AMD Radeon Vega Mobile Graphics (DirectX 12, Vulkan 1.2, OpenCL 2.0 compatible) | No discrete NVIDIA CUDA cores. Model inference must support OpenVINO / DirectML or CPU Q4_K_M quantized GGUF inference via llama.cpp. |
| **Operating System** | Microsoft Windows 11 (NT 10.0.26200.0, 64-bit) | Full modern Win32 / WinRT API support, Windows Credential Manager (`wincred`), DPAPI, and AppContainer sandboxing available. |
| **Storage - C: Drive** | 18.51 GB Free / 212.26 GB Used (230.77 GB Total) | Adequate for OS and toolchains, but large language model weights must NOT be placed on C: drive by default. |
| **Storage - E: Drive** | 77.50 GB Free / 316.82 GB Used (394.32 GB Total) | Primary workspace location. Recommended location for model storage, cache, and workspace builds. |
| **Storage - D: Drive** | 60.46 GB Free / 275.47 GB Used (335.93 GB Total) | Secondary storage. |

---

## 3. Toolchain & Development Dependency Matrix

| Component | Status | Detected Version | Path / Location | Action Required |
| :--- | :--- | :--- | :--- | :--- |
| **Node.js** | **INSTALLED** | `v24.11.1` | `C:\Program Files\nodejs\node.exe` | None. Compatible with modern Vite and React toolchains. |
| **Package Manager (npm)**| **INSTALLED** | `11.6.2` | `C:\Program Files\nodejs\npm` | Verified. Primary package manager for frontend dependencies. |
| **Git** | **INSTALLED** | `2.52.0.windows.1`| `C:\Program Files\Git\cmd\git.exe` | Verified. Initialized repository with `.gitignore`. |
| **Python** | **INSTALLED** | `3.12.0` | `C:\Users\mdev5\AppData\Local\Programs\Python\Python312\python.exe` | Available. Needs path integration / virtual environment creation for AI microservices. |
| **C++ Build Tools (MSVC)**| **INSTALLED** | Visual Studio 2022 Community (VC Tools) | `C:\Program Files\Microsoft Visual Studio\2022\Community\VC` | Complete. Ready for native Rust compilation and C-binding compilation. |
| **Windows Kits / SDK** | **INSTALLED** | Windows 10/11 SDK | `C:\Program Files (x86)\Windows Kits\10` | Verified. Supplies headers and link libraries for Win32 API calls (`wincred.h`, DPAPI, etc.). |
| **Edge WebView2 Runtime** | **INSTALLED** | `158.0.4370.26` | `C:\Program Files (x86)\Microsoft\EdgeWebView\Application` | Verified. Pre-requisite for Tauri 2.x Windows rendering. |
| **Rust Toolchain (`rustc`)**| **MISSING** | None | N/A | **MUST BE INSTALLED.** Requires `rustup` with `stable-x86_64-pc-windows-msvc` toolchain. |
| **Cargo Package Manager** | **MISSING** | None | N/A | Installed alongside `rustup`. |
| **pnpm** | **OPTIONAL** | None | N/A | npm is available and functional; pnpm can be installed via npm if required. |

---

## 4. Hardware Optimization Strategy for NEXORA AI

Given the AMD Ryzen 3 3300U quad-core APU with 9.91 GB usable RAM and integrated Vega graphics:

1. **AI Model Selection & Footprint:**
   - **Mandatory Default:** No mandatory multi-gigabyte local model download upon installation.
   - **Local Inference Profile:** Optional quantized local SLM (e.g., SmolLM2-1.7B-Instruct or Qwen2.5-1.5B-Instruct in 4-bit `q4_k_m` GGUF format, consuming < 1.2 GB RAM).
   - **Offload Acceleration:** Leverage DirectML or OpenVINO execution providers for ONNX, and CPU multi-threading (capped at 3 threads to prevent system lockups).
   - **Cloud Hybrid Fallback:** Transparent routing to external cloud LLM providers (Anthropic, OpenAI, Gemini) when complex reasoning is demanded.

2. **Memory Governance:**
   - Enforce an upper bound ceiling of 350 MB RAM for the core Tauri + React UI process in idle state.
   - AI service processes (Python / local inference engines) must run as demand-spawned child processes with idle timeouts (unload after 5 minutes of inactivity).
   - Use memory-mapped files (`mmap`) for vector index lookups and SQLite database access.

3. **Disk Storage Isolation:**
   - SQLite databases, audit logs, and configuration state stored in user AppData (`%APPDATA%\NEXORA AI`).
   - Large model storage path configurable by the user, defaulting to the drive with highest free space (E:\).

---

## 5. Prerequisite Remediation Plan

To advance to the compile and build phase of Foundation Phase (Tasks 4–6):
1. Complete Task 2 Architecture Specifications.
2. Complete Task 3 Project Structure.
3. Install Rust toolchain (`rustup-init.exe` targeting `stable-x86_64-pc-windows-msvc`) with explicit user-approved execution.
4. Verify `cargo check` and `npm build` capabilities.
