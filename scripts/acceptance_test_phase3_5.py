#!/usr/bin/env python3
"""
NEXORA AI — Phase 3.5 Barge-In & Voice Conversation Infrastructure Acceptance Suite
Target Hardware: Windows 11 x64 | AMD Ryzen 3 3300U (4 Cores / 4 Threads, 12 GB RAM)

Clearly distinguishes:
  1. Automated Rust Formatting, Strict Clippy (-D warnings) & Full Workspace Unit Suites
  2. Automated TypeScript Typecheck, Vitest UI/Store Tests & Vite Production Build
  3. Live Hardware Barge-In Integration (Real WASAPI Mic + Windows OneCore CPAL Playback + Cancellation Latency)
  4. Real Offline Interruption STT Decode (OneCore -> 16kHz Resample -> whisper-server.exe if present)
  5. Privacy, Permission Guard, Audio-Buffer Persistence & Cloud-Fallback Prevention Audit
"""

import json
import os
import re
import subprocess
import sys
import time

sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)


def run_cmd(cmd, env=None, shell=False):
    t0 = time.perf_counter()
    res = subprocess.run(
        cmd,
        env=env,
        shell=shell,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return res.returncode, res.stdout, res.stderr, time.perf_counter() - t0


def get_cargo_env():
    env = os.environ.copy()
    cargo_bin = os.path.join(env.get("USERPROFILE", ""), ".cargo", "bin")
    env["PATH"] = f"{cargo_bin};{env.get('PATH', '')}"
    return env


def verify_privacy_and_architecture():
    repo_root = os.path.abspath(".")
    banned_audio_exts = (".wav", ".mp3", ".ogg", ".flac", ".aac", ".m4a")
    leaked_audio_files = []
    for root, dirs, files in os.walk(repo_root):
        dirs[:] = [
            d
            for d in dirs
            if d not in ("target", "node_modules", ".git", ".nexora", "dist", "tests")
        ]
        for fname in files:
            if fname.lower().endswith(banned_audio_exts):
                leaked_audio_files.append(os.path.relpath(os.path.join(root, fname), repo_root))

    cloud_patterns = [
        "api.openai.com",
        "api.elevenlabs.io",
        "texttospeech.googleapis.com",
        "tts.speech.microsoft.com",
        "speech.googleapis.com",
        "api.deepgram.com",
        "api.assemblyai.com",
    ]
    cloud_hits = []
    for target in [
        "crates/nexora-voice/src/barge_in.rs",
        "crates/nexora-voice/src/conversation.rs",
        "crates/nexora-voice/src/manager.rs",
        "apps/desktop/src-tauri/src/commands.rs",
    ]:
        with open(target, "r", encoding="utf-8") as f:
            txt = f.read()
        for pat in cloud_patterns:
            if pat in txt:
                cloud_hits.append(f"{target}:{pat}")

    with open("apps/desktop/src-tauri/src/commands.rs", "r", encoding="utf-8") as f:
        cmd_src = f.read()
    has_permission_checks = all(
        fn in cmd_src and "check_tts_permissions" in cmd_src.split(fn, 1)[1][:400]
        for fn in [
            "conversation_start",
            "conversation_stop",
            "conversation_interrupt",
            "conversation_update_barge_in_config",
        ]
    )

    with open("apps/desktop/src-tauri/src/main.rs", "r", encoding="utf-8") as f:
        main_src = f.read()
    single_unified_sink = "conversation_manager.ensure_started().await" in main_src and "voice_manager.set_utterance_sink(Some(stt_sink))" not in main_src

    with open("crates/nexora-voice/src/conversation.rs", "r", encoding="utf-8") as f:
        conv_src = f.read()
    no_auto_llm_or_wakeword = (
        "AiOrchestrator" not in conv_src
        and "send_ai_prompt" not in conv_src
        and "wake_word" not in conv_src
    )

    return {
        "zero_persistent_audio_files_in_repo": len(leaked_audio_files) == 0,
        "leaked_audio_files": leaked_audio_files,
        "zero_cloud_voice_endpoints": len(cloud_hits) == 0,
        "cloud_hits": cloud_hits,
        "capability_permission_guards_present": has_permission_checks,
        "single_unified_utterance_sink_no_duplication": single_unified_sink,
        "no_auto_llm_or_wakeword": no_auto_llm_or_wakeword,
        "passed": (
            len(leaked_audio_files) == 0
            and len(cloud_hits) == 0
            and has_permission_checks
            and single_unified_sink
            and no_auto_llm_or_wakeword
        ),
    }


def parse_barge_in_hardware_output(output):
    mics = []
    for m in re.finditer(
        r"^\s*-\s+mic='([^']+)'\s+default=(true|false)\s+sr=(\d+)Hz\s+ch=(\d+)",
        output,
        re.MULTILINE,
    ):
        mics.append(
            {
                "name": m.group(1),
                "is_default": m.group(2) == "true",
                "sample_rate": int(m.group(3)),
                "channels": int(m.group(4)),
            }
        )

    out_dev = re.search(r"Output device:\s+(.+?)\s+available=(true|false)", output)
    cycles = []
    for m in re.finditer(
        r"Cycle\s+(\d+):\s+TTS cancelled cleanly in (\d+)ms\s+\(reported=(\d+)ms,\s+state=([^,]+),\s+audio=([^,]+),\s+suppressed=(\d+)\)",
        output,
    ):
        cycles.append(
            {
                "cycle": int(m.group(1)),
                "observed_cancel_ms": int(m.group(2)),
                "reported_cancel_ms": int(m.group(3)),
                "post_state": m.group(4).strip(),
                "audio_state": m.group(5).strip(),
                "false_triggers_suppressed": int(m.group(6)),
            }
        )

    whisper_match = re.search(
        r"Real OneCore->16kHz->Whisper interruption STT result:\s+text=(.+?)\s+lang=(\S+)\s+inf=(\d+)ms\s+local=(true|false)",
        output,
    )

    return {
        "input_devices": mics,
        "output_device": out_dev.group(1) if out_dev else "unknown",
        "output_available": out_dev.group(2) == "true" if out_dev else False,
        "barge_in_cycles": cycles,
        "max_cancel_latency_ms": max((c["observed_cancel_ms"] for c in cycles), default=None),
        "whisper_interruption_stt": (
            {
                "text": whisper_match.group(1),
                "language": whisper_match.group(2),
                "inference_ms": int(whisper_match.group(3)),
                "is_local": whisper_match.group(4) == "true",
            }
            if whisper_match
            else None
        ),
    }


def main():
    print("=" * 74)
    print(" NEXORA AI — PHASE 3.5 BARGE-IN & VOICE CONVERSATION ACCEPTANCE SUITE ")
    print(" Target: Windows 11 x64 | AMD Ryzen 3 3300U | 12 GB RAM ")
    print("=" * 74)

    env = get_cargo_env()
    report = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "phase": "3.5",
        "description": "Barge-In & Voice Conversation Infrastructure",
        "automated_checks": {},
        "hardware_barge_in_verification": {},
        "privacy_and_architecture": {},
    }

    print("\n[1/7] Checking Rust workspace formatting (`cargo fmt --all -- --check`)...")
    rc_fmt, _, err_fmt, dt_fmt = run_cmd(["cargo", "fmt", "--all", "--", "--check"], env=env)
    report["automated_checks"]["cargo_fmt"] = {"passed": rc_fmt == 0, "duration_s": round(dt_fmt, 2)}
    print(f"  -> exit={rc_fmt} ({dt_fmt:.2f}s)")
    if rc_fmt != 0:
        print(err_fmt[:1000])

    print("\n[2/7] Running Cargo Clippy (`--workspace --all-targets -- -D warnings`)...")
    rc_clippy, _, err_clippy, dt_clippy = run_cmd(
        ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], env=env
    )
    report["automated_checks"]["cargo_clippy"] = {"passed": rc_clippy == 0, "duration_s": round(dt_clippy, 2)}
    print(f"  -> exit={rc_clippy} ({dt_clippy:.2f}s)")
    if rc_clippy != 0:
        print(err_clippy[-1500:])

    print("\n[3/7] Running full Cargo workspace tests (`cargo test --workspace`)...")
    rc_test, out_test, err_test, dt_test = run_cmd(
        ["cargo", "test", "--workspace", "--", "--test-threads=1"], env=env
    )
    passed_counts = [int(x) for x in re.findall(r"test result: ok\. (\d+) passed", out_test)]
    ignored_counts = [int(x) for x in re.findall(r"test result: (?:ok|FAILED)\. \d+ passed; \d+ failed; (\d+) ignored", out_test)]
    report["automated_checks"]["cargo_test_workspace"] = {
        "passed": rc_test == 0,
        "duration_s": round(dt_test, 2),
        "total_passed_tests": sum(passed_counts),
        "total_ignored_tests": sum(ignored_counts),
        "test_suites_count": len(passed_counts),
    }
    print(
        f"  -> exit={rc_test} ({dt_test:.2f}s), passed={sum(passed_counts)} across {len(passed_counts)} test binaries (ignored={sum(ignored_counts)})"
    )
    if rc_test != 0:
        print(out_test[-1500:])
        print(err_test[-1000:])

    print("\n[4/7] Running Hardware Barge-In & Rapid Cancellation Integration Tests...")
    rc_hw, out_hw, err_hw, dt_hw = run_cmd(
        [
            "cargo",
            "test",
            "--package",
            "nexora-voice",
            "--test",
            "barge_in_integration",
            "--offline",
            "--",
            "--nocapture",
            "--test-threads=1",
        ],
        env=env,
    )
    parsed_hw = parse_barge_in_hardware_output(out_hw + "\n" + err_hw)
    parsed_hw["passed"] = rc_hw == 0
    parsed_hw["duration_s"] = round(dt_hw, 2)
    report["hardware_barge_in_verification"] = parsed_hw
    print(
        f"  -> exit={rc_hw} ({dt_hw:.2f}s), mics={len(parsed_hw['input_devices'])}, cycles={len(parsed_hw['barge_in_cycles'])}, max_cancel_ms={parsed_hw['max_cancel_latency_ms']}"
    )
    if rc_hw != 0:
        print(out_hw[-1500:])
        print(err_hw[-1000:])

    print("\n[5/7] Running Frontend TypeScript check (`npm run typecheck`)...")
    rc_tc, out_tc, err_tc, dt_tc = run_cmd("npm run typecheck", shell=True)
    report["automated_checks"]["npm_typecheck"] = {"passed": rc_tc == 0, "duration_s": round(dt_tc, 2)}
    print(f"  -> exit={rc_tc} ({dt_tc:.2f}s)")
    if rc_tc != 0:
        print(out_tc[-1000:])
        print(err_tc[-1000:])

    print("\n[6/7] Running Frontend Vitest Suite & Desktop Production Build...")
    rc_vt, out_vt, err_vt, dt_vt = run_cmd("npm run test --workspace=@nexora/desktop", shell=True)
    vt_passed = [int(x) for x in re.findall(r"Tests\s+(\d+)\s+passed", out_vt)]
    report["automated_checks"]["vitest_desktop"] = {
        "passed": rc_vt == 0,
        "duration_s": round(dt_vt, 2),
        "total_passed_tests": vt_passed[0] if vt_passed else None,
    }
    print(f"  -> vitest exit={rc_vt} ({dt_vt:.2f}s)")
    if rc_vt != 0:
        print(out_vt[-1200:])
        print(err_vt[-1000:])

    rc_bd, out_bd, err_bd, dt_bd = run_cmd("npm run build", shell=True)
    report["automated_checks"]["npm_build"] = {"passed": rc_bd == 0, "duration_s": round(dt_bd, 2)}
    print(f"  -> build exit={rc_bd} ({dt_bd:.2f}s)")
    if rc_bd != 0:
        print(out_bd[-1000:])
        print(err_bd[-1000:])

    print("\n[7/7] Verifying Privacy, Security & Architecture Boundaries...")
    privacy = verify_privacy_and_architecture()
    report["privacy_and_architecture"] = privacy
    print(f"  -> privacy & boundaries passed={privacy['passed']}")

    all_ok = (
        rc_fmt == 0
        and rc_clippy == 0
        and rc_test == 0
        and rc_hw == 0
        and rc_tc == 0
        and rc_vt == 0
        and rc_bd == 0
        and privacy["passed"]
    )
    report["overall_result"] = "PASS" if all_ok else "FAIL"

    os.makedirs("scripts", exist_ok=True)
    with open("scripts/phase3_5_results.json", "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2, ensure_ascii=False)

    print("\n" + "=" * 74)
    print(f" PHASE 3.5 OVERALL RESULT: {report['overall_result']} ")
    print("=" * 74)
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
