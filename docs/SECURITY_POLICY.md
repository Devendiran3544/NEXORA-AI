# NEXORA AI — Security Policy & Vulnerability Disclosure

**Document ID:** POL-SEC-001  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** ACTIVE  

---

## 1. Security Philosophy

NEXORA AI adheres to a strict security architecture based on:
1. **Zero-Trust Local IPC** between the frontend web context and native operating system.
2. **Zero-Plaintext Storage** of secrets, API credentials, or unencrypted user communications.
3. **Hardware Isolation** of background compute tasks to prevent CPU/memory denial of service.
4. **Offline Privacy Isolation** for local AI workloads.

---

## 2. Supported Versions

| Version | Supported | Security Update SLA |
| :--- | :--- | :--- |
| `0.1.x` (Foundation Phase) | **YES** | Active Development |
| `< 0.1.0` | **NO** | Deprecated |

---

## 3. Reporting a Vulnerability

If you discover a security vulnerability, do NOT file a public GitHub issue. 

Please follow our responsible disclosure process:
1. **Primary Security Email:** `security@nexora.ai`
2. **GPG Encryption:** Encrypt your advisory with the NEXORA Security PGP Public Key.
3. **Required Information:**
   - Specific component or crate affected (`nexora-security`, `nexora-core`, `nexora-storage`, etc.)
   - Detailed proof of concept (PoC) or reproduction steps.
   - Operating system and build number (e.g., Windows 11 Build 26200).
   - Potential impact severity according to CVSS v3.1.

### 3.1 Response Timelines
- **Initial Acknowledgment:** Within 24 hours.
- **Triage & Reproduction:** Within 72 hours.
- **Remediation & Patch Release:** Critical vulnerabilities are patched within 7 business days.

---

## 4. Security Guarantees & Non-Negotiables

- **No Plaintext Keys:** Under no circumstances will NEXORA AI write API keys to disk in plaintext. All secrets belong strictly in the Windows Credential Manager (`wincred`).
- **No Remote Code Execution:** The application core contains zero dynamic shell evaluators (`eval()`, `cmd.exe /c`, `powershell.exe -c`).
- **Tamper-Evident Audits:** Security audit entries are chained with SHA-256 hashes. If the local audit table is tampered with, the system alerts the user and refuses elevated operations.
