# NEXORA AI — Production Build & Release Guide

**Document ID:** GUIDE-BLD-002  
**Revision:** 1.0.0 (Foundation Phase)  
**Target:** Windows 11 x64 Production Binaries (`.exe` / `.msi`)  

---

## 1. Release Build Prerequisites

Before triggering a production build:
1. Verify Visual Studio 2022 Community MSVC C++ Build Tools and Windows 10/11 SDK are present.
2. Ensure WebView2 SDK and Runtime are available.
3. Ensure Git working directory is clean.
4. Run all automated tests: `cargo test --workspace` and `npm test --workspaces`.

---

## 2. Release Optimization Profile

In `Cargo.toml`, the release profile is optimized for compact binary size and fast execution on AMD Zen+ APUs:

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
panic = "abort"
strip = true
```

Benefits:
- **Binary Footprint:** Strips debug symbols and unneeded metadata, reducing binary size from ~70MB to < 18MB.
- **Link-Time Optimization (LTO):** Eliminates dead code paths across crates.
- **Panic Strategy:** `panic = "abort"` reduces binary size and prevents partial state unwinding vulnerabilities.

---

## 3. Production Build Execution

Execute the full production pipeline:

### Step 1: Compile Shared TypeScript Interfaces
```powershell
npm run build --workspace=@nexora/shared-types
```

### Step 2: Compile Production Frontend Assets
```powershell
npm run build --workspace=@nexora/desktop
```
This generates the optimized, tree-shaken static assets inside `apps/desktop/dist/`.

### Step 3: Compile Native Windows Binary & Tauri Package
```powershell
npm run tauri build --workspace=@nexora/desktop
```

---

## 4. Build Output Artifacts

Upon build completion, production deliverables are located at:
- **Executable Binary:** `apps/desktop/src-tauri/target/release/nexora-desktop.exe`
- **Windows MSI Installer:** `apps/desktop/src-tauri/target/release/bundle/msi/NEXORA AI_0.1.0_x64_en-US.msi`
- **Windows Setup NSIS Bundle:** `apps/desktop/src-tauri/target/release/bundle/nsis/NEXORA AI_0.1.0_x64-setup.exe`

---

## 5. Binary Signing & Integrity Verification

To deploy to Windows 11 commercial environments without SmartScreen warnings:
1. **Authenticode Signing:** Sign the `.exe` and `.msi` using a valid EV Code Signing Certificate via `signtool.exe`:
   ```powershell
   signtool sign /tr http://timestamp.digicert.com /td sha256 /fd sha256 /a "apps\desktop\src-tauri\target\release\bundle\nsis\NEXORA AI_0.1.0_x64-setup.exe"
   ```
2. **Ed25519 Auto-Update Signature:** Tauri generates an Ed25519 public/private key pair. Every update manifest is signed with the private key to prevent malicious binary substitution.
