#!/usr/bin/env python3
"""M1-M6 micro-checks for docs/TODAY_BENCHMARK_PLAN.md.

Writes `micro_checks.json` and `meta.json` into the results folder and prints one verdict per check.
"""

from __future__ import annotations

import argparse
import glob
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Optional

sys.path.insert(0, str(Path(__file__).resolve().parent))
from quel_ram_bench import (  # noqa: E402
    DEFAULT_MODEL,
    DEFAULT_PROJECTS,
    DEFAULT_PROMPT,
    PROTECTIVE_ENV_KEYS,
    add_worktree,
    descendants,
    kill_pid_tree,
    proc_ppid_map,
    read_text,
    remove_worktree,
)

REPO_ROOT = Path(__file__).resolve().parent.parent


def run(cmd: list[str], timeout: float = 30, cwd: Optional[str] = None,
        env: Optional[dict[str, str]] = None) -> dict[str, Any]:
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=env)
        return {"cmd": cmd, "rc": p.returncode, "stdout": p.stdout, "stderr": p.stderr}
    except subprocess.TimeoutExpired as e:
        return {"cmd": cmd, "rc": 124, "stdout": (e.stdout or b"").decode(errors="replace") if isinstance(e.stdout, bytes) else (e.stdout or ""),
                "stderr": "TIMEOUT"}
    except OSError as e:
        return {"cmd": cmd, "rc": 127, "stdout": "", "stderr": str(e)}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def own_cgroup_dir() -> Optional[Path]:
    for line in read_text("/proc/self/cgroup").splitlines():
        if line.startswith("0::"):
            p = Path("/sys/fs/cgroup") / line[3:].strip().lstrip("/")
            return p if p.exists() else None
    return None


def check_m1(out_dir: Path, example_bin: Path) -> tuple[dict[str, Any], dict[str, Any]]:
    meminfo = {}
    for line in read_text("/proc/meminfo").splitlines():
        if ":" in line:
            k, rest = line.split(":", 1)
            parts = rest.split()
            if parts and parts[0].isdigit():
                meminfo[k] = int(parts[0])
    cg = own_cgroup_dir()
    govern = read_text("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor").strip()
    zram_present = Path("/sys/block/zram0/mm_stat").exists()
    warden = run(["warden", "doctor"], timeout=20)
    bwrap_v = run(["bwrap", "--version"], timeout=10)
    opencode_v = run(["opencode", "--version"], timeout=20)
    node_v = run(["node", "--version"], timeout=10)
    git_commit = run(["git", "-C", str(REPO_ROOT), "log", "-1", "--oneline"], timeout=10)
    mem_reclaim = cg / "memory.reclaim" if cg else None
    reclaim_writable = bool(mem_reclaim and mem_reclaim.exists() and os.access(mem_reclaim, os.W_OK))
    temps = run(["sensors"], timeout=10)

    meta = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S"),
        "host": {
            "kernel": os.uname().release,
            "machine": os.uname().machine,
            "cpu_model": next((l.split(":", 1)[1].strip() for l in read_text("/proc/cpuinfo").splitlines()
                               if l.startswith("model name")), ""),
            "cpus": os.cpu_count(),
            "governor": govern,
            "mem_total_kib": meminfo.get("MemTotal"),
            "mem_available_kib": meminfo.get("MemAvailable"),
            "swap_total_kib": meminfo.get("SwapTotal"),
            "swap_free_kib": meminfo.get("SwapFree"),
            "swap_devices": read_text("/proc/swaps").strip().splitlines(),
            "zram_present": zram_present,
            "zram_mm_stat": read_text("/sys/block/zram0/mm_stat").strip() or None,
            "cgroup_controllers": read_text("/sys/fs/cgroup/cgroup.controllers").strip(),
            "cgroup_subtree_control": read_text("/sys/fs/cgroup/cgroup.subtree_control").strip(),
            "own_cgroup": str(cg) if cg else None,
            "memory_reclaim_writable": reclaim_writable,
            "sensors": temps["stdout"][:1200],
        },
        "tools": {
            "opencode_path": shutil.which("opencode"),
            "opencode_version": (opencode_v["stdout"] or opencode_v["stderr"]).strip(),
            "node_version": node_v["stdout"].strip(),
            "bwrap_version": (bwrap_v["stdout"] or bwrap_v["stderr"]).strip(),
            "warden_path": shutil.which("warden"),
            "warden_doctor_ready": "Status: READY" in (warden["stdout"] + warden["stderr"]),
            "warden_doctor": (warden["stdout"] + warden["stderr"])[:1500],
            "nice": shutil.which("nice"),
            "ionice": shutil.which("ionice"),
            "python3": shutil.which("python3"),
        },
        "quel": {
            "git_commit": git_commit["stdout"].strip(),
            "example_bin": str(example_bin),
            "example_bin_exists": example_bin.is_file(),
            "example_bin_sha256": sha256_file(example_bin) if example_bin.is_file() else None,
            "release_quel_bin": str(REPO_ROOT / "target" / "release" / "quel"),
            "release_quel_sha256": sha256_file(REPO_ROOT / "target" / "release" / "quel")
            if (REPO_ROOT / "target" / "release" / "quel").is_file() else None,
        },
        "disk_free": run(["df", "-h", "/tmp", str(REPO_ROOT)], timeout=10)["stdout"],
        "work_root_note": "/tmp is tmpfs; worktrees live under /tmp and are removed after each run",
    }

    checks = {
        "warden_ready": meta["tools"]["warden_doctor_ready"],
        "bwrap": bool(meta["tools"]["bwrap_version"]),
        "opencode": bool(meta["tools"]["opencode_path"]),
        "opencode_version": meta["tools"]["opencode_version"],
        "cgroup_memory_delegated": "memory" in meta["host"]["cgroup_subtree_control"].split(),
        "memory_reclaim_writable": reclaim_writable,
        "zram_present": zram_present,
        "swap_is_file_only": not zram_present and any("/swap/" in l or "swapfile" in l for l in meta["host"]["swap_devices"]),
        "nice_ionice": bool(meta["tools"]["nice"] and meta["tools"]["ionice"]),
        "example_bin_exists": example_bin.is_file(),
    }
    ok = all(checks[k] for k in ("warden_ready", "bwrap", "opencode", "cgroup_memory_delegated",
                                 "memory_reclaim_writable", "nice_ionice"))
    return {"id": "M1", "ok": ok, "note": "rig ready; zram absent (swapfile-only) => reclaim uses swappiness=0 path",
            "checks": checks, "warden_doctor": meta["tools"]["warden_doctor"]}, meta


def check_m3(out_dir: Path) -> dict[str, Any]:
    """Does Warden enforce limits.memory_mb? Allocate 400 MiB under a 256 MB policy."""
    work = Path(tempfile.mkdtemp(prefix="quel-m3-", dir=tempfile.gettempdir()))
    python = "/usr/bin/python3" if Path("/usr/bin/python3").exists() else shutil.which("python3")
    script = (
        "buf = bytearray(400 * 1024 * 1024)\n"
        "for i in range(0, len(buf), 4096):\n"
        "    buf[i] = 1\n"
        "print('ALLOCATED_400_MIB')\n"
        "import time; time.sleep(2)\n"
    )
    if not python:
        shutil.rmtree(work, ignore_errors=True)
        return {"id": "M3", "ok": False, "note": "python3 not found; could not run allocation probe"}
    cmd = [python, "-c", script]
    policy_text = (
        "# Auto-generated by Quel WardenRunner (deny-by-default)\n"
        "command:\n"
        f"  - {json.dumps(cmd[0])}\n"
        f"  - {json.dumps(cmd[1])}\n"
        f"  - {json.dumps(cmd[2])}\n"
        "filesystem:\n"
        "  read:\n"
        f"    - {json.dumps('/usr')}\n"
        f"    - {json.dumps('/bin')}\n"
        f"    - {json.dumps('/lib')}\n"
        f"    - {json.dumps('/lib64')}\n"
        f"    - {json.dumps('/etc/ssl/certs')}\n"
        f"    - {json.dumps('/etc/ca-certificates')}\n"
        f"    - {json.dumps('/proc')}\n"
        f"    - {json.dumps(str(work))}\n"
        "  write:\n"
        f"    - {json.dumps(str(work))}\n"
        "network:\n"
        "  allow: []\n"
        "env:\n"
        "  allow:\n"
        f"    - {json.dumps('PATH')}\n"
        f"    - {json.dumps('HOME')}\n"
        "# run_shell: false\n"
        "limits:\n"
        "  memory_mb: 256\n"
        "  timeout_s: 20\n"
    )
    policy = work / "policy.yaml"
    policy.write_text(policy_text)
    os.chmod(policy, 0o600)
    digest = hashlib.sha256(policy_text.encode()).hexdigest()
    warden_bin = shutil.which("warden") or "warden"
    r = run([warden_bin, "run", "--policy", str(policy), "--policy-sha256", digest, "--"] + cmd,
            timeout=35, cwd=str(work),
            env={"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": os.environ.get("HOME", "/tmp")})
    out = r["stdout"] + r["stderr"]
    killed = (
        r["rc"] in (-9, 137)
        or "SIGKILL" in out
        or "oom" in out.lower()
        or "out of memory" in out.lower()
        or "resource limit exceeded: memory" in out.lower()
    )
    allocated = "ALLOCATED_400_MIB" in r["stdout"]
    if r["rc"] == 0 and allocated:
        verdict = "NOT_ENFORCED: 400 MiB allocation succeeded under limits.memory_mb=256"
        ok = True  # check ran; result is a finding, not a harness failure
    elif killed:
        verdict = "ENFORCED: Warden stopped the 400 MiB allocation under limits.memory_mb=256"
        ok = True
    else:
        verdict = "INCONCLUSIVE: process failed before allocation; see output"
        ok = False
    shutil.rmtree(work, ignore_errors=True)
    return {
        "id": "M3",
        "ok": ok,
        "rc": r["rc"],
        "stdout": r["stdout"][-800:],
        "stderr": r["stderr"][-1200:],
        "allocated_400_mib": allocated,
        "killed": killed,
        "verdict": verdict,
        "note": "probe uses warden run with a Quel-format policy (limits.memory_mb=256)",
    }


def check_m4() -> dict[str, Any]:
    cg = own_cgroup_dir()
    if not cg:
        return {"id": "M4", "ok": False, "note": "own cgroup dir not found"}
    reclaim = cg / "memory.reclaim"
    current = cg / "memory.current"
    if not reclaim.exists():
        return {"id": "M4", "ok": False, "note": f"{reclaim} missing"}
    if not os.access(reclaim, os.W_OK):
        return {"id": "M4", "ok": False, "note": f"{reclaim} not writable"}
    before = int((read_text(str(current)).strip() or "0"))
    payload = b"16777216 swappiness=0"
    err = ""
    try:
        with open(reclaim, "wb") as f:
            f.write(payload)
    except OSError as e:
        err = str(e)
    after = int((read_text(str(current)).strip() or "0"))
    freed_mib = round((before - after) / (1024 * 1024), 2)
    ok = err == ""
    return {
        "id": "M4",
        "ok": ok,
        "cgroup": str(cg),
        "before_mib": round(before / (1024 * 1024), 2),
        "after_mib": round(after / (1024 * 1024), 2),
        "freed_mib": freed_mib,
        "payload": payload.decode(),
        "error": err,
        "note": "kernel >= 6.8 + swapfile-only => CgroupCaps.reclaim_payload selects swappiness=0 (page cache only); max 64 MiB per call in code",
    }


def check_m5() -> dict[str, Any]:
    # 1. Priority wrapper behavior: nice -n 10 + ionice -c 3.
    r = run(["nice", "-n", "10", "ionice", "-c", "3",
             "python3", "-c",
             "import os; print('nice', os.nice(0)); print(open('/proc/self/stat').read().split(') ')[1].split()[15])"],
            timeout=10)
    priority_ok = r["rc"] == 0 and "nice 10" in r["stdout"]
    # 2. Heavy semaphore unit test via prebuilt test binary (avoids a full cargo test link on a full disk).
    bins = sorted(glob.glob(str(REPO_ROOT / "target" / "debug" / "deps" / "quel_mux-*")))
    bins = [b for b in bins if os.access(b, os.X_OK) and not b.endswith(".d")]
    sem_result: dict[str, Any] = {"ran": False, "binary": None}
    for b in bins:
        out = run([b, "heavy_semaphore", "--nocapture"], timeout=30)
        combined = out["stdout"] + out["stderr"]
        if "test result:" in combined:
            sem_result = {"ran": True, "binary": b, "rc": out["rc"], "output": combined[-1200:]}
            break
    sem_ok = bool(sem_result.get("ran") and sem_result.get("rc") == 0)
    if not sem_result["ran"]:
        # fallback: cargo test (may be slow / disk-tight)
        out = run(["cargo", "test", "-p", "quel-mux", "heavy_semaphore", "--", "--nocapture"],
                  timeout=180, cwd=str(REPO_ROOT))
        combined = out["stdout"] + out["stderr"]
        sem_result = {"ran": True, "binary": "cargo test", "rc": out["rc"], "output": combined[-1200:]}
        sem_ok = out["rc"] == 0 and "test result: ok" in combined
    return {
        "id": "M5",
        "ok": priority_ok and sem_ok,
        "priority_wrapper_ok": priority_ok,
        "priority_probe": r["stdout"].strip(),
        "semaphore_test": sem_result,
        "note": "verified nice/ionice wrapper and HeavyCmdSemaphore unit test; full 5-heavy-command run via TUI was not driven headlessly",
    }


def scan_descendants(root_pid: int) -> list[dict[str, Any]]:
    children = proc_ppid_map()
    out = []
    for pid in descendants(children, [root_pid]):
        env = {}
        raw_env = read_text(f"/proc/{pid}/environ")
        for item in raw_env.split("\0"):
            if "=" in item:
                k, v = item.split("=", 1)
                if k in PROTECTIVE_ENV_KEYS:
                    env[k] = v
        cmdline = read_text(f"/proc/{pid}/cmdline").replace("\0", " ").strip()
        stat = read_text(f"/proc/{pid}/stat")
        rp = stat.rfind(")")
        nice = None
        if rp >= 0:
            rest = stat[rp + 2:].split()
            if len(rest) > 16:
                try:
                    nice = int(rest[16])
                except ValueError:
                    pass
        out.append({"pid": pid, "cmdline": cmdline[:300], "env": env, "nice": nice})
    return out


def check_m2(example_bin: Path, model: str, projects: list[str]) -> dict[str, Any]:
    if not example_bin.is_file():
        return {"id": "M2", "ok": False, "note": f"example binary missing: {example_bin}"}
    repo = projects[2] if len(projects) > 2 else projects[0]
    work_base = Path(tempfile.mkdtemp(prefix="quel-m2-", dir="/tmp/quel-bench-worktrees"))
    wt = work_base / "a1"
    created = False
    try:
        add_worktree(repo, wt)
        created = True
        out_log = work_base / "stdout.log"
        err_log = work_base / "stderr.log"
        prompt = "Reply with the single word OK and do not use any tools."
        cmd = [str(example_bin), "--worktree", str(wt), "--model", model,
               "--prompt", prompt, "--timeout", "120"]
        t0 = time.monotonic()
        with open(out_log, "wb") as fo, open(err_log, "wb") as fe:
            proc = subprocess.Popen(cmd, cwd=str(wt), stdin=subprocess.DEVNULL,
                                    stdout=fo, stderr=fe, start_new_session=True)
            found: dict[str, str] = {}
            nice_values: dict[int, Optional[int]] = {}
            seen_procs: list[dict[str, Any]] = []
            deadline = t0 + 120
            while True:
                for d in scan_descendants(proc.pid):
                    if d["cmdline"] and not any(s["pid"] == d["pid"] for s in seen_procs):
                        seen_procs.append(d)
                    for k, v in d["env"].items():
                        found.setdefault(k, v)
                    if "opencode" in d["cmdline"]:
                        nice_values[d["pid"]] = d["nice"]
                rc = proc.poll()
                if rc is not None:
                    break
                if time.monotonic() >= deadline:
                    kill_pid_tree(proc.pid)
                    proc.wait()
                    rc = proc.poll()
                    break
                time.sleep(0.15)
        duration = round(time.monotonic() - t0, 2)
        out_txt = out_log.read_text(errors="replace")
        err_txt = err_log.read_text(errors="replace")
        base_env = os.environ.copy()
        for k in PROTECTIVE_ENV_KEYS:
            base_env.pop(k, None)
        has_node_opts = found.get("NODE_OPTIONS", "").find("--max-old-space-size=1536") >= 0
        env_ok = has_node_opts and found.get("OPENCODE_DISABLE_LSP") == "true" and \
            found.get("OPENCODE_DISABLE_LSP_DOWNLOAD") == "true"
        nice_applied = any(n == 10 for n in nice_values.values())
        ok = env_ok and rc == 0
        return {
            "id": "M2",
            "ok": ok,
            "repo": repo,
            "rc": rc,
            "duration_s": duration,
            "env_found": found,
            "env_ok": env_ok,
            "nice_values_for_opencode": nice_values,
            "nice_applied": nice_applied,
            "stdout_tail": out_txt[-800:],
            "stderr_tail": err_txt[-1500:],
            "procs_seen": [{"pid": p["pid"], "cmdline": p["cmdline"], "nice": p["nice"]} for p in seen_procs][:12],
            "note": "started one agent through Quel's real dispatch path and read descendant /proc/<pid>/environ",
        }
    finally:
        if created:
            remove_worktree(repo, wt)
        shutil.rmtree(work_base, ignore_errors=True)


def check_m6(model: str, projects: list[str], opencode_bin: str) -> dict[str, Any]:
    repo = projects[2] if len(projects) > 2 else projects[0]
    work_base = Path(tempfile.mkdtemp(prefix="quel-m6-", dir="/tmp/quel-bench-worktrees"))
    wt = work_base / "a1"
    created = False
    try:
        add_worktree(repo, wt)
        created = True
        env = os.environ.copy()
        for k in PROTECTIVE_ENV_KEYS:
            env.pop(k, None)
        cmd = [opencode_bin, "run", "--standalone", "--format", "json", "-m", model, "--", DEFAULT_PROMPT]
        out_log = work_base / "stdout.log"
        err_log = work_base / "stderr.log"
        t0 = time.monotonic()
        first_output = None
        with open(out_log, "wb") as fo, open(err_log, "wb") as fe:
            proc = subprocess.Popen(cmd, cwd=str(wt), env=env, stdin=subprocess.DEVNULL,
                                    stdout=fo, stderr=fe, start_new_session=True)
            deadline = t0 + 180
            while True:
                if first_output is None and out_log.stat().st_size > 0:
                    first_output = round(time.monotonic() - t0, 3)
                rc = proc.poll()
                if rc is not None:
                    break
                if time.monotonic() >= deadline:
                    kill_pid_tree(proc.pid)
                    proc.wait()
                    rc = proc.poll()
                    break
                time.sleep(0.1)
        duration = round(time.monotonic() - t0, 2)
        out_txt = out_log.read_text(errors="replace")
        err_txt = err_log.read_text(errors="replace")
        ok = rc == 0 and len(out_txt.strip()) > 0
        return {
            "id": "M6",
            "ok": ok,
            "repo": repo,
            "cmd": cmd[:-1] + ["<prompt>"],
            "model": model,
            "rc": rc,
            "duration_s": duration,
            "first_output_s": first_output,
            "stdout_bytes": len(out_txt),
            "stdout_tail": out_txt[-1500:],
            "stderr_tail": err_txt[-1500:],
            "note": "plain terminal baseline opencode on the benchmark prompt in a fresh worktree",
        }
    finally:
        if created:
            remove_worktree(repo, wt)
        shutil.rmtree(work_base, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="bench/results/2026-12-19")
    ap.add_argument("--projects", nargs="+", default=DEFAULT_PROJECTS)
    ap.add_argument("--model", default=DEFAULT_MODEL)
    ap.add_argument("--examples-bin", default=str(REPO_ROOT / "target" / "release" / "examples" / "quel_bench_agent"))
    ap.add_argument("--only", nargs="+", default=None, help="e.g. M1 M3 M4 M5")
    args = ap.parse_args()

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    Path("/tmp/quel-bench-worktrees").mkdir(parents=True, exist_ok=True)
    example_bin = Path(args.examples_bin)
    only = set(args.only) if args.only else None

    results: list[dict[str, Any]] = []
    m1, meta = check_m1(out_dir, example_bin)
    (out_dir / "meta.json").write_text(json.dumps(meta, indent=2))
    if not only or "M1" in only:
        results.append(m1)
    if not only or "M3" in only:
        results.append(check_m3(out_dir))
    if not only or "M4" in only:
        results.append(check_m4())
    if not only or "M5" in only:
        results.append(check_m5())
    if not only or "M2" in only:
        results.append(check_m2(example_bin, args.model, args.projects))
    if not only or "M6" in only:
        results.append(check_m6(args.model, args.projects, shutil.which("opencode") or "opencode"))

    # Merge with any earlier per-check results so --only runs do not erase other checks.
    merged: dict[str, dict[str, Any]] = {}
    existing = out_dir / "micro_checks.json"
    if existing.is_file():
        try:
            for item in json.loads(existing.read_text()):
                if isinstance(item, dict) and "id" in item:
                    merged[item["id"]] = item
        except Exception:
            pass
    for item in results:
        merged[item["id"]] = item
    ordered = [merged[k] for k in sorted(merged, key=lambda s: int(s[1:]) if s[1:].isdigit() else 99)]
    existing.write_text(json.dumps(ordered, indent=2))
    print(f"\nWrote {out_dir / 'micro_checks.json'} and {out_dir / 'meta.json'}\n")
    for r in results:
        verdict = "PASS" if r.get("ok") else "FAIL"
        extra = r.get("verdict") or r.get("note") or ""
        print(f"{r['id']}: {verdict} — {extra}")
        if r["id"] == "M2":
            print(f"   env_found={r.get('env_found')} nice={r.get('nice_values_for_opencode')} rc={r.get('rc')}")
            if r.get("stderr_tail"):
                print(f"   stderr: {r['stderr_tail'][-400:].strip()}")
        if r["id"] == "M6":
            print(f"   rc={r.get('rc')} dur={r.get('duration_s')}s first_out={r.get('first_output_s')}s "
                  f"out={r.get('stdout_bytes')}B err={(r.get('stderr_tail') or '')[-200:].strip()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
