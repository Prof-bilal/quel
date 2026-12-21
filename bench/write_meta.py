#!/usr/bin/env python3
"""Preflight, fail-fast checks and locked benchmark environment metadata (meta.json)."""

from __future__ import annotations

import argparse
import json
import os
import stat
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any


def run(cmd: list[str], timeout: int = 30) -> tuple[int, str]:
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return r.returncode, (r.stdout + r.stderr).strip()
    except Exception as e:  # noqa: BLE001
        return 127, f"error: {e}"


def file_info(path: str) -> dict[str, Any]:
    if not path:
        return {"path": "", "exists": False}
    try:
        st = os.stat(path)
        return {
            "path": path,
            "exists": True,
            "mode": stat.filemode(st.st_mode),
            "size": st.st_size,
            "mtime": time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(st.st_mtime)),
        }
    except OSError:
        return {"path": path, "exists": False}


def cgroup_info() -> dict[str, Any]:
    controllers = []
    try:
        controllers = Path("/sys/fs/cgroup/cgroup.controllers").read_text().split()
    except OSError:
        pass
    fs_type = ""
    try:
        fs_type = subprocess.run(
            ["stat", "-fc", "%T", "/sys/fs/cgroup"], capture_output=True, text=True, timeout=5
        ).stdout.strip()
    except Exception:  # noqa: BLE001
        pass
    proc_cgroup = ""
    try:
        proc_cgroup = Path("/proc/self/cgroup").read_text().strip()
    except OSError:
        pass
    leaf = ""
    if proc_cgroup:
        rel = next((l.split("::", 1)[1] for l in proc_cgroup.splitlines() if l.startswith("0::")), "")
        if rel:
            leaf = f"/sys/fs/cgroup/{rel.lstrip('/')}"
    reclaim_path = f"{leaf}/memory.reclaim" if leaf else ""
    return {
        "v2": fs_type == "cgroup2fs" and bool(controllers),
        "fs_type": fs_type,
        "controllers": controllers,
        "memory_controller": "memory" in controllers,
        "pids_controller": "pids" in controllers,
        "proc_self_cgroup": proc_cgroup,
        "leaf_cgroup": leaf,
        "memory_max_supported": bool(leaf) and os.path.exists(f"{leaf}/memory.max"),
        "pids_max_supported": bool(leaf) and os.path.exists(f"{leaf}/pids.max"),
        "memory_reclaim_present": bool(reclaim_path) and os.path.exists(reclaim_path),
        "memory_reclaim_writable": bool(reclaim_path) and os.access(reclaim_path, os.W_OK),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Lock benchmark environment metadata and run preflight")
    ap.add_argument("out")
    ap.add_argument("--runtime", choices=["opencode", "devin", "all"], default="all")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--gap", type=int, default=20)
    ap.add_argument("--opencode-model", default="opencode/deepseek-v4.1-flash-free")
    ap.add_argument("--devin-model", default="swe-2-flash-medium")
    ap.add_argument("--prompt", required=True)
    ap.add_argument("--timeout", type=int, default=120)
    ap.add_argument("--task-retries", type=int, default=2)
    ap.add_argument("--task-retry-delay", type=float, default=5.0)
    ap.add_argument("--reclaim-idle-s", type=int, default=5)
    ap.add_argument("--reclaim-linger-s", type=int, default=35)
    args = ap.parse_args()

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    errors: list[str] = []

    if os.environ.get("WARDEN_AUDIT_TRACE") or os.environ.get("WARDEN_TRACE"):
        errors.append("WARDEN_AUDIT_TRACE/WARDEN_TRACE must be unset")

    cg = cgroup_info()
    if not cg["v2"] or not cg["memory_controller"]:
        errors.append(f"cgroup v2 memory controller unavailable: {cg}")

    # Required tools for the selected runtime(s).
    need_opencode = args.runtime in ("opencode", "all")
    need_devin = args.runtime in ("devin", "all")

    opencode_path = shutil.which("opencode") or ""
    devin_path = shutil.which("devin") or ""
    warden_path = shutil.which("warden") or ""
    if need_opencode and not opencode_path:
        errors.append("opencode not found on PATH")
    if need_devin and not devin_path:
        errors.append("devin not found on PATH")
    if not warden_path:
        errors.append("warden not found on PATH")

    opencode_ver = ""
    if opencode_path:
        rc, text = run([opencode_path, "--version"])
        opencode_ver = text.strip()
        if need_opencode and (rc != 0 or not opencode_ver):
            errors.append(f"could not read opencode version: {text}")

    devin_ver = ""
    devin_auth_ok = False
    devin_auth_text = ""
    devin_doctor_ok = False
    if devin_path:
        rc, text = run([devin_path, "--version"])
        devin_ver = text.strip()
        if need_devin and (rc != 0 or not devin_ver):
            errors.append(f"could not read devin version: {text}")
        rc, devin_auth_text = run([devin_path, "auth", "status"], timeout=25)
        devin_auth_ok = rc == 0 and "Logged in" in devin_auth_text
        if need_devin and not devin_auth_ok:
            errors.append(f"devin login session missing/broken: {devin_auth_text[:240]}")
        rc_doc, devin_doc_text = run([devin_path, "doctor"], timeout=25)
        devin_doctor_ok = rc_doc == 0
        if need_devin and not devin_doctor_ok:
            errors.append(f"devin doctor failed: {devin_doc_text[:240]}")

    warden_ver = ""
    warden_doctor_text = ""
    warden_ready = False
    if warden_path:
        rc, warden_ver = run([warden_path, "version"])
        if rc != 0:
            errors.append(f"warden version failed: {warden_ver}")
        rc, warden_doctor_text = run([warden_path, "doctor"], timeout=30)
        warden_ready = rc == 0 and "Status: READY" in warden_doctor_text
        if not warden_ready:
            errors.append("warden doctor is not READY")

    if errors:
        for err in errors:
            print(f"PREFLIGHT ERROR: {err}", file=sys.stderr)
        return 2

    cpu = next((l.split(":", 1)[1].strip()
                for l in Path("/proc/cpuinfo").read_text().splitlines()
                if l.startswith("model name")), "")
    mem_kib = 0
    mem_available_kib = 0
    swap_total_kib = 0
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemTotal:"):
            mem_kib = int(line.split()[1])
        elif line.startswith("MemAvailable:"):
            mem_available_kib = int(line.split()[1])
        elif line.startswith("SwapTotal:"):
            swap_total_kib = int(line.split()[1])
    os_rel: dict[str, str] = {}
    for line in Path("/etc/os-release").read_text().splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            os_rel[k] = v.strip().strip('"')
    rc, commit = run(["git", "rev-parse", "HEAD"])
    rc, commit_short = run(["git", "rev-parse", "--short", "HEAD"])
    rc, git_status = run(["git", "status", "--porcelain"])
    dirty = bool(git_status.strip())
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
            "mem_available_start_kib": mem_available_kib,
            "swap_total_kib": swap_total_kib,
            "kernel": os.uname().release,
            "distro": os_rel.get("PRETTY_NAME", ""),
            "os_release": os_rel,
            "hostname": os.uname().nodename,
        },
        "machine": machine,
        "commit": commit,
        "commit_short": commit_short,
        "git_dirty": dirty,
        "git_status_lines": len([l for l in git_status.splitlines() if l.strip()]),
        "tools": {
            "quel_commit": commit,
            "quel_release_path": str((Path.cwd() / "target/release/quel").resolve()),
            "opencode": file_info(opencode_path),
            "opencode_path": opencode_path or None,
            "opencode_version": opencode_ver or None,
            "devin": file_info(devin_path),
            "devin_path": devin_path or None,
            "devin_version": devin_ver or None,
            "devin_auth_ok": devin_auth_ok,
            "devin_auth_status": devin_auth_text.splitlines()[0] if devin_auth_text else "",
            "devin_doctor_ok": devin_doctor_ok,
            "warden": file_info(warden_path),
            "warden_path": warden_path or None,
            "warden_version": warden_ver or None,
            "warden_mtime": file_info(warden_path).get("mtime", ""),
            "warden_doctor_ready": warden_ready,
            "WARDEN_AUDIT_TRACE": os.environ.get("WARDEN_AUDIT_TRACE"),
            "WARDEN_TRACE": os.environ.get("WARDEN_TRACE"),
            "cgroup": cg,
            "zram_present": Path("/sys/block/zram0/mm_stat").exists(),
        },
        "run": {
            "runtimes": ["opencode", "devin"] if args.runtime == "all" else [args.runtime],
            "models_by_runtime": {
                "opencode": args.opencode_model,
                "devin": args.devin_model,
            },
            "prompt": args.prompt,
            "timeout_s": args.timeout,
            "runs_per_condition": args.runs,
            "cooldown_s": args.gap,
            "task_retries": args.task_retries,
            "task_retry_delay_s": args.task_retry_delay,
            "reclaim_idle_s": args.reclaim_idle_s,
            "reclaim_linger_s": args.reclaim_linger_s,
            "model": args.opencode_model,
            "opencode_model": args.opencode_model,
            "devin_model": args.devin_model,
        },
    }

    meta_path = out / "meta.json"
    if meta_path.is_file():
        old = json.loads(meta_path.read_text())
        old_tools = old.get("tools", {})
        drift: list[str] = []
        if old.get("commit") and old["commit"] != commit:
            drift.append(f"quel commit {old['commit_short']} != {commit_short}")
        for key, new_val in (
            ("opencode_version", meta["tools"]["opencode_version"]),
            ("devin_version", meta["tools"]["devin_version"]),
            ("warden_version", meta["tools"]["warden_version"]),
            ("warden_mtime", meta["tools"]["warden_mtime"]),
        ):
            old_val = old_tools.get(key)
            if old_val and new_val and old_val != new_val:
                drift.append(f"{key}: {old_val} != {new_val}")
        old_models = old.get("run", {}).get("models_by_runtime", {})
        for rt in meta["run"]["runtimes"]:
            old_model = old_models.get(rt)
            if old_model and old_model != meta["run"]["models_by_runtime"][rt]:
                drift.append(f"{rt} model: {old_model} != {meta['run']['models_by_runtime'][rt]}")
        if drift:
            print("ERROR: environment drift from existing meta.json: " + "; ".join(drift),
                  file=sys.stderr)
            return 3
        print(f"meta.json verified: opencode={opencode_ver} devin={devin_ver} "
              f"commit={commit_short} dirty={dirty}")
    else:
        meta_path.write_text(json.dumps(meta, indent=2))
        print(f"meta.json written: opencode={opencode_ver} devin={devin_ver} "
              f"warden={warden_ver} commit={commit_short} dirty={dirty}")

    # Save exact preflight evidence (never includes credentials).
    preflight = [
        f"date={meta['timestamp']}",
        f"machine={machine}",
        f"commit={commit} dirty={dirty}",
        f"opencode={opencode_path} version={opencode_ver}",
        f"devin={devin_path} version={devin_ver} auth_ok={devin_auth_ok} doctor_ok={devin_doctor_ok}",
        f"warden={warden_path} version={warden_ver} mtime={meta['tools']['warden_mtime']}",
        f"WARDEN_AUDIT_TRACE={os.environ.get('WARDEN_AUDIT_TRACE')}",
        f"WARDEN_TRACE={os.environ.get('WARDEN_TRACE')}",
        f"cgroup={json.dumps(cg)}",
        "",
        "--- ls -la warden ---",
        run(["ls", "-la", warden_path])[1],
        "",
        "--- warden doctor ---",
        warden_doctor_text,
        "",
        "--- devin auth status ---",
        devin_auth_text,
        "",
        "--- opencode --version ---",
        run([opencode_path, "--version"])[1] if opencode_path else "",
        "",
        "--- devin --version ---",
        run([devin_path, "--version"])[1] if devin_path else "",
    ]
    (out / "preflight.txt").write_text("\n".join(preflight) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
