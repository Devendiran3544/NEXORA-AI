#!/usr/bin/env python3
"""
NEXORA AI — Phase 3.4 Offline Text-to-Speech (TTS) Acceptance Test Suite
Target Hardware: Windows 11 x64 | AMD Ryzen 3 3300U (4 Cores, 12 GB RAM)

Clearly distinguishes:
  1. Automated Rust Unit, Resource Governance & Workspace Tests
  2. Automated TypeScript, Vite Build & Vitest Frontend UI/IPC Tests
  3. Real Windows OneCore In-Memory Synthesis Benchmarks (English + Tamil)
  4. Real Physical CPAL/WASAPI Audio Playback Lifecycle (Speak, Pause, Resume, Stop)
  5. Privacy, Zero Cloud Egress & Zero Disk Audio Persistence Checks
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


def verify_privacy_and_security():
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

    # Check source files for any cloud TTS endpoint
    cloud_tts_patterns = [
        "api.elevenlabs.io",
        "texttospeech.googleapis.com",
        "tts.speech.microsoft.com",
        "polly.",
        "/v1/audio/speech",
    ]
    cloud_hits = []
    for target in [
        "crates/nexora-voice/src/tts.rs",
        "crates/nexora-voice/src/tts_playback.rs",
        "apps/desktop/src-tauri/src/commands.rs",
    ]:
        with open(target, "r", encoding="utf-8") as f:
            content = f.read()
        for pat in cloud_tts_patterns:
            if pat in content:
                cloud_hits.append(f"{target}:{pat}")

    # Verify VoiceAudioIo permission guard and non-plaintext audit log in commands.rs
    with open("apps/desktop/src-tauri/src/commands.rs", "r", encoding="utf-8") as f:
        cmd_src = f.read()
    has_permission_guard = "check_tts_permissions" in cmd_src and "Capability::VoiceAudioIo" in cmd_src
    tts_speak_section = cmd_src.split("pub async fn tts_speak", 1)[1].split("pub async fn tts_stop", 1)[0]
    logs_metadata_only = (
        '\\"chars\\"' in tts_speak_section
        and "char_count" in tts_speak_section
        and "req.text" not in tts_speak_section
        and '"TTS_SPEAK"' in tts_speak_section
    )

    # Verify Vitest test confirms no automatic AI response TTS triggering
    with open("apps/desktop/src/store/useAppStore.ts", "r", encoding="utf-8") as f:
        store_src = f.read()
    send_msg_block = store_src.split("sendMessage:", 1)[1].split("stopGeneration:", 1)[0]
    no_auto_tts_in_chat = "speakTts" not in send_msg_block and "speakText" not in send_msg_block

    return {
        "zero_persistent_audio_files_in_src": len(leaked_audio_files) == 0,
        "leaked_audio_files": leaked_audio_files,
        "zero_cloud_tts_endpoints": len(cloud_hits) == 0,
        "cloud_hits": cloud_hits,
        "permission_guard_present": has_permission_guard,
        "audit_metadata_only_no_plaintext": logs_metadata_only,
        "no_automatic_ai_reply_tts": no_auto_tts_in_chat,
        "passed": (
            len(leaked_audio_files) == 0
            and len(cloud_hits) == 0
            and has_permission_guard
            and logs_metadata_only
            and no_auto_tts_in_chat
        ),
    }


def parse_tts_hardware_output(output):
    voices = []
    for m in re.finditer(
        r"^\s*-\s+([^|\r\n]+)\|\s*lang=([^|]+)\|\s*gender=([^|]+)\|\s*engine=([^|]+)\|\s*en=(true|false)\s+ta=(true|false)\s*\|\s*id=(.+)$",
        output,
        re.MULTILINE,
    ):
        voices.append(
            {
                "name": m.group(1).strip(),
                "language": m.group(2).strip(),
                "gender": m.group(3).strip(),
                "engine": m.group(4).strip(),
                "is_english": m.group(5) == "true",
                "is_tamil": m.group(6) == "true",
                "id": m.group(7).strip(),
            }
        )

    benchmarks = []
    for m in re.finditer(
        r"\[([^\]]+)\]\s+voice='([^']+)'\s+synth=(\d+)ms\s+audio=(\d+)ms\s+sr=(\d+)Hz\s+ch=(\d+)\s+samples=(\d+)\s+peak=(\d+)\s+rms=([-\d.]+)\s+dBFS",
        output,
    ):
        benchmarks.append(
            {
                "case": m.group(1),
                "voice": m.group(2),
                "synth_ms": int(m.group(3)),
                "audio_ms": int(m.group(4)),
                "sample_rate": int(m.group(5)),
                "channels": int(m.group(6)),
                "samples": int(m.group(7)),
                "peak_i16": int(m.group(8)),
                "rms_dbfs": float(m.group(9)),
            }
        )

    device_match = re.search(
        r"device='([^']+)'\s+available=(true|false)\s+voices=(\d+)\s+en=(true|false)\s+ta=(true|false)",
        output,
    )
    stop_match = re.search(r"utt2 mid-utterance stop completed in (\d+)ms", output)
    utt1_match = re.search(r"utt1 completed cleanly: synth=(\d+)ms duration=(\d+)ms", output)

    return {
        "voices_enumerated": voices,
        "synthesis_benchmarks": benchmarks,
        "output_device": device_match.group(1) if device_match else "unknown",
        "output_available": device_match.group(2) == "true" if device_match else False,
        "utt1_playback": (
            {"synth_ms": int(utt1_match.group(1)), "duration_ms": int(utt1_match.group(2))}
            if utt1_match
            else None
        ),
        "mid_utterance_stop_ms": int(stop_match.group(1)) if stop_match else None,
    }


def main():
    print("=" * 74)
    print(" NEXORA AI — PHASE 3.4 OFFLINE TEXT-TO-SPEECH ACCEPTANCE SUITE ")
    print(" Target: Windows 11 x64 | AMD Ryzen 3 3300U | 12 GB RAM ")
    print("=" * 74)

    env = get_cargo_env()
    report = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "phase": "3.4",
        "description": "Offline Text-to-Speech (Windows OneCore + CPAL Audio Output)",
        "automated_checks": {},
        "hardware_synthesis_and_playback": {},
        "privacy_and_security": {},
    }

    print("\n[1/7] Checking Rust workspace formatting (`cargo fmt --all -- --check`)...")
    rc_fmt, _, err_fmt, dt_fmt = run_cmd(["cargo", "fmt", "--all", "--", "--check"], env=env)
    report["automated_checks"]["cargo_fmt"] = {"passed": rc_fmt == 0, "duration_s": round(dt_fmt, 2)}
    print(f"  -> exit={rc_fmt} ({dt_fmt:.2f}s)")
    if rc_fmt != 0:
        print(err_fmt[:1000])

    print("\n[2/7] Running Cargo Clippy (`--workspace --all-targets -- -D warnings`)...")
    rc_clippy, out_clippy, err_clippy, dt_clippy = run_cmd(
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

    print("\n[4/7] Running Real Windows OneCore + CPAL Hardware Integration Tests...")
    rc_hw, out_hw, err_hw, dt_hw = run_cmd(
        [
            "cargo",
            "test",
            "--package",
            "nexora-voice",
            "--test",
            "tts_integration",
            "--offline",
            "--",
            "--nocapture",
            "--test-threads=1",
        ],
        env=env,
    )
    parsed_hw = parse_tts_hardware_output(out_hw + "\n" + err_hw)
    parsed_hw["passed"] = rc_hw == 0
    parsed_hw["duration_s"] = round(dt_hw, 2)
    report["hardware_synthesis_and_playback"] = parsed_hw
    print(f"  -> exit={rc_hw} ({dt_hw:.2f}s), voices={len(parsed_hw['voices_enumerated'])}, benchmarks={len(parsed_hw['synthesis_benchmarks'])}")

    print("\n[5/7] Running Frontend TypeScript check (`npm run typecheck`)...")
    rc_tc, out_tc, err_tc, dt_tc = run_cmd("npm run typecheck", shell=True)
    report["automated_checks"]["npm_typecheck"] = {"passed": rc_tc == 0, "duration_s": round(dt_tc, 2)}
    print(f"  -> exit={rc_tc} ({dt_tc:.2f}s)")
    if rc_tc != 0:
        print(out_tc[-1000:])
        print(err_tc[-1000:])

    print("\n[6/7] Running Frontend Vitest Suite & Desktop Build...")
    rc_vt, out_vt, err_vt, dt_vt = run_cmd("npm run test --workspace=@nexora/desktop", shell=True)
    report["automated_checks"]["vitest_desktop"] = {"passed": rc_vt == 0, "duration_s": round(dt_vt, 2)}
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

    print("\n[7/7] Verifying Privacy, Permission Guards & Zero Cloud TTS Egress...")
    privacy = verify_privacy_and_security()
    report["privacy_and_security"] = privacy
    print(f"  -> privacy passed={privacy['passed']}")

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
    with open("scripts/phase3_4_results.json", "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2, ensure_ascii=False)

    print("\n" + "=" * 74)
    print(f" PHASE 3.4 OVERALL RESULT: {report['overall_result']} ")
    print("=" * 74)
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
