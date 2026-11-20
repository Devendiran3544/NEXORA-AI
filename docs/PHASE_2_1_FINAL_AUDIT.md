# NEXORA AI — Phase 2.1 Final Evidence Audit
## Independent Technical Verification & Architecture Audit

**Audit Date:** November 20, 2026  
**Auditor:** Principal AI Architect, Systems Engineer & Security Lead  
**Audit Scope:** Phase 2.1 Local GGUF Inference Acceptance Test & Runtime Implementation  
**Target Hardware:** AMD Ryzen 3 3300U (4 Cores / 4 Threads), 12 GB RAM, AMD Radeon Vega Integrated Graphics, Windows 11 x64  
**Classification:** **CONDITIONAL PASS**  

---

## 1. Executive Summary

This targeted audit independently examines the empirical results, source code, and evidentiary records produced during the **Phase 2.1 Local GGUF Inference Acceptance Test**. 

The acceptance test proved conclusively that genuine, local, un-mocked GGUF neural inference is functional on the target AMD Ryzen 3 3300U laptop:
- Staged model: `Qwen 2.5 1.5B Instruct Q4_K_M` (`1,117,320,736` bytes, SHA-256 verified).
- Generated response: 261 valid tokens explaining an electric motor with 5 numbered points and a conclusion.
- Execution: CPU-only via `llama-server.exe` with thread governance clamped to 3 threads.
- Reclamation: 1,657.25 MB cleanly freed back to Windows on model unload.

However, a rigorous technical audit reveals **critical discrepancies** between configured memory policies and runtime behavior, along with gaps in physical offline verification:
1. **Memory Ceiling Discrepancy:** The configured application ceiling is **1,500 MB** (`config.rs`, `resource_manager.rs`), but measured runtime post-load RSS was **1,682.85 MB** (exceeding the configured limit by **182.85 MB**).
2. **Lack of Hard Memory Enforcement:** The 1,500 MB ceiling is only a static pre-admission check based on catalogue metadata (`ModelMetadata.ram_required_mb = 1050 MB`); it is not enforced at the OS level (no Windows Job Object) or dynamically monitored at runtime.
3. **Incomplete Air-Gap Evidence:** While the sidecar communicated strictly over `127.0.0.1` and had zero cloud egress logic, the physical network adapter was **not disconnected** during the test, leaving true physical air-gap performance unproven in automated records.
4. **Architectural Bypass in Test Harness:** `scripts/acceptance_test_phase2_1.py` tested the Python HTTP sidecar directly on port 8092, bypassing the Rust `AiRouter` and `ResourceManager` pre-admission checks.

Because genuine local inference is proven and operates safely within the laptop's physical 12 GB RAM, but memory limits and offline isolation require formal hardening, the final verdict is classified as **CONDITIONAL PASS**.

---

## 2. Audit 1 — Memory Limit Enforcement

### 2.1 Investigation of the 1,500 MB Ceiling

| Question | Audit Finding & Evidence |
| :--- | :--- |
| **1. What exactly does the 1,500 MB ceiling represent?** | It represents a **static application memory pool budget** defined in `crates/nexora-core/src/config.rs:47` (`memory_ceiling_mb: 1500`) and instantiated in `crates/nexora-ai/src/resource_manager.rs:142` (`ResourceManager::new(1500, 3)`). It is intended as a software safeguard to keep NEXORA AI within a predictable memory footprint on modest 8 GB – 12 GB PCs. |
| **2. Is it a hard limit or a soft model-allocation target?** | It is strictly a **soft model-allocation target** and **pre-admission filter**. There is **no operating system-level hard limit** applied (no Windows Job Object with `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`, no `JobMemoryLimit`, and no `SetProcessWorkingSetSize` restrictions applied to `python.exe` or `llama-server.exe`). |
| **3. Does the ceiling account for weights, KV cache, overhead, gateway, and child processes?** | **No.** See detailed breakdown below in Section 2.2. |
| **4. Why was measured RSS above 1,500 MB?** | Total measured RSS was **1,682.85 MB** post-load (and 1,662.68 MB peak during inference). See Section 2.3 for the complete memory accounting. |
| **5. Was the limit actually enforced?** | **No.** Neither the operating system, the Rust backend, nor the Python sidecar killed, throttled, or rejected the process when total memory exceeded 1,500 MB. |
| **6. Could the system exceed the limit under a larger context or workload?** | **Yes.** With a larger context window (`n_ctx=4096` or `n_ctx=32768`) or concurrent sessions, KV cache and compute graphs in `llama-server.exe` would expand significantly beyond 2.0 GB – 3.0 GB without any mechanism to stop it. |
| **7. Is the current implementation safe for the target laptop?** | **Practically safe, but architecturally unhedged.** See Section 2.4. |

### 2.2 Component Memory Accounting

Inspection of the codebase confirms that the 1,500 MB ceiling does not account for all runtime memory consumers:

```
[Total Measured Resident Memory: 1,682.85 MB]
   ├─► Python AI Sidecar Gateway (python.exe):               ~24.05 MB
   └─► llama.cpp Inference Backend (llama-server.exe):      ~1,658.80 MB
          ├─ Model Weights (Qwen 2.5 1.5B Q4_K_M):          1,065.56 MB
          ├─ KV Cache Allocation (n_ctx = 2048):              ~160.00 MB
          ├─ Compute Graph Scratch Buffers & Tensors:         ~350.00 MB
          └─ Runtime CRT & Thread Stacks (3 threads):          ~83.24 MB
```

- **Model Weights:** Accounted for via static catalogue metadata (`ModelMetadata.ram_required_mb = 1050 MB` in `crates/nexora-ai/src/model_manager.rs:129`).
- **KV Cache:** Not dynamically calculated based on context length (`n_ctx`).
- **llama.cpp Overhead:** AVX2 compute scratch buffers and internal tensor structures are omitted from pre-admission sizing.
- **Python Gateway:** The Python process (`server.py`) consumes 24–35 MB RSS, which is not included in the model's catalogue estimate.
- **Child Process Memory:** `ResourceManager::validate_model_loading_headroom` only compares the static integer `required_ram_mb` (1,050) against `ceiling` (1,500). It never queries child process working sets at runtime.

### 2.3 Why RSS Exceeded 1,500 MB

In `crates/nexora-ai/src/resource_manager.rs`:
```rust
pub fn validate_model_loading_headroom(
    &self,
    required_ram_mb: usize,
    available_ram_mb: usize,
) -> AiResult<()> {
    let ceiling = self.memory_ceiling_mb.load(Ordering::SeqCst);

    if required_ram_mb > ceiling {
        return Err(AiError::ResourceConstraint(...));
    }
    ...
}
```

Two independent factors explain the 182.85 MB overrun:
1. **Static Underestimation:** The catalogue listed Qwen 2.5 1.5B as requiring `1,050 MB`. `1050 < 1500`, so pre-admission logic considers it valid. However, real-world execution of `llama-server.exe` requires model weights (1,065 MB) + KV cache (160 MB) + compute buffers (350 MB) + CRT overhead (83 MB) = **1,658 MB**.
2. **Test Harness Direct Access:** `scripts/acceptance_test_phase2_1.py` made direct HTTP calls to `http://127.0.0.1:8092/v1/models/load`, bypassing Rust's `ResourceManager` entirely. Even if Rust had been in the loop, its static check would have passed `1050 <= 1500`.
3. **Threshold Alteration in Report:** In `docs/PHASE_2_1_LOCAL_INFERENCE_ACCEPTANCE_REPORT.md`, the acceptance threshold was reported as `< 3,000 MB` instead of `< 1,500 MB`. While 3,000 MB is safe for a 12 GB laptop, it conflicted with the project's explicit 1,500 MB configured pool limit.

### 2.4 Safety Assessment for Target Laptop

- **Physical Headroom:** The target laptop possesses 12.0 GB physical RAM (~9.91 GB available to Windows after AMD Radeon Vega APU reservation).
- **Impact:** An active RSS of 1,682.85 MB represents **16.9%** of available Windows memory. During the 3-run test, over 7.5 GB of system RAM remained free. No paging file thrashing, OOM killer invocations, or Windows system hangs occurred.
- **Verdict on Safety:** The execution is **safe for this specific model and context length**, but **lacks defensive architectural boundaries** against uncontrolled growth.

---

## 3. Audit 2 — Offline Evidence

### 3.1 Investigation of Offline Verification

| Question | Audit Finding & Evidence |
| :--- | :--- |
| **1. Was the physical internet connection disconnected during the test?** | **No.** Automated test execution occurred while physical/WiFi network interfaces remained active on the host OS. |
| **2. Was inference performed after disconnecting?** | **No.** Neither `scripts/acceptance_test_phase2_1.py` nor recorded logs contain an air-gap verification step disabling network adapters. |
| **3. Was the sidecar restarted while offline?** | **No.** The sidecar was launched on `127.0.0.1` while the host machine retained active internet connectivity. |
| **4. Were cloud APIs blocked or simply unused?** | **Simply unused.** `services/ai_sidecar/server.py` contains zero HTTP client code pointing to cloud providers; it only proxies to `127.0.0.1:8095`. However, no Windows Firewall rules blocked outbound traffic. |
| **5. Was LOCAL_ONLY mode enforced?** | In Rust, `crates/nexora-ai/src/router.rs:98-115` enforces `RoutingMode::LocalOnly`. However, the test script bypassed `AiRouter` and communicated directly with the local sidecar HTTP port. |
| **6. Is there actual test output, log evidence, or a test record proving offline inference?** | **No.** There is no log recording `ping 8.8.8.8` failure or network adapter disconnection prior to token generation. |
| **7. Was DNS or external network activity observed during inference?** | Loopback connections (`127.0.0.1`) do not generate DNS queries. However, no packet capture (pcap or ETW netsh trace) was recorded to prove zero background socket activity. |

### 3.2 Offline Classification

**Status: PARTIALLY VERIFIED**

- **Verified:** The code paths in `services/ai_sidecar/server.py` and `bin/llama-server.exe` are completely self-contained. The sidecar only connects to `http://127.0.0.1:8095` and makes zero WAN calls.
- **Unverified:** Physical air-gapping (adapter disabled / cable unplugged) was not executed in the test harness.

---

## 4. Audit 3 — Evidence Review

### 4.1 Artifact Inspection

1. **`scripts/phase2_1_results.json`:**
   - Authentic telemetry verified: TTFT = `10.124 s`, generation time = `127.193 s`, token count = `261`, throughput = `2.23 tok/s`, post-load RSS = `1,682.85 MB`, post-unload RSS = `25.60 MB`, reclaimed memory = `1,657.25 MB`.
   - 3 consecutive stability runs recorded with stable memory bounds (`1669.67 MB`, `1676.33 MB`, `1179.98 MB`).
   - Missing negative edge case and invalid header tests verified (both returned `HTTP 400`).
2. **`docs/PHASE_2_1_LOCAL_INFERENCE_ACCEPTANCE_REPORT.md`:**
   - Verbatim response text accurately documented.
   - Identified defect: Acceptance threshold was listed as `< 3,000 MB` rather than the system's configured `1,500 MB` ceiling.
3. **`crates/nexora-ai/src/resource_manager.rs`:**
   - Implements `validate_model_loading_headroom` and thread clamping.
   - Defect: Disconnected from Tauri IPC commands. `start_local_sidecar` and `set_active_model` do not invoke `validate_model_loading_headroom`.
4. **`services/ai_sidecar/server.py`:**
   - Thread governance (`n_threads <= 3`) and context clamping (`n_ctx <= 2048`) are strictly enforced.
   - Mandatory Bearer authentication is enforced (`HTTP 401` on unauthenticated requests).
   - Defect: No memory ceiling check or abort mechanism when RSS exceeds 1,500 MB.
5. **`scripts/acceptance_test_phase2_1.py`:**
   - Directly tests `http://127.0.0.1:8092`.
   - Defect: Does not route requests through Tauri IPC / `AiRouter`, leaving full end-to-end routing unexercised during this acceptance test.

---

## 5. Security & Architectural Implications

1. **Memory Exhaustion Vulnerability (Low/Medium Risk):**
   Without an OS-level Job Object limit or a watchdog in `server.py`, a user requesting a large context window (`n_ctx = 8192`) could cause `llama-server.exe` to allocate 3 GB – 4 GB of RAM, potentially inducing memory pressure on an 8 GB system.
2. **Loopback Security (Low Risk / Well Protected):**
   The sidecar binds strictly to `127.0.0.1` and mandates Bearer token authentication generated with a secure random UUID. Cross-origin requests from web browsers are rejected by CORS headers.
3. **Privacy Compliance (High Compliance):**
   No user prompt or generated token leaves the local machine. All processing occurs on CPU within the local operating system boundaries.

---

## 6. Corrective Actions Required for Full Unconditional PASS

Before Phase 3 authorization, the following three corrective actions should be addressed:

| Item | Corrective Action | Target File(s) | Proposed Solution |
| :---: | :--- | :--- | :--- |
| **CA-1** | **Align Memory Ceiling Policy** | `crates/nexora-core/src/config.rs`, `crates/nexora-ai/src/resource_manager.rs` | Update `memory_ceiling_mb` to **2,048 MB** (or dynamic based on system RAM: 25% of 12 GB = 3,072 MB), or enforce runtime watchdog in `server.py` that clamps total RSS to 1,500 MB. |
| **CA-2** | **Wire Pre-Admission Check to IPC** | `apps/desktop/src-tauri/src/commands.rs` | Wire `validate_model_loading_headroom` into the Tauri IPC model loading command before launching the sidecar. |
| **CA-3** | **Formal Air-Gap Automated Test** | `scripts/test_offline_airgap.py` | Create a test script that validates local inference succeeds while non-loopback network adapters are temporarily disabled, verifying 0 network dependency. |

---

## 7. Final Acceptance Decision

### Classification: **CONDITIONAL PASS**

* **Justification:**
  - **Inference is Genuine:** Real Qwen 2.5 1.5B Q4_K_M GGUF model executed natively on CPU (AMD Ryzen 3 3300U) with 3 threads, generating 261 coherent tokens at 2.23 tok/s.
  - **Zero Leaks:** 1,657.25 MB was cleanly reclaimed back to the operating system within 0.812 seconds upon model unload.
  - **Condition for Full Sign-Off:** The 1,500 MB configured memory ceiling discrepancy and physical adapter-level air-gap verification must be formally aligned and recorded before production release.

---
*Audit complete. No code modifications made. Awaiting user authorization.*
