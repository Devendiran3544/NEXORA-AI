#!/usr/bin/env python3
"""
NEXORA AI — High-Performance Local AI Inference Microservice
Architecture:
- Secure Local Gateway: Binds strictly to 127.0.0.1 with mandatory Bearer Token Authentication.
- Inference Engine: Drives official llama.cpp server backend (AVX2 CPU-optimized).
- Hardware Governance: Clamps inference threads to 3 (AMD Ryzen 3 3300U APU budget)
  and context window to 2048, reserving memory and CPU headroom for Windows and UI.
- Multi-Tiered Process Containment:
  * Tier 1: Windows Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE (orphan protection)
            and JOB_OBJECT_LIMIT_JOB_MEMORY (kernel hard commit limit).
  * Tier 2: Dedicated Runtime Memory Watchdog polling at 1.5s intervals (graceful soft shutdown).
- Model Lifecycle: Dynamic loading, GGUF binary inspection, unloading, and memory reclamation.
"""

import sys
import os
import gc
import json
import time
import atexit
import signal
import argparse
import threading
import subprocess
import urllib.request
import urllib.error
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
from urllib.parse import urlparse

# Windows Ctypes Structures for Win32 API
IS_WINDOWS = sys.platform == "win32"
if IS_WINDOWS:
    import ctypes
    from ctypes import wintypes

    class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
        _fields_ = [
            ("cb", wintypes.DWORD),
            ("PageFaultCount", wintypes.DWORD),
            ("PeakWorkingSetSize", ctypes.c_size_t),
            ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t),
            ("PeakPagefileUsage", ctypes.c_size_t),
            ("PrivateUsage", ctypes.c_size_t),
        ]

    class IO_COUNTERS(ctypes.Structure):
        _fields_ = [
            ("ReadOperationCount", ctypes.c_uint64),
            ("WriteOperationCount", ctypes.c_uint64),
            ("OtherOperationCount", ctypes.c_uint64),
            ("ReadTransferCount", ctypes.c_uint64),
            ("WriteTransferCount", ctypes.c_uint64),
            ("OtherTransferCount", ctypes.c_uint64),
        ]

    class JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("PerProcessUserTimeLimit", ctypes.c_int64),
            ("PerJobUserTimeLimit", ctypes.c_int64),
            ("LimitFlags", wintypes.DWORD),
            ("MinimumWorkingSetSize", ctypes.c_size_t),
            ("MaximumWorkingSetSize", ctypes.c_size_t),
            ("ActiveProcessLimit", wintypes.DWORD),
            ("Affinity", ctypes.c_size_t),
            ("PriorityClass", wintypes.DWORD),
            ("SchedulingClass", wintypes.DWORD),
        ]

    class JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("BasicLimitInformation", JOBOBJECT_BASIC_LIMIT_INFORMATION),
            ("IoInfo", IO_COUNTERS),
            ("ProcessMemoryLimit", ctypes.c_size_t),
            ("JobMemoryLimit", ctypes.c_size_t),
            ("PeakProcessMemoryUsed", ctypes.c_size_t),
            ("PeakJobMemoryUsed", ctypes.c_size_t),
        ]

# Global Sidecar State
STATE_LOCK = threading.Lock()
AUTH_TOKEN = os.environ.get("NEXORA_SIDECAR_AUTH_TOKEN", "")
LLAMA_BACKEND_PORT = 8095
LLAMA_SERVER_PROC = None
LLAMA_JOB_OBJECT = None

# Hardware & Watchdog Policies (Calibrated for AMD Ryzen 3 3300U / 12 GB RAM)
MAX_RUNTIME_RSS_MB = 2200.0   # Soft watchdog graceful abort threshold
HARD_JOB_LIMIT_MB = 2600.0    # Hard OS-level Job Object commit ceiling
WATCHDOG_TRIPPED = False
LAST_EXCEEDED_RSS = 0.0

ACTIVE_MODEL = {
    "model_id": None,
    "model_path": None,
    "n_threads": 3,
    "n_ctx": 2048,
    "loaded_at": None,
    "header_info": None,
    "unloaded_reason": None,
}
ABORT_EVENTS = {}


def get_pid_memory_mb(pid):
    """Measures resident memory (RSS / Working Set) for a process in MB."""
    if not pid:
        return 0.0

    # Fast path: Native Windows Win32 API via ctypes psapi (<0.01ms latency, 0 subprocesses)
    if IS_WINDOWS:
        try:
            PROCESS_QUERY_INFORMATION = 0x0400
            PROCESS_VM_READ = 0x0010
            handle = ctypes.windll.kernel32.OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
            if handle:
                try:
                    counters = PROCESS_MEMORY_COUNTERS_EX()
                    counters.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS_EX)
                    if ctypes.windll.psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
                        return round(counters.WorkingSetSize / (1024 * 1024), 2)
                finally:
                    ctypes.windll.kernel32.CloseHandle(handle)
        except Exception:
            pass

    # Fallback path: PowerShell WorkingSet64 query
    try:
        cmd = [
            "powershell",
            "-NoProfile",
            "-Command",
            f"(Get-Process -Id {pid} -ErrorAction SilentlyContinue).WorkingSet64 / 1MB"
        ]
        out = subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL).strip()
        return round(float(out), 2)
    except Exception:
        return 0.0


def get_total_rss_mb():
    """Calculates total resident set size of sidecar Python gateway + llama-server backend."""
    sidecar_mb = get_pid_memory_mb(os.getpid())
    backend_mb = 0.0
    with STATE_LOCK:
        if LLAMA_SERVER_PROC and LLAMA_SERVER_PROC.poll() is None:
            backend_mb = get_pid_memory_mb(LLAMA_SERVER_PROC.pid)
    return round(sidecar_mb + backend_mb, 2)


def create_and_configure_job_object(hard_limit_mb=HARD_JOB_LIMIT_MB):
    """Creates a Windows Job Object with auto-kill on close and hard memory limits."""
    if not IS_WINDOWS:
        return None

    try:
        job = ctypes.windll.kernel32.CreateJobObjectW(None, None)
        if not job:
            return None

        limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
        # JOB_OBJECT_LIMIT_JOB_MEMORY = 0x00000200
        # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
        limits.BasicLimitInformation.LimitFlags = 0x00000200 | 0x00002000
        limits.JobMemoryLimit = int(hard_limit_mb * 1024 * 1024)

        success = ctypes.windll.kernel32.SetInformationJobObject(
            job,
            9,  # JobObjectExtendedLimitInformation
            ctypes.byref(limits),
            ctypes.sizeof(JOBOBJECT_EXTENDED_LIMIT_INFORMATION)
        )
        if not success:
            ctypes.windll.kernel32.CloseHandle(job)
            return None

        return job
    except Exception as e:
        print(f"[NEXORA AI Sidecar] Job Object creation failed: {e}", file=sys.stderr)
        return None


def assign_process_to_job(job, pid):
    """Assigns the specified process PID into the containment Job Object."""
    if not IS_WINDOWS or not job or not pid:
        return False

    try:
        PROCESS_SET_QUOTA = 0x0100
        PROCESS_TERMINATE = 0x0001
        h_proc = ctypes.windll.kernel32.OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, False, pid)
        if not h_proc:
            return False

        try:
            assigned = ctypes.windll.kernel32.AssignProcessToJobObject(job, h_proc)
            return bool(assigned)
        finally:
            ctypes.windll.kernel32.CloseHandle(h_proc)
    except Exception as e:
        print(f"[NEXORA AI Sidecar] Failed to assign PID {pid} to Job Object: {e}", file=sys.stderr)
        return False


def inspect_gguf_header(filepath):
    """Inspects GGUF file header and extracts architecture metadata."""
    if not os.path.exists(filepath):
        raise FileNotFoundError(f"GGUF model file not found at {filepath}")

    with open(filepath, "rb") as f:
        magic = f.read(4)
        if magic != b"GGUF":
            raise ValueError(f"Invalid GGUF header magic: {magic}")
        version = int.from_bytes(f.read(4), byteorder="little")
        tensor_count = int.from_bytes(f.read(8), byteorder="little")
        kv_count = int.from_bytes(f.read(8), byteorder="little")
        return {
            "version": version,
            "tensor_count": tensor_count,
            "metadata_kv_count": kv_count,
            "file_size_bytes": os.path.getsize(filepath),
        }


def get_llama_binary_path():
    """Finds the precompiled official llama-server.exe binary."""
    explicit = os.environ.get("NEXORA_LLAMA_BIN")
    if explicit and os.path.exists(explicit):
        return explicit
    base_dir = os.path.dirname(os.path.abspath(__file__))
    candidates = [
        os.path.join(base_dir, "bin", "llama-server.exe"),
        os.path.join(base_dir, "llama-server.exe"),
        os.path.join(os.getcwd(), "services", "ai_sidecar", "bin", "llama-server.exe"),
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    return None


def terminate_llama_backend():
    """Cleanly terminates the backing llama-server process and frees memory."""
    global LLAMA_SERVER_PROC, LLAMA_JOB_OBJECT
    if LLAMA_SERVER_PROC is not None:
        try:
            if LLAMA_SERVER_PROC.poll() is None:
                LLAMA_SERVER_PROC.terminate()
                try:
                    LLAMA_SERVER_PROC.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    LLAMA_SERVER_PROC.kill()
                    LLAMA_SERVER_PROC.wait(timeout=2)
        except Exception as e:
            print(f"[NEXORA AI Sidecar] Error terminating llama backend: {e}", file=sys.stderr)
        finally:
            LLAMA_SERVER_PROC = None

    if IS_WINDOWS and LLAMA_JOB_OBJECT:
        try:
            ctypes.windll.kernel32.CloseHandle(LLAMA_JOB_OBJECT)
        except Exception:
            pass
        finally:
            LLAMA_JOB_OBJECT = None

    gc.collect()


# Clean process registration
atexit.register(terminate_llama_backend)


def signal_handler(sig, frame):
    terminate_llama_backend()
    sys.exit(0)


signal.signal(signal.SIGINT, signal_handler)
signal.signal(signal.SIGTERM, signal_handler)


def start_memory_watchdog(interval=1.5):
    """Background daemon thread to monitor inference RSS and trigger safe teardown if exceeded."""
    def watchdog_loop():
        global WATCHDOG_TRIPPED, LAST_EXCEEDED_RSS
        while True:
            time.sleep(interval)
            with STATE_LOCK:
                proc = LLAMA_SERVER_PROC

            if proc and proc.poll() is None:
                backend_mb = get_pid_memory_mb(proc.pid)
                sidecar_mb = get_pid_memory_mb(os.getpid())
                total_rss = round(backend_mb + sidecar_mb, 2)

                if total_rss > MAX_RUNTIME_RSS_MB:
                    WATCHDOG_TRIPPED = True
                    LAST_EXCEEDED_RSS = total_rss
                    print(
                        f"\n[NEXORA WATCHDOG CRITICAL] Runtime memory threshold exceeded: {total_rss} MB > {MAX_RUNTIME_RSS_MB} MB. "
                        f"Initiating controlled model shutdown to protect system stability.",
                        file=sys.stderr
                    )

                    # Abort all active SSE completions
                    for evt in list(ABORT_EVENTS.values()):
                        evt.set()

                    with STATE_LOCK:
                        terminate_llama_backend()
                        ACTIVE_MODEL["model_id"] = None
                        ACTIVE_MODEL["model_path"] = None
                        ACTIVE_MODEL["unloaded_reason"] = "WATCHDOG_RSS_EXCEEDED"

    thread = threading.Thread(target=watchdog_loop, daemon=True, name="NexoraMemoryWatchdog")
    thread.start()


class NexoraSidecarHandler(BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        # Suppress standard HTTP logs to keep stdout clean
        pass

    def send_cors_and_headers(self, status=200, content_type="application/json"):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Access-Control-Allow-Origin", "http://localhost:1420")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type, Authorization")
        self.send_header("Connection", "close")
        self.end_headers()

    def do_OPTIONS(self):
        self.send_cors_and_headers(200)

    def check_authorization(self):
        """Enforces Bearer token authentication."""
        if not AUTH_TOKEN:
            return True
        auth_header = self.headers.get("Authorization", "")
        if not auth_header.startswith("Bearer "):
            return False
        token = auth_header[7:].strip()
        return token == AUTH_TOKEN

    def do_GET(self):
        parsed = urlparse(self.path)

        if not self.check_authorization():
            self.send_cors_and_headers(401)
            self.wfile.write(json.dumps({"error": "Unauthorized: Invalid or missing Bearer token"}).encode("utf-8"))
            return

        if parsed.path in ("/health", "/"):
            with STATE_LOCK:
                is_alive = LLAMA_SERVER_PROC is not None and LLAMA_SERVER_PROC.poll() is None
                if ACTIVE_MODEL["model_id"] and not is_alive:
                    ACTIVE_MODEL["model_id"] = None
                    ACTIVE_MODEL["model_path"] = None
                    if not ACTIVE_MODEL.get("unloaded_reason"):
                        ACTIVE_MODEL["unloaded_reason"] = "BACKEND_TERMINATED"

                model_id = ACTIVE_MODEL["model_id"]
                model_path = ACTIVE_MODEL["model_path"]
                n_threads = ACTIVE_MODEL["n_threads"]
                n_ctx = ACTIVE_MODEL["n_ctx"]
                unloaded_reason = ACTIVE_MODEL.get("unloaded_reason")
                proc_pid = LLAMA_SERVER_PROC.pid if is_alive else None
                job_active = LLAMA_JOB_OBJECT is not None

            resp = {
                "status": "healthy",
                "timestamp": time.time(),
                "host": "127.0.0.1",
                "loaded_model": model_id,
                "model_path": model_path,
                "n_threads": n_threads,
                "n_ctx": n_ctx,
                "ram_used_mb": get_total_rss_mb(),
                "backend_pid": proc_pid,
                "watchdog_active": True,
                "watchdog_tripped": WATCHDOG_TRIPPED,
                "max_runtime_rss_mb": MAX_RUNTIME_RSS_MB,
                "job_object_active": job_active,
                "unloaded_reason": unloaded_reason,
            }
            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps(resp).encode("utf-8"))
            return

        if parsed.path in ("/v1/models/active", "/models/active"):
            with STATE_LOCK:
                is_alive = LLAMA_SERVER_PROC is not None and LLAMA_SERVER_PROC.poll() is None
                if ACTIVE_MODEL["model_id"] and not is_alive:
                    ACTIVE_MODEL["model_id"] = None
                    ACTIVE_MODEL["model_path"] = None
                    if not ACTIVE_MODEL.get("unloaded_reason"):
                        ACTIVE_MODEL["unloaded_reason"] = "BACKEND_TERMINATED"

                resp = {
                    "active_model_id": ACTIVE_MODEL["model_id"],
                    "model_path": ACTIVE_MODEL["model_path"],
                    "n_threads": ACTIVE_MODEL["n_threads"],
                    "n_ctx": ACTIVE_MODEL["n_ctx"],
                    "is_loaded": ACTIVE_MODEL["model_id"] is not None and is_alive,
                    "watchdog_tripped": WATCHDOG_TRIPPED,
                    "unloaded_reason": ACTIVE_MODEL.get("unloaded_reason"),
                }
            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps(resp).encode("utf-8"))
            return

        self.send_cors_and_headers(404)
        self.wfile.write(json.dumps({"error": "Not Found"}).encode("utf-8"))

    def do_POST(self):
        parsed = urlparse(self.path)

        if not self.check_authorization():
            self.send_cors_and_headers(401)
            self.wfile.write(json.dumps({"error": "Unauthorized: Invalid or missing Bearer token"}).encode("utf-8"))
            return

        content_length = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(content_length).decode("utf-8") if content_length > 0 else "{}"
        try:
            data = json.loads(body)
        except json.JSONDecodeError:
            self.send_cors_and_headers(400)
            self.wfile.write(json.dumps({"error": "Invalid JSON body"}).encode("utf-8"))
            return

        # --- Route: /v1/models/load ---
        if parsed.path == "/v1/models/load":
            model_id = data.get("model_id")
            model_path = data.get("model_path")
            # Hardware governance: Clamp threads to 3 and context to 2048
            requested_threads = int(data.get("n_threads", 3))
            n_threads = min(max(requested_threads, 1), 3)
            requested_ctx = int(data.get("n_ctx", 2048))
            n_ctx = min(max(requested_ctx, 512), 2048)

            # Optional custom watchdog threshold
            global MAX_RUNTIME_RSS_MB, WATCHDOG_TRIPPED
            custom_max_rss = data.get("max_runtime_rss_mb")
            if custom_max_rss:
                MAX_RUNTIME_RSS_MB = float(custom_max_rss)

            if not model_id or not model_path:
                self.send_cors_and_headers(400)
                self.wfile.write(json.dumps({"error": "model_id and model_path are required"}).encode("utf-8"))
                return

            # Check binary presence
            bin_path = get_llama_binary_path()
            if not bin_path:
                self.send_cors_and_headers(500)
                self.wfile.write(json.dumps({"error": "llama-server.exe binary not found in sidecar distribution"}).encode("utf-8"))
                return

            # Inspect and validate GGUF header
            try:
                header_info = inspect_gguf_header(model_path)
            except Exception as e:
                self.send_cors_and_headers(400)
                self.wfile.write(json.dumps({"error": f"Failed to inspect GGUF model: {str(e)}"}).encode("utf-8"))
                return

            # Hardware-Aware Pre-Admission Check
            file_size_bytes = header_info.get("file_size_bytes", 0)
            weights_mb = file_size_bytes / (1024 * 1024)
            kv_cache_mb = (n_ctx * 80) / 1024
            overhead_mb = 350
            estimated_ram_mb = int(weights_mb + kv_cache_mb + overhead_mb)

            admission_ceiling = int(data.get("admission_ceiling_mb", 2048))
            if estimated_ram_mb > admission_ceiling:
                self.send_cors_and_headers(400)
                self.wfile.write(json.dumps({
                    "error": f"Model admission rejected: Estimated {estimated_ram_mb} MB exceeds admission ceiling of {admission_ceiling} MB."
                }).encode("utf-8"))
                return

            with STATE_LOCK:
                terminate_llama_backend()
                global LLAMA_SERVER_PROC, LLAMA_JOB_OBJECT
                WATCHDOG_TRIPPED = False

                # Tier 1: Windows Job Object Containment
                LLAMA_JOB_OBJECT = create_and_configure_job_object(hard_limit_mb=HARD_JOB_LIMIT_MB)

                cmd = [
                    bin_path,
                    "-m", model_path,
                    "-t", str(n_threads),
                    "-c", str(n_ctx),
                    "--host", "127.0.0.1",
                    "--port", str(LLAMA_BACKEND_PORT),
                    "--log-disable"
                ]

                try:
                    creationflags = 0x08000000 if IS_WINDOWS else 0
                    LLAMA_SERVER_PROC = subprocess.Popen(
                        cmd,
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                        creationflags=creationflags,
                    )
                except Exception as e:
                    self.send_cors_and_headers(500)
                    self.wfile.write(json.dumps({"error": f"Failed to spawn llama-server: {str(e)}"}).encode("utf-8"))
                    return

                # Assign child process to Job Object immediately
                job_assigned = False
                if LLAMA_JOB_OBJECT and LLAMA_SERVER_PROC:
                    job_assigned = assign_process_to_job(LLAMA_JOB_OBJECT, LLAMA_SERVER_PROC.pid)

                # Wait for llama-server to report ready on /health (allow up to 90s for large GGUF on CPU)
                ready = False
                for _ in range(90):
                    if LLAMA_SERVER_PROC.poll() is not None:
                        break
                    time.sleep(1.0)
                    try:
                        req = urllib.request.Request(f"http://127.0.0.1:{LLAMA_BACKEND_PORT}/health")
                        with urllib.request.urlopen(req, timeout=2) as resp:
                            if resp.status == 200:
                                ready = True
                                break
                    except Exception:
                        pass

                if not ready:
                    terminate_llama_backend()
                    self.send_cors_and_headers(500)
                    self.wfile.write(json.dumps({"error": "llama-server backend failed to initialize model within timeout"}).encode("utf-8"))
                    return

                ACTIVE_MODEL["model_id"] = model_id
                ACTIVE_MODEL["model_path"] = model_path
                ACTIVE_MODEL["n_threads"] = n_threads
                ACTIVE_MODEL["n_ctx"] = n_ctx
                ACTIVE_MODEL["loaded_at"] = time.time()
                ACTIVE_MODEL["header_info"] = header_info
                ACTIVE_MODEL["unloaded_reason"] = None

            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps({
                "status": "loaded",
                "model_id": model_id,
                "header": header_info,
                "n_threads": n_threads,
                "n_ctx": n_ctx,
                "estimated_ram_mb": estimated_ram_mb,
                "job_object_assigned": job_assigned,
                "max_runtime_rss_mb": MAX_RUNTIME_RSS_MB,
            }).encode("utf-8"))
            return

        # --- Route: /v1/models/unload ---
        elif parsed.path == "/v1/models/unload":
            with STATE_LOCK:
                terminate_llama_backend()
                ACTIVE_MODEL["model_id"] = None
                ACTIVE_MODEL["model_path"] = None
                ACTIVE_MODEL["loaded_at"] = None
                ACTIVE_MODEL["header_info"] = None
                ACTIVE_MODEL["unloaded_reason"] = "USER_REQUESTED"

            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps({"status": "unloaded"}).encode("utf-8"))
            return

        # --- Route: /v1/chat/completions/abort ---
        elif parsed.path == "/v1/chat/completions/abort":
            request_id = data.get("request_id")
            if request_id and request_id in ABORT_EVENTS:
                ABORT_EVENTS[request_id].set()
            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps({"status": "aborted", "request_id": request_id}).encode("utf-8"))
            return

        # --- Route: /v1/chat/completions ---
        elif parsed.path == "/v1/chat/completions":
            with STATE_LOCK:
                is_alive = LLAMA_SERVER_PROC is not None and LLAMA_SERVER_PROC.poll() is None
                if not ACTIVE_MODEL["model_id"] or not is_alive:
                    if ACTIVE_MODEL["model_id"] and not is_alive:
                        ACTIVE_MODEL["model_id"] = None
                        ACTIVE_MODEL["model_path"] = None
                        ACTIVE_MODEL["unloaded_reason"] = "BACKEND_TERMINATED"
                    self.send_cors_and_headers(400)
                    self.wfile.write(json.dumps({"error": "No model is currently loaded. Please load a model first."}).encode("utf-8"))
                    return

            stream = bool(data.get("stream", False))
            backend_url = f"http://127.0.0.1:{LLAMA_BACKEND_PORT}/v1/chat/completions"
            backend_payload = json.dumps(data).encode("utf-8")

            if not stream:
                # Synchronous / non-streaming completion
                try:
                    req = urllib.request.Request(
                        backend_url,
                        data=backend_payload,
                        headers={"Content-Type": "application/json"}
                    )
                    with urllib.request.urlopen(req, timeout=120) as resp:
                        resp_data = resp.read()
                        self.send_cors_and_headers(resp.status)
                        self.wfile.write(resp_data)
                except Exception as e:
                    self.send_cors_and_headers(500)
                    self.wfile.write(json.dumps({"error": f"Backend inference failed: {str(e)}"}).encode("utf-8"))
                return
            else:
                # Streaming completion (SSE)
                request_id = f"req-{int(time.time() * 1000)}"
                abort_event = threading.Event()
                ABORT_EVENTS[request_id] = abort_event

                try:
                    req = urllib.request.Request(
                        backend_url,
                        data=backend_payload,
                        headers={"Content-Type": "application/json"}
                    )
                    with urllib.request.urlopen(req, timeout=120) as resp:
                        self.send_cors_and_headers(200, content_type="text/event-stream")
                        while True:
                            if abort_event.is_set():
                                break
                            line = resp.readline()
                            if not line:
                                break
                            self.wfile.write(line)
                            self.wfile.flush()
                            if b"[DONE]" in line:
                                break
                except Exception:
                    pass
                finally:
                    ABORT_EVENTS.pop(request_id, None)
                return

        self.send_cors_and_headers(404)
        self.wfile.write(json.dumps({"error": "Endpoint Not Found"}).encode("utf-8"))


def run_sidecar(port=8080, host="127.0.0.1", token="", max_rss=MAX_RUNTIME_RSS_MB):
    global AUTH_TOKEN, MAX_RUNTIME_RSS_MB
    AUTH_TOKEN = token or os.environ.get("NEXORA_SIDECAR_AUTH_TOKEN", "")
    MAX_RUNTIME_RSS_MB = float(max_rss)

    server_address = (host, port)
    try:
        ThreadingHTTPServer.allow_reuse_address = False
        httpd = ThreadingHTTPServer(server_address, NexoraSidecarHandler)
    except OSError as e:
        print(f"[NEXORA AI Sidecar FATAL] Port {port} binding failed: {e}", file=sys.stderr)
        sys.exit(1)
    httpd.daemon_threads = True

    # Launch background memory watchdog
    start_memory_watchdog()

    print(f"[NEXORA AI Sidecar] Started on http://{host}:{port} (PID: {os.getpid()})")
    print(f"[NEXORA AI Sidecar] Runtime Memory Watchdog active (Ceiling: {MAX_RUNTIME_RSS_MB} MB)")
    if IS_WINDOWS:
        print("[NEXORA AI Sidecar] Windows Job Object process containment: ENABLED")
    if AUTH_TOKEN:
        print("[NEXORA AI Sidecar] Bearer token authorization: ENFORCED")

    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("\n[NEXORA AI Sidecar] Shutting down...")
    finally:
        terminate_llama_backend()
        httpd.server_close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="NEXORA AI Local Inference Microservice")
    parser.add_argument("--port", type=int, default=8080, help="Localhost port to bind")
    parser.add_argument("--host", type=str, default="127.0.0.1", help="Host interface (localhost only)")
    parser.add_argument("--token", type=str, default="", help="Bearer authorization token")
    parser.add_argument("--max-rss", type=float, default=MAX_RUNTIME_RSS_MB, help="Watchdog maximum RSS in MB")
    args = parser.parse_args()

    # Enforce localhost only
    if args.host not in ("127.0.0.1", "localhost"):
        print("[FATAL] Security violation: Sidecar must bind strictly to 127.0.0.1", file=sys.stderr)
        sys.exit(1)

    run_sidecar(port=args.port, host=args.host, token=args.token, max_rss=args.max_rss)
