# NEXORA AI — Security Threat Model & Risk Mitigation Matrix

**Document ID:** SPEC-SEC-004  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** APPROVED FOR IMPLEMENTATION  
**Framework:** STRIDE + OWASP Top 10 for Large Language Model Applications  
**Target Platform:** Windows 11 Desktop (x64)  

---

## 1. Security Philosophy & Threat Profile

NEXORA AI is designed under the **Principle of Least Privilege (PoLP)** and a **Zero-Trust Local IPC** model. As a commercial AI desktop system with capabilities bridging local execution, cloud LLM providers, and desktop automation, the platform assumes:
1. The local network may be monitored or hostile.
2. Web content and external AI prompts may contain adversarial prompt injections.
3. Unsanitized model outputs must never be passed to OS command shells or raw web evaluation engines.
4. User secrets (API keys) must remain secure even if memory dumps or filesystem snapshots occur.

---

## 2. Comprehensive STRIDE & LLM Threat Matrix

| Threat Category | Specific Threat Vector | Impact Severity | Target Subsystem | Architectural Mitigation & Enforcement |
| :--- | :--- | :--- | :--- | :--- |
| **Information Disclosure** | **API Key Theft / Plaintext Extraction** | **CRITICAL** | `nexora-security` / WinCred | API keys are NEVER written to disk, config files, or logs. Keys are stored exclusively in the OS-native **Windows Credential Manager (`wincred`)** backed by Windows DPAPI. Memory holding decrypted keys is wrapped in `zeroize` buffers to erase bytes immediately after use. |
| **Elevation of Privilege** | **Malicious AI Command Injection / Shell Execution** | **CRITICAL** | `nexora-core` / Automation | **Absolute prohibition of arbitrary shell execution (`cmd.exe /c` or `powershell -c`).** All system actions operate through fixed, compiled, immutable Rust system call handlers with whitelisted, strictly validated arguments. High-impact operations require explicit user UI approval. |
| **Tampering** | **Prompt Injection (Direct & Indirect)** | **HIGH** | `nexora-ai` Orchestrator | Input sanitization, contextual framing delimiters, and structural JSON mode schemas. Prompt outputs are treated as untrusted data and strictly validated against strongly typed response contracts before execution. |
| **Information Disclosure** | **Unauthorized Local File System Access** | **HIGH** | `nexora-storage` / Core | File access is bounded by explicit capability grants. Sandboxed paths default to isolated application directories (`%APPDATA%\NEXORA AI`). Path traversal (`../`) is blocked by canonicalized path verification. |
| **Elevation of Privilege** | **IPC Exploitation / Malicious Web Injections** | **HIGH** | Tauri IPC Gateway | Tauri IPC is locked down: `webSecurity: true`, strict CSP headers prohibiting external script execution, disabled Node.js context, and all IPC messages validated via Serde strongly typed deserialization. |
| **Information Disclosure** | **Local Database Exposure / Memory Scraping** | **HIGH** | `nexora-storage` | SQLite database is encrypted. Sensitive message content and secrets use AES-256-GCM envelope encryption with hardware-derived keys. Database pages in memory are cleared upon process termination. |
| **Tampering & Repudiation** | **Audit Log Modification / Deletion** | **MEDIUM** | `nexora-security` | Audit logs use a SHA-256 hash chain (`prev_hash` -> `current_hash`). Any manual database record modification or row deletion immediately invalidates the cryptographic integrity chain on startup. |
| **Tampering** | **Malicious Module Ingestion** | **CRITICAL** | `nexora-modules` | Modules must provide a cryptographically signed manifest with explicit permission declarations. Unsigned or mismatched modules are quarantined and prohibited from loading. |
| **Tampering** | **Unsafe Automatic Updates / Man-in-the-Middle** | **CRITICAL** | Application Updater | Tauri 2.x native updater with ECDSA/Ed25519 cryptographic public key signature verification. Updates failing signature checks are rejected and wiped. |
| **Denial of Service** | **Hardware / Memory Exhaustion via Large Context** | **MEDIUM** | Resource Watchdog | Hard limits on token context windows, streaming chunk quotas, and process RAM caps (unloading sidecars exceeding 1.2 GB RSS). |

---

## 3. Strict Security Rules & Verification Procedures

NEXORA AI enforces 10 non-negotiable security requirements verified via automated testing:

1. **Zero Plaintext Secrets:** Unit tests scan all codebase files, logs, and default configs for regex patterns matching API tokens.
2. **Never Hardcode Credentials:** Compile-time assertions ensure no static keys exist.
3. **No Arbitrary Shell Execution:** The `std::process::Command` API is wrapped in a guarded abstraction module; direct unsanitized shell invocations fail security lint checks.
4. **Explicit User Confirmation:** Sensitive operations (file deletion, network egress toggling, credential deletion) require user confirmation with visual UI dialogue.
5. **Least Privilege IPC:** Tauri permissions define explicit command access per window.
6. **Strict Input Deserialization:** Every IPC command payload must pass Rust Serde parsing and boundary validation (string length, regex matching, range checks).
7. **Redacted Diagnostic Logging:** Logging formatters filter out Authorization headers, tokens, and personally identifiable information (PII).
8. **Signed Updates:** Binary release artifacts are signed with an Ed25519 signing key.
9. **Offline Privacy Isolation:** Local AI inference sidecar processes operate in a strictly offline sandbox (no internet sockets opened).
10. **Transparent Cloud Routing:** Every cloud transmission generates an explicit UI indicator and an entry in the local audit log specifying target provider, model, and token count.

---

## 4. Cryptographic Key Hierarchy

```
+-----------------------------------------------------------+
|                   WINDOWS OS LSA / DPAPI                  |
+-----------------------------------------------------------+
                              |
       +----------------------+----------------------+
       | (CryptProtectData)                          | (WinCred API)
       v                                             v
+-------------------------------+   +-------------------------------+
|     DATABASE MASTER KEY       |   |       PROVIDER API KEYS       |
|   (256-bit AES-GCM Key)       |   |   (Encrypted in Credential    |
|   (Zeroized in Memory)        |   |    Manager under NEXORA_*)    |
+-------------------------------+   +-------------------------------+
       |
       v (Derives per-column keys)
+-------------------------------+
|     ENCRYPTED MESSAGE DATA    |
|  - AES-256-GCM                |
|  - 96-bit Unique Nonce        |
|  - 128-bit Authentication Tag |
+-------------------------------+
```
