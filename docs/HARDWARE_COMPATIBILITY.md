# NEXORA AI — Hardware Compatibility & Resource Budget Specification

**Document ID:** SPEC-HW-005  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** APPROVED FOR IMPLEMENTATION  
**Primary Baseline:** AMD Ryzen 3 3300U | 12 GB RAM | AMD Radeon Vega Mobile Graphics  

---

## 1. Workstation Profile & Baseline Characteristics

The target baseline hardware represents a standard resource-constrained consumer Windows 11 laptop:

| Subsystem | Specification Details | Constraints & Engineering Implications |
| :--- | :--- | :--- |
| **Processor (CPU)** | AMD Ryzen 3 3300U (Zen+ architecture, 4 Cores / 4 Threads, 2.1 GHz Base / 3.5 GHz Boost, 4MB L3 Cache) | No hyperthreading (1 thread per physical core). AVX2, FMA3, and SSE4.2 supported. Thread pool allocations must be capped to prevent total OS starvation. |
| **Memory (RAM)** | 12.00 GB DDR4 Physical (9.91 GB Usable) | ~2.09 GB is reserved at BIOS/firmware level as dedicated VRAM aperture for the integrated Vega GPU. Max safe memory pool for NEXORA AI is 1.5 GB. |
| **Graphics (GPU)** | AMD Radeon Vega 3 Mobile Graphics (192 Stream Processors, Shared Memory) | **NO NVIDIA CUDA.** Compute offload must use **DirectML (via ONNX Runtime)** or **Vulkan** backend in llama.cpp. Direct fallback to optimized AVX2 CPU kernels. |
| **Storage (I/O)** | High-speed NVMe / SATA SSD | SQLite WAL mode operates with minimal disk write amplification. Model weights must be memory-mapped (`mmap`) to avoid allocating redundant physical RAM. |
| **Thermal / Power** | 15W TDP Nominal Mobile Envelope | Sustained high CPU load triggers thermal throttling. AI inference must balance latency vs continuous compute cycles. |

---

## 2. Strict Memory Budget Allocation

To guarantee fluid UI responsiveness and system stability under the 9.91 GB usable RAM ceiling:

```
+---------------------------------------------------------------------------------+
|                         USABLE PHYSICAL RAM: 9.91 GB                            |
+---------------------------------------------------------------------------------+
|  OS & Background Processes |  Available System Headroom  |  NEXORA AI Maximum   |
|         ~5.50 GB           |          ~2.91 GB           |       Budget         |
|   (Windows 11, Drivers)    |    (Browser, User Apps)     |       1.50 GB        |
+---------------------------------------------------------------------------------+
                                                                  |
                         +----------------------------------------+
                         |
                         v
+---------------------------------------------------------------------------------+
|                       NEXORA AI SUB-ALLOCATION BUDGET                           |
+---------------------------------------------------------------------------------+
|  Native Rust Core + IPC    :   30 MB -  50 MB                                   |
|  Tauri WebView2 Frontend   :   40 MB -  80 MB                                   |
|  SQLite Page Cache & WAL   :    8 MB -  16 MB                                   |
|  Module Metadata & State   :    5 MB -  10 MB                                   |
|  Active Local SLM (Quant.) :  800 MB - 1100 MB (When Loaded; 0 MB when Dormant) |
|  Inference Context Cache   :   50 MB - 150 MB                                   |
|  Total Peak Execution      :  < 1.45 GB                                         |
+---------------------------------------------------------------------------------+
```

---

## 3. CPU Core Governance & Thread Scheduling

On a 4-core / 4-thread processor without SMT (Simultaneous Multithreading), running an unconstrained AI inference thread pool pegs all 4 cores at 100%, causing the Windows 11 desktop and audio subsystem to stutter.

NEXORA AI enforces a dynamic thread affinity model:
1. **Inference Thread Ceiling:** Local inference engines (ONNX / llama.cpp) are strictly capped at `max_threads = 3`.
2. **Dedicated UI & System Core:** Core 0 is reserved for the Windows OS thread scheduler, input handling, and the Tauri WebView2 UI event loop.
3. **Process Priority:** The AI worker process runs at `BELOW_NORMAL_PRIORITY_CLASS` on Windows, ensuring mouse movement and audio streaming take instant precedence.

---

## 4. Local Model Quantization Strategy

To fit comfortably within the 1.5 GB memory budget without requiring a discrete GPU:

| Model Tier | Candidate Weights | Format & Quantization | Memory Required | Expected Tokens/Sec (AMD 3300U) |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 1: Ultra-Fast SLM** | SmolLM2-1.7B-Instruct | GGUF (`Q4_K_M`) | ~1.05 GB RAM | 12 - 18 tok/sec |
| **Tier 2: Reasoning SLM** | Qwen2.5-1.5B-Instruct | GGUF (`Q4_K_M`) | ~0.98 GB RAM | 14 - 20 tok/sec |
| **Tier 3: System Assistant**| Llama-3.2-1B-Instruct | GGUF (`Q4_K_M`) | ~0.75 GB RAM | 18 - 25 tok/sec |
| **Tier 4: Cloud Routing** | Claude 3.5 Sonnet / GPT-4o / Gemini 1.5 Pro | REST HTTPS API | ~0 MB Local RAM | Bound by network latency |

- **No Mandatory Download:** NEXORA AI ships without bundled multi-gigabyte models. The user can opt-in to download a Tier 1–3 model or operate solely with cloud API keys.
- **Memory-Mapped Weight Ingestion:** Models are read using `mmap()`, allowing the Windows Virtual Memory Manager to page weights in and out seamlessly.
- **Idle Process Unloading:** If no inference request occurs within 300 seconds (5 minutes), the AI worker process unloads model weights and enters deep sleep.
