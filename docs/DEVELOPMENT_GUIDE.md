# NEXORA AI — Software Development & Contribution Guide

**Document ID:** GUIDE-DEV-001  
**Revision:** 1.0.0 (Foundation Phase)  
**Target Platform:** Windows 11 (x64)  

---

## 1. Prerequisites Checklist

Ensure your Windows 11 workstation satisfies the verified baseline requirements:

| Toolchain | Recommended Version | Verification Command |
| :--- | :--- | :--- |
| **Operating System** | Windows 11 (x64, Build 22000+) | `[System.Environment]::OSVersion` |
| **Node.js** | `>= 20.x` (Detected: `v24.11.1`) | `node -v` |
| **npm** | `>= 10.x` (Detected: `11.6.2`) | `npm -v` |
| **Python** | `>= 3.11.x` (Detected: `3.12.0`) | `python --version` |
| **Rust Toolchain** | Stable MSVC (`1.80+`) | `rustc --version` & `cargo --version` |
| **C++ Build Tools** | Visual Studio 2022 C++ Tools | Via VS Installer |
| **Edge WebView2** | Evergreen Runtime (`120+`) | Pre-installed on Windows 11 |

---

## 2. Workspace Initialization

Run the automated environment check script:
```powershell
pwsh -ExecutionPolicy Bypass -File .\scripts\verify_env.ps1
```

### 2.1 Installing Dependencies
Frontend workspace dependencies:
```powershell
npm install
```

Build the shared TypeScript contracts:
```powershell
npm run build --workspace=@nexora/shared-types
```

---

## 3. Local Development Workflows

### 3.1 Frontend Web Development (Hot Module Replacement)
To run the React + TypeScript frontend with instant HMR:
```powershell
npm run dev --workspace=@nexora/desktop
```
This serves the application interface at `http://localhost:1420`. The built-in mock IPC adapter responds deterministically to telemetry queries, allowing rapid UI/UX iteration without launching the Rust compiler.

### 3.2 Full Desktop Application (Tauri 2.x Shell)
To run the full native desktop binary with WebView2 and native Rust core:
```powershell
npm run tauri dev --workspace=@nexora/desktop
```

### 3.3 Running the Local AI Microservice
In a separate terminal, launch the Python inference sidecar:
```powershell
& 'C:\Users\mdev5\AppData\Local\Programs\Python\Python312\python.exe' services/ai-engine/main.py
```
The sidecar binds to `http://127.0.0.1:8080` with thread limits enforced.

---

## 4. Testing & Verification Procedures

### 4.1 Rust Unit & Integration Tests
Execute all unit tests across all 5 workspace crates plus integration and security suites:
```powershell
cargo test --workspace
```

### 4.2 Frontend Unit Tests
Execute Vitest test suite for Zustand store and IPC contracts:
```powershell
npm run test --workspace=@nexora/desktop
```

### 4.3 Static Type Checking
Verify strict TypeScript contracts across all packages:
```powershell
npm run typecheck --workspaces
```

---

## 5. Coding Standards & Mandatory Rules

1. **No Plaintext Secrets:** Never write API keys, passwords, or tokens to configuration files, database tables, or stdout. All secrets must route to `CredentialVault` (Windows Credential Manager).
2. **Input Validation First:** Any IPC handler accepting strings must call `InputValidator::validate_prompt()` or `InputValidator::validate_identifier()`.
3. **No Shell Invocations:** Direct execution of `cmd.exe` or `powershell.exe` from Rust code is strictly forbidden.
4. **Hardware Throttling:** On consumer APUs (AMD 3300U), thread pools for compute-heavy tasks must never exceed `logical_processors - 1`.
