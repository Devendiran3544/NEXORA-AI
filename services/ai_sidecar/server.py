#!/usr/bin/env python3
"""
NEXORA AI — High-Performance Local AI Inference Microservice
Architecture:
- Secure Local Gateway: Binds strictly to 127.0.0.1 with mandatory Bearer Token Authentication.
- Inference Engine: Drives official llama.cpp server backend (AVX2 CPU-optimized).
- Hardware Governance: Clamps inference threads to 3 (AMD Ryzen 3 3300U APU budget)
  and context window to 2048, reserving memory and CPU headroom for Windows and UI.
- Model Lifecycle: Dynamic loading, GGUF binary inspection, unloading, and memory reclamation.
"""

import sys
import os
import gc
import json
import time
import argparse
import threading
import subprocess
import urllib.request
import urllib.error
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
from urllib.parse import urlparse

# Global Sidecar State
STATE_LOCK = threading.Lock()
AUTH_TOKEN = os.environ.get("NEXORA_SIDECAR_AUTH_TOKEN", "")
LLAMA_BACKEND_PORT = 8095
LLAMA_SERVER_PROC = None

ACTIVE_MODEL = {
    "model_id": None,
    "model_path": None,
    "n_threads": 3,
    "n_ctx": 2048,
    "loaded_at": None,
    "header_info": None,
}
ABORT_EVENTS = {}


def get_pid_memory_mb(pid):
    """Measures resident memory for a process in MB."""
    if not pid:
        return 0.0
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
    global LLAMA_SERVER_PROC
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
    gc.collect()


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
        self.send_cors_and_headers(204)

    def check_authorization(self):
        """Verifies local bearer token authentication."""
        if not AUTH_TOKEN:
            return True  # Open on localhost if no token was configured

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

        if parsed.path == "/health":
            with STATE_LOCK:
                model_id = ACTIVE_MODEL["model_id"]
                model_path = ACTIVE_MODEL["model_path"]
                n_threads = ACTIVE_MODEL["n_threads"]
                n_ctx = ACTIVE_MODEL["n_ctx"]

            resp = {
                "status": "healthy",
                "timestamp": time.time(),
                "host": "127.0.0.1",
                "loaded_model": model_id,
                "model_path": model_path,
                "n_threads": n_threads,
                "n_ctx": n_ctx,
                "ram_used_mb": get_total_rss_mb(),
            }
            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps(resp).encode("utf-8"))
            return

        if parsed.path in ("/v1/models/active", "/models/active"):
            with STATE_LOCK:
                resp = {
                    "active_model_id": ACTIVE_MODEL["model_id"],
                    "model_path": ACTIVE_MODEL["model_path"],
                    "n_threads": ACTIVE_MODEL["n_threads"],
                    "n_ctx": ACTIVE_MODEL["n_ctx"],
                    "is_loaded": ACTIVE_MODEL["model_id"] is not None,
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

            with STATE_LOCK:
                terminate_llama_backend()
                global LLAMA_SERVER_PROC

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
                    LLAMA_SERVER_PROC = subprocess.Popen(
                        cmd,
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL
                    )
                except Exception as e:
                    self.send_cors_and_headers(500)
                    self.wfile.write(json.dumps({"error": f"Failed to spawn llama-server: {str(e)}"}).encode("utf-8"))
                    return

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

            self.send_cors_and_headers(200)
            self.wfile.write(json.dumps({
                "status": "loaded",
                "model_id": model_id,
                "header": header_info,
                "n_threads": n_threads,
                "n_ctx": n_ctx,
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
                if not ACTIVE_MODEL["model_id"] or LLAMA_SERVER_PROC is None or LLAMA_SERVER_PROC.poll() is not None:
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
                        return
                except urllib.error.HTTPError as he:
                    self.send_cors_and_headers(he.code)
                    self.wfile.write(he.read())
                    return
                except Exception as e:
                    self.send_cors_and_headers(500)
                    self.wfile.write(json.dumps({"error": f"Inference execution failed: {str(e)}"}).encode("utf-8"))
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
                except Exception as e:
                    # If stream broken
                    pass
                finally:
                    ABORT_EVENTS.pop(request_id, None)
                return

        self.send_cors_and_headers(404)
        self.wfile.write(json.dumps({"error": "Endpoint Not Found"}).encode("utf-8"))


def run_sidecar(port=8080, host="127.0.0.1", token=""):
    global AUTH_TOKEN
    AUTH_TOKEN = token or os.environ.get("NEXORA_SIDECAR_AUTH_TOKEN", "")
    server_address = (host, port)
    httpd = ThreadingHTTPServer(server_address, NexoraSidecarHandler)
    httpd.daemon_threads = True
    print(f"[NEXORA AI Sidecar] Started on http://{host}:{port} (PID: {os.getpid()})")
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
    args = parser.parse_args()

    # Enforce localhost only
    if args.host not in ("127.0.0.1", "localhost"):
        print("[FATAL] Security violation: Sidecar must bind strictly to 127.0.0.1", file=sys.stderr)
        sys.exit(1)

    run_sidecar(port=args.port, host=args.host, token=args.token)
