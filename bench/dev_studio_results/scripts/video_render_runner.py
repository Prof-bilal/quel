#!/usr/bin/env python3
"""Run the compiled offline video harness with PSS sampling and save metrics."""
import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import pss_tree  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.dirname(HERE)
HARNESS = os.path.join(RESULTS, "work", "video_bench")
HERO = os.path.join(RESULTS, "images", "concept2_cloudflare_diagram_warm.png")
EMBLEM = os.path.join(RESULTS, "images", "concept1_mascot_1x1.svg")


def sample_tree_pss(root_pid):
    total = 0.0
    pids = [root_pid]
    try:
        children = subprocess.check_output(
            ["pgrep", "-P", str(root_pid)], text=True, stderr=subprocess.DEVNULL
        ).split()
        pids += [int(x) for x in children]
    except Exception:
        pass
    for pid in pids:
        try:
            for line in open(f"/proc/{pid}/smaps_rollup"):
                if line.startswith("Pss:"):
                    total += int(line.split()[1]) / 1024.0
        except Exception:
            pass
    return total


def run(mode, label):
    out_root = os.path.join(RESULTS, "videos", mode)
    os.makedirs(out_root, exist_ok=True)
    t0 = time.monotonic()
    proc = subprocess.Popen(
        [HARNESS, mode, out_root, HERO, EMBLEM],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    peak = 0.0
    while proc.poll() is None:
        peak = max(peak, sample_tree_pss(proc.pid))
        time.sleep(0.03)
    out, err = proc.communicate()
    elapsed = time.monotonic() - t0
    meta = {
        "label": label,
        "mode": mode,
        "exit_code": proc.returncode,
        "wall_s": round(elapsed, 3),
        "peak_pss_mib": round(peak, 2),
        "stdout": out,
        "stderr": err,
    }
    parsed = {}
    for line in out.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            parsed[k] = v
    meta["parsed"] = parsed
    mp4 = parsed.get("FINAL_MP4")
    if mp4 and os.path.exists(mp4):
        probe = subprocess.check_output(
            [
                "ffprobe", "-v", "error", "-show_entries",
                "format=duration,size,bit_rate,format_name:stream=index,codec_type,codec_name,width,height,r_frame_rate,pix_fmt",
                "-of", "json", mp4,
            ],
            text=True,
        )
        meta["ffprobe"] = json.loads(probe)
        meta["mp4_size"] = os.path.getsize(mp4)
    return meta


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "tech"
    label = sys.argv[2] if len(sys.argv) > 2 else f"{mode}-cold"
    meta = run(mode, label)
    out_path = os.path.join(RESULTS, "logs", f"video-render-{label}.json")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w") as f:
        json.dump(meta, f, indent=2)
    print(json.dumps({k: v for k, v in meta.items() if k not in ("stdout", "stderr")}, indent=2))
    if meta["exit_code"] != 0:
        print("STDERR:", meta["stderr"][-3000:])
        sys.exit(meta["exit_code"])
