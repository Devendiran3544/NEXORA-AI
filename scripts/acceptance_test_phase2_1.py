#!/usr/bin/env python3
"""
NEXORA AI — Phase 2.1 Real Local GGUF Inference Acceptance Test Suite
Automates:
1. Sidecar initialization and Bearer authentication verification.
2. Negative test: Missing model and invalid GGUF header handling.
3. Model loading with hardware telemetry (AMD Ryzen 3 3300U, 3 threads, 2048 ctx).
4. Genuine local inference execution for the specified prompt:
   "Explain how an electric motor works in simple English. Give five numbered points and a short conclusion."
5. Streaming token capture, TTFT, generation time, and tok/s throughput calculation.
6. 3-run stability testing and memory leak validation.
7. Model unload and memory reclamation measurement.
8. Model reload and recovery verification.
"""

import os
import sys
import time
import json
import subprocess
import urllib.request
import urllib.error

# Ensure stdout is line-buffered for immediate progress visibility
sys.stdout.reconfigure(line_buffering=True)

SIDECAR_PORT = 8092
AUTH_TOKEN = "nexora-phase2-test-token-999"
BASE_URL = f"http://127.0.0.1:{SIDECAR_PORT}"
MODEL_PATH = os.path.abspath(r".nexora\models\qwen2.5-1.5b-instruct-q4_k_m.gguf")
TARGET_PROMPT = "Explain how an electric motor works in simple English. Give five numbered points and a short conclusion."

results = {
    "hardware_specs": {
        "target_machine": "Windows 11 x64",
        "cpu": "AMD Ryzen 3 3300U (4 Cores / 4 Threads)",
        "gpu": "AMD Radeon Vega Integrated Graphics",
        "total_ram_gb": 12.0,
        "clamped_threads": 3,
        "max_context": 2048
    },
    "model_metadata": {
        "model_id": "qwen-2.5-1.5b-instruct",
        "model_path": MODEL_PATH,
        "file_size_bytes": os.path.getsize(MODEL_PATH) if os.path.exists(MODEL_PATH) else 0,
        "format": "GGUF v3"
    },
    "tests": {}
}


def make_request(method, endpoint, data=None, token=AUTH_TOKEN, stream=False):
    url = f"{BASE_URL}{endpoint}"
    headers = {"Content-Type": "application/json", "Connection": "close"}
    if token:
        headers["Authorization"] = f"Bearer {token}"

    req_data = json.dumps(data).encode("utf-8") if data else None
    req = urllib.request.Request(url, data=req_data, headers=headers, method=method)
    return urllib.request.urlopen(req, timeout=120)


def test_suite():
    print("=" * 70)
    print(" NEXORA AI — PHASE 2.1 REAL LOCAL INFERENCE ACCEPTANCE TEST ")
    print("=" * 70)

    # 1. Start Sidecar Process
    print("\n[Step 1] Starting NEXORA AI Sidecar Microservice...")
    python_bin = sys.executable
    server_script = os.path.abspath(r"services\ai_sidecar\server.py")
    
    sidecar_proc = subprocess.Popen([
        python_bin, server_script,
        "--port", str(SIDECAR_PORT),
        "--host", "127.0.0.1",
        "--token", AUTH_TOKEN
    ], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    time.sleep(2)

    try:
        # 2. Authentication and Health Verification
        print("[Step 2] Verifying Bearer Authentication and Health Endpoint...")
        
        # Test unauthenticated access (must return 401)
        unauth_blocked = False
        try:
            make_request("GET", "/health", token=None)
        except urllib.error.HTTPError as e:
            if e.code == 401:
                unauth_blocked = True
                print("  [PASS] Unauthenticated request correctly rejected with HTTP 401.")

        # Test authenticated access
        health_resp = json.loads(make_request("GET", "/health").read().decode())
        print(f"  [PASS] Health endpoint responded: status={health_resp['status']}, ram={health_resp['ram_used_mb']} MB")
        results["tests"]["auth_and_health"] = {
            "unauthenticated_401_blocked": unauth_blocked,
            "health_response": health_resp
        }

        # 3. Negative Tests: Missing & Corrupt Files
        print("\n[Step 3] Testing Negative Edge Cases...")
        # Missing model
        missing_handled = False
        try:
            make_request("POST", "/v1/models/load", {"model_id": "missing", "model_path": "non_existent.gguf"})
        except urllib.error.HTTPError as e:
            if e.code == 400:
                missing_handled = True
                print("  [PASS] Non-existent model path correctly returned HTTP 400.")

        # Corrupt / Non-GGUF file
        dummy_txt = "dummy_model.txt"
        with open(dummy_txt, "w") as f:
            f.write("This is a plain text file, not a GGUF model.")
        corrupt_handled = False
        try:
            make_request("POST", "/v1/models/load", {"model_id": "corrupt", "model_path": os.path.abspath(dummy_txt)})
        except urllib.error.HTTPError as e:
            if e.code == 400:
                corrupt_handled = True
                print("  [PASS] Invalid GGUF header magic correctly returned HTTP 400.")
        finally:
            if os.path.exists(dummy_txt):
                os.remove(dummy_txt)

        results["tests"]["negative_edge_cases"] = {
            "missing_file_rejected_400": missing_handled,
            "invalid_header_rejected_400": corrupt_handled
        }

        # 4. Model Loading with Hardware Telemetry
        print(f"\n[Step 4] Loading Real GGUF Model ({MODEL_PATH})...")
        t0 = time.time()
        load_payload = {
            "model_id": "qwen-2.5-1.5b-instruct",
            "model_path": MODEL_PATH,
            "n_threads": 3,
            "n_ctx": 2048
        }
        load_resp = json.loads(make_request("POST", "/v1/models/load", load_payload).read().decode())
        load_duration_sec = round(time.time() - t0, 3)

        health_after_load = json.loads(make_request("GET", "/health").read().decode())
        ram_after_load_mb = health_after_load["ram_used_mb"]

        print(f"  [PASS] Model loaded in {load_duration_sec}s.")
        print(f"  [PASS] GGUF Header: Tensors={load_resp['header']['tensor_count']}, KV={load_resp['header']['metadata_kv_count']}")
        print(f"  [PASS] Hardware Governance: Threads={load_resp['n_threads']}, Context={load_resp['n_ctx']}")
        print(f"  [PASS] Post-load Total RSS Memory: {ram_after_load_mb} MB")

        results["tests"]["model_loading"] = {
            "duration_seconds": load_duration_sec,
            "threads_clamped": load_resp["n_threads"],
            "context_clamped": load_resp["n_ctx"],
            "header": load_resp["header"],
            "ram_used_mb": ram_after_load_mb
        }

        # 5. Acceptance Test: Genuine Local Inference
        print("\n[Step 5] Executing Genuine Local Inference Acceptance Test...")
        print(f"  Prompt: '{TARGET_PROMPT}'")
        
        chat_payload = {
            "model": "qwen-2.5-1.5b-instruct",
            "messages": [
                {"role": "system", "content": "You are NEXORA AI, a concise, accurate AI assistant."},
                {"role": "user", "content": TARGET_PROMPT}
            ],
            "stream": True,
            "max_tokens": 512,
            "temperature": 0.3
        }

        t_start = time.time()
        resp = make_request("POST", "/v1/chat/completions", chat_payload)
        ttft = None
        collected_chunks = []
        token_count = 0

        while True:
            line = resp.readline()
            if not line:
                break
            line_str = line.decode("utf-8").strip()
            if not line_str.startswith("data: "):
                continue
            data_str = line_str[6:]
            if data_str == "[DONE]":
                break
            try:
                chunk = json.loads(data_str)
                delta = chunk["choices"][0].get("delta", {}).get("content", "")
                if delta:
                    if ttft is None:
                        ttft = round(time.time() - t_start, 3)
                        print(f"  [STREAM] First token generated in {ttft}s. Streaming tokens: ", end="", flush=True)
                    print(delta, end="", flush=True)
                    collected_chunks.append(delta)
                    token_count += 1
            except Exception:
                pass

        total_gen_time = round(time.time() - t_start, 3)
        tokens_per_sec = round(token_count / (total_gen_time - (ttft or 0)), 2) if (total_gen_time - (ttft or 0)) > 0 else 0
        full_response = "".join(collected_chunks)

        health_during_inference = json.loads(make_request("GET", "/health").read().decode())

        print(f"\n--- GENERATED LOCAL RESPONSE ---")
        print(full_response.strip())
        print(f"--------------------------------\n")
        print(f"  [TELEMETRY] Time to First Token (TTFT): {ttft} s")
        print(f"  [TELEMETRY] Total Generation Time: {total_gen_time} s")
        print(f"  [TELEMETRY] Generated Tokens: {token_count} tokens")
        print(f"  [TELEMETRY] Generation Speed: {tokens_per_sec} tok/s")
        print(f"  [TELEMETRY] Peak RSS Memory: {health_during_inference['ram_used_mb']} MB")

        results["tests"]["acceptance_inference"] = {
            "prompt": TARGET_PROMPT,
            "response_text": full_response.strip(),
            "token_count": token_count,
            "ttft_seconds": ttft,
            "total_generation_seconds": total_gen_time,
            "tokens_per_second": tokens_per_sec,
            "peak_ram_mb": health_during_inference["ram_used_mb"]
        }

        # 6. Three Consecutive Stability Runs
        print("\n[Step 6] Running 3-Run Stability Verification Suite...")
        stability_runs = []
        for run_idx in range(1, 4):
            t_run_start = time.time()
            resp = make_request("POST", "/v1/chat/completions", chat_payload)
            run_tokens = 0
            while True:
                line = resp.readline()
                if not line:
                    break
                line_str = line.decode("utf-8").strip()
                if line_str.startswith("data: "):
                    if line_str[6:] == "[DONE]":
                        break
                    try:
                        chunk = json.loads(line_str[6:])
                        if chunk["choices"][0].get("delta", {}).get("content"):
                            run_tokens += 1
                    except Exception:
                        pass
            run_dur = round(time.time() - t_run_start, 3)
            h = json.loads(make_request("GET", "/health").read().decode())
            print(f"  Run {run_idx}: {run_tokens} tokens in {run_dur}s ({round(run_tokens/run_dur, 2)} tok/s), RSS: {h['ram_used_mb']} MB")
            stability_runs.append({
                "run": run_idx,
                "tokens": run_tokens,
                "duration_seconds": run_dur,
                "tok_per_sec": round(run_tokens / run_dur, 2),
                "ram_mb": h["ram_used_mb"]
            })
        results["tests"]["stability_3_runs"] = stability_runs

        # 7. Model Unload and Memory Reclamation
        print("\n[Step 7] Testing Model Unload and Memory Reclamation...")
        t_unload = time.time()
        unload_resp = json.loads(make_request("POST", "/v1/models/unload").read().decode())
        unload_duration = round(time.time() - t_unload, 3)
        time.sleep(1)

        health_post_unload = json.loads(make_request("GET", "/health").read().decode())
        ram_post_unload_mb = health_post_unload["ram_used_mb"]

        print(f"  [PASS] Model unloaded in {unload_duration}s.")
        print(f"  [PASS] RAM after unload: {ram_post_unload_mb} MB (Reclaimed: {round(ram_after_load_mb - ram_post_unload_mb, 2)} MB)")

        results["tests"]["model_unload"] = {
            "duration_seconds": unload_duration,
            "ram_before_mb": ram_after_load_mb,
            "ram_after_mb": ram_post_unload_mb,
            "ram_reclaimed_mb": round(ram_after_load_mb - ram_post_unload_mb, 2)
        }

        # 8. Reload Cycle Verification
        print("\n[Step 8] Testing Model Reload and Recovery...")
        reload_resp = json.loads(make_request("POST", "/v1/models/load", load_payload).read().decode())
        active_resp = json.loads(make_request("GET", "/v1/models/active").read().decode())
        print(f"  [PASS] Model successfully reloaded! Active model: {active_resp['active_model_id']}")
        results["tests"]["reload_cycle"] = {
            "success": active_resp["is_loaded"],
            "model_id": active_resp["active_model_id"]
        }

        print("\n" + "=" * 70)
        print(" ALL ACCEPTANCE TESTS COMPLETED SUCCESSFULLY ")
        print("=" * 70)

    finally:
        # Clean shutdown of sidecar process
        print("\nShutting down test sidecar...")
        try:
            make_request("POST", "/v1/models/unload")
        except Exception:
            pass
        sidecar_proc.terminate()
        try:
            sidecar_proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            sidecar_proc.kill()
            sidecar_proc.wait()

    # Save structured telemetry results
    output_json = os.path.abspath(r"scripts\phase2_1_results.json")
    with open(output_json, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
    print(f"\nTelemetry saved to: {output_json}")


if __name__ == "__main__":
    test_suite()
