#!/usr/bin/env python3
"""Write or verify locked benchmark environment metadata (meta.json)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path


def run(cmd: list[str]) -> str:
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=20)
        return (r.stdout or r.stderr).strip()
    except Exception as e:  # noqa: BLE001
        return f"error: {e}"


def main() -> int:
    out = Path(sys.argv[1])
    oc_ver, runs, gap, model, prompt, timeout = sys.argv[2:8]
    meta_path = out / "meta.json"

    cpu = next((l.split(":", 1)[1].strip()
                for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.startswith("model name")), "")
    mem_kib = 0
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemTotal:"):
            mem_kib = int(line.split()[1])
    os_rel = {}
    for line in Path("/etc/os-release").read_text().splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            os_rel[k] = v.strip().strip('"')
    commit = run(["git", "rev-parse", "HEAD"])
    commit_short = run(["git", "rev-parse", "--short", "HEAD"])
    warden_path = shutil.which("warden") or ""
    warden_ver = run(["warden", "version"]) if warden_path else "missing"
    warden_stat = ""
    if warden_path:
        try:
            st = os.stat(warden_path)
            warden_stat = time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(st.st_mtime))
        except OSError:
            pass
    machine = (f"{cpu} / {os.cpu_count()} vCPU / {mem_kib / 1024 / 1024:.1f} GiB RAM / "
               f"{os.uname().sysname} {os.uname().release} / {os_rel.get('PRETTY_NAME', '')}")
    meta = {
        "date": time.strftime("%Y-%m-%d"),
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "host": {
            "cpu_model": cpu,
            "cpus": os.cpu_count(),
            "mem_total_kib": mem_kib,
            "mem_total_gib": round(mem_kib / 1024 / 1024, 2),
            "kernel": os.uname().release,
            "distro": os_rel.get("PRETTY_NAME", ""),
            "os_release": os_rel,
            "hostname": os.uname().nodename,
        },
        "machine": machine,
        "commit": commit,
        "commit_short": commit_short,
        "tools": {
            "opencode_path": shutil.which("opencode"),
            "opencode_version": oc_ver,
            "warden_path": warden_path,
            "warden_version": warden_ver,
            "warden_mtime": warden_stat,
            "warden_doctor_ready": "Status: READY" in run(["warden", "doctor"]),
            "WARDEN_AUDIT_TRACE": os.environ.get("WARDEN_AUDIT_TRACE"),
        },
        "run": {
            "model": model,
            "prompt": prompt,
            "timeout_s": int(timeout),
            "runs_per_condition": int(runs),
            "cooldown_s": int(gap),
        },
    }
    if meta_path.is_file():
        old = json.loads(meta_path.read_text())
        old_ver = old.get("tools", {}).get("opencode_version")
        if old_ver and old_ver != oc_ver:
            print(f"ERROR: opencode version drift: meta.json has {old_ver}, "
                  f"current is {oc_ver}", file=sys.stderr)
            return 3
        old_commit = old.get("commit")
        if old_commit and old_commit != commit:
            print(f"ERROR: quel commit drift: meta.json has {old_commit}, "
                  f"current is {commit}", file=sys.stderr)
            return 3
        print(f"meta.json verified: opencode={oc_ver} commit={commit_short}")
    else:
        meta_path.write_text(json.dumps(meta, indent=2))
        print(f"meta.json written: opencode={oc_ver} commit={commit_short}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
