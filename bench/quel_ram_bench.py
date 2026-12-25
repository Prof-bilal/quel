#!/usr/bin/env python3
"""Repeatable RAM / pressure benchmark harness for docs/TODAY_BENCHMARK_PLAN.md.

Arms:
  base  = 5 plain `opencode run` processes in 5 git worktrees (no Quel).
  quel  = the same 5 agents launched through Quel's real launch path
          (`quel_bench_agent` example: dispatch_cli_turn -> Warden sandbox +
          protective env + nice/ionice).

Each run creates fresh detached git worktrees, starts all 5 agents, samples at 1 Hz,
records exit / first-output / completion time, then removes the worktrees.

Example:
  python3 bench/quel_ram_bench.py --arm base --run-id 1 \
      --out bench/results/2026-12-19 \
      --examples-bin target/release/examples/quel_bench_agent
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any, Optional

REPO_ROOT = Path(__file__).resolve().parent.parent

DEFAULT_PROJECTS = [
    "/home/abullah/Projects/ModelChecker",
    "/home/abullah/Projects/aiskills-library",
    "/home/abullah/Projects/portfolio",
    "/home/abullah/Projects/FiftyIdeas",
    "/home/abullah/Projects/MarginMax",
]

DEFAULT_MODEL = "opencode/deepseek-v4.1-flash-free"
DEFAULT_DEVIN_MODEL = "swe-2-flash-medium"

DEFAULT_PROMPT = (
    "Inspect this project's top-level files and README. Do not modify any files. "
    "Then reply with a 100-word summary of what the project does."
)

PROTECTIVE_ENV_KEYS = (
    "NODE_OPTIONS",
    "OPENCODE_DISABLE_LSP",
    "OPENCODE_DISABLE_LSP_DOWNLOAD",
    "CARGO_BUILD_JOBS",
)


# --------------------------------------------------------------------------- /proc readers


def read_text(path: str) -> str:
    try:
        with open(path, "r", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def read_meminfo() -> dict[str, int]:
    out: dict[str, int] = {}
    for line in read_text("/proc/meminfo").splitlines():
        if ":" not in line:
            continue
        k, rest = line.split(":", 1)
        parts = rest.split()
        if parts and parts[0].isdigit():
            out[k] = int(parts[0])  # KiB
    return out


def read_psi(path: str) -> dict[str, Any]:
    out: dict[str, Any] = {"some_avg10": 0.0, "some_total_us": 0, "full_avg10": 0.0, "full_total_us": 0}
    for line in read_text(path).splitlines():
        parts = line.split()
        if not parts:
            continue
        kind = parts[0]
        for tok in parts[1:]:
            if "=" not in tok:
                continue
            k, v = tok.split("=", 1)
            try:
                val = float(v)
            except ValueError:
                continue
            if kind == "some" and k == "avg10":
                out["some_avg10"] = val
            elif kind == "full" and k == "avg10":
                out["full_avg10"] = val
            elif kind == "some" and k == "total":
                out["some_total_us"] = int(val)
            elif kind == "full" and k == "total":
                out["full_total_us"] = int(val)
    return out


VMSTAT_KEYS = (
    "pswpin",
    "pswpout",
    "pgscan_direct",
    "pgsteal_direct",
    "pgmajfault",
)


def read_vmstat() -> dict[str, int]:
    out: dict[str, int] = {}
    for line in read_text("/proc/vmstat").splitlines():
        parts = line.split()
        if len(parts) == 2 and parts[0] in VMSTAT_KEYS:
            try:
                out[parts[0]] = int(parts[1])
            except ValueError:
                pass
    return out


def read_diskstats() -> dict[str, int]:
    """Sum sectors read/written across whole-disk block devices (skip loop/ram/zram)."""
    read_sectors = write_sectors = 0
    for line in read_text("/proc/diskstats").splitlines():
        parts = line.split()
        if len(parts) < 14:
            continue
        name = parts[2]
        if name.startswith(("loop", "ram", "zram", "dm-")):
            continue
        try:
            read_sectors += int(parts[5])
            write_sectors += int(parts[9])
        except ValueError:
            pass
    return {"sectors_read": read_sectors, "sectors_written": write_sectors}


def read_zram() -> Optional[dict[str, int]]:
    raw = read_text("/sys/block/zram0/mm_stat").strip()
    if not raw:
        return None
    nums = [int(x) for x in raw.split()[:11] if x.isdigit()]
    return {"raw_nums": nums}


def zram_used_mib(zram: Optional[dict[str, int]]) -> float:
    if not zram or not zram.get("raw_nums"):
        return 0.0
    # zram mm_stat field 0 is orig_data_size in bytes.
    return round(zram["raw_nums"][0] / (1024.0 * 1024.0), 2)


def read_swap_used_kib() -> int:
    # /proc/swaps: header + rows; Used column in KiB
    total = 0
    lines = read_text("/proc/swaps").splitlines()
    for line in lines[1:]:
        parts = line.split()
        if len(parts) >= 5:
            try:
                total += int(parts[3])
            except ValueError:
                pass
    return total


def proc_ppid_map() -> dict[int, list[int]]:
    children: dict[int, list[int]] = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        stat = read_text(f"/proc/{pid}/stat")
        rp = stat.rfind(")")
        if rp < 0:
            continue
        rest = stat[rp + 2 :].split()
        if len(rest) < 2:
            continue
        try:
            ppid = int(rest[1])
        except ValueError:
            continue
        children.setdefault(ppid, []).append(pid)
    return children


def descendants(children: dict[int, list[int]], roots: list[int]) -> list[int]:
    out: list[int] = []
    seen = set()
    stack = list(roots)
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        out.append(pid)
        stack.extend(children.get(pid, []))
    return out


def proc_mem_kib(pid: int) -> tuple[int, int]:
    pss = None
    for line in read_text(f"/proc/{pid}/smaps_rollup").splitlines():
        if line.startswith("Pss:"):
            pss = int(line.split()[1])
            break
    rss = 0
    for line in read_text(f"/proc/{pid}/status").splitlines():
        if line.startswith("VmRSS:"):
            rss = int(line.split()[1])
            break
    return (pss if pss is not None else rss), rss


def proc_cpu_ticks(pid: int) -> int:
    stat = read_text(f"/proc/{pid}/stat")
    rp = stat.rfind(")")
    if rp < 0:
        return 0
    rest = stat[rp + 2 :].split()
    if len(rest) < 13:
        return 0
    try:
        return int(rest[11]) + int(rest[12])  # utime + stime
    except ValueError:
        return 0


def tree_metrics(root_pid: int) -> dict[str, Any]:
    children = proc_ppid_map()
    pids = descendants(children, [root_pid])
    pss = rss = cpu = 0
    alive = 0
    for pid in pids:
        p_kib, r_kib = proc_mem_kib(pid)
        if os.path.exists(f"/proc/{pid}"):
            alive += 1
        pss += p_kib
        rss += r_kib
        cpu += proc_cpu_ticks(pid)
    return {
        "pids": len(pids),
        "alive": alive,
        "pss_mib": round(pss / 1024.0, 2),
        "rss_mib": round(rss / 1024.0, 2),
        "cpu_ticks": cpu,
    }


def own_cgroup_dir() -> Optional[Path]:
    for line in read_text("/proc/self/cgroup").splitlines():
        if line.startswith("0::"):
            rel = line[3:].strip()
            p = Path("/sys/fs/cgroup") / rel.lstrip("/")
            if p.exists():
                return p
    return None


def read_memory_events() -> dict[str, int]:
    out: dict[str, int] = {}
    d = own_cgroup_dir()
    if not d:
        return out
    for line in read_text(str(d / "memory.events")).splitlines():
        parts = line.split()
        if len(parts) == 2:
            try:
                out[parts[0]] = int(parts[1])
            except ValueError:
                pass
    return out


# --------------------------------------------------------------------------- worktrees


def add_worktree(repo: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    r = subprocess.run(
        ["git", "-C", repo, "worktree", "add", "--detach", str(dest), "HEAD"],
        capture_output=True,
        text=True,
    )
    if r.returncode != 0:
        raise RuntimeError(f"git worktree add failed for {repo}: {r.stderr.strip()}")


def remove_worktree(repo: str, dest: Path) -> None:
    subprocess.run(["git", "-C", repo, "worktree", "remove", "--force", str(dest)],
                   capture_output=True, text=True)
    if dest.exists():
        shutil.rmtree(dest, ignore_errors=True)
    subprocess.run(["git", "-C", repo, "worktree", "prune"], capture_output=True, text=True)


def kill_pid_tree(root: int) -> None:
    children = proc_ppid_map()
    for pid in descendants(children, [root]):
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass


# --------------------------------------------------------------------------- agent process


class AgentRun:
    def __init__(self, idx: int, project: str, cmd: list[str], cwd: Path, env: dict[str, str],
                 out_dir: Path, log_prefix: str):
        self.idx = idx
        self.project = project
        self.worktree = cwd
        self.out_dir = out_dir
        self.log_prefix = log_prefix
        self.stdout_path = out_dir / f"{log_prefix}-{idx}.stdout.log"
        self.stderr_path = out_dir / f"{log_prefix}-{idx}.stderr.log"
        self._stdout_f = open(self.stdout_path, "wb")
        self._stderr_f = open(self.stderr_path, "wb")
        self.first_output_s: Optional[float] = None
        self.first_output_mono: Optional[float] = None
        self.stdout_bytes = 0
        self.stderr_bytes = 0
        self.stdout_tail = bytearray()
        self.stderr_tail = bytearray()
        self._lock = threading.Lock()
        self._t0 = time.monotonic()
        self.proc = subprocess.Popen(
            cmd,
            cwd=str(cwd),
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        self.pid = self.proc.pid
        self._t_out = threading.Thread(target=self._reader, args=(self.proc.stdout, "out"), daemon=True)
        self._t_err = threading.Thread(target=self._reader, args=(self.proc.stderr, "err"), daemon=True)
        self._t_out.start()
        self._t_err.start()

    def _reader(self, pipe, which: str) -> None:
        f = self._stdout_f if which == "out" else self._stderr_f
        try:
            while True:
                chunk = pipe.read(4096)
                if not chunk:
                    break
                now = time.monotonic()
                with self._lock:
                    if which == "out" and self.first_output_mono is None:
                        self.first_output_mono = now
                        self.first_output_s = round(now - self._t0, 3)
                    if which == "out":
                        self.stdout_bytes += len(chunk)
                        self.stdout_tail.extend(chunk)
                        if len(self.stdout_tail) > 8192:
                            del self.stdout_tail[: len(self.stdout_tail) - 8192]
                    else:
                        self.stderr_bytes += len(chunk)
                        self.stderr_tail.extend(chunk)
                        if len(self.stderr_tail) > 8192:
                            del self.stderr_tail[: len(self.stderr_tail) - 8192]
                f.write(chunk)
                f.flush()
        except Exception:
            pass
        finally:
            try:
                f.close()
            except Exception:
                pass

    def poll(self) -> Optional[int]:
        return self.proc.poll()

    def finish(self) -> dict[str, Any]:
        code = self.proc.poll()
        if code is None:
            code = self.proc.wait()
        self._t_out.join(timeout=2)
        self._t_err.join(timeout=2)
        duration = round(time.monotonic() - self._t0, 3)
        with self._lock:
            out_len = self.stdout_bytes
            err_len = self.stderr_bytes
            tail = self.stdout_tail[-1024:].decode("utf-8", errors="replace")
            err_tail = self.stderr_tail[-2048:].decode("utf-8", errors="replace")
        return {
            "index": self.idx,
            "project": self.project,
            "pid": self.pid,
            "exit_code": code,
            "timed_out": False,
            "duration_s": duration,
            "first_output_s": self.first_output_s,
            "stdout_bytes": out_len,
            "stderr_bytes": err_len,
            "stdout_tail": tail,
            "stderr_tail": err_tail,
            "ok": code == 0 and out_len > 0,
            "stdout_log": str(self.stdout_path),
            "stderr_log": str(self.stderr_path),
        }


# --------------------------------------------------------------------------- sampling


def snapshot(agents: list[AgentRun]) -> dict[str, Any]:
    mem = read_meminfo()
    total_kib = mem.get("MemTotal", 0)
    avail_kib = mem.get("MemAvailable", 0)
    mem_some = read_psi("/proc/pressure/memory")
    io = read_psi("/proc/pressure/io")
    cpu = read_psi("/proc/pressure/cpu")
    per_agent = []
    total_pss = total_rss = 0.0
    alive = 0
    for a in agents:
        if a.poll() is None:
            m = tree_metrics(a.pid)
            per_agent.append({**m, "index": a.idx})
            total_pss += m["pss_mib"]
            total_rss += m["rss_mib"]
            alive += 1
    total_processes = sum(m["pids"] for m in per_agent)
    zram = read_zram()
    return {
        "t": round(time.time(), 3),
        "agents_alive": alive,
        "total_processes": total_processes,
        "total_pss_mib": round(total_pss, 2),
        "total_rss_mib": round(total_rss, 2),
        "mem_available_mib": round(avail_kib / 1024.0, 1),
        "mem_available_pct": round(avail_kib * 100.0 / total_kib, 2) if total_kib else 0.0,
        "swap_used_mib": round(read_swap_used_kib() / 1024.0, 1),
        "zram_used_mib": zram_used_mib(zram),
        "psi_memory": mem_some,
        "psi_io": io,
        "psi_cpu": cpu,
        "vmstat": read_vmstat(),
        "disk": read_diskstats(),
        "zram": zram,
        "per_agent": per_agent,
    }


def summarize(samples: list[dict[str, Any]], agent_results: list[dict[str, Any]],
              oom_start: dict[str, int], oom_end: dict[str, int]) -> dict[str, Any]:
    if not samples:
        return {}
    peak_pss = max(s["total_pss_mib"] for s in samples)
    peak_rss = max(s["total_rss_mib"] for s in samples)
    min_avail = min(s["mem_available_mib"] for s in samples)
    min_avail_pct = min(s["mem_available_pct"] for s in samples)
    mem_some_max = max(s["psi_memory"]["some_avg10"] for s in samples)
    mem_full_max = max(s["psi_memory"]["full_avg10"] for s in samples)
    io_some_max = max(s["psi_io"]["some_avg10"] for s in samples)
    first, last = samples[0], samples[-1]
    psi_mem_some_stall_ms = round(
        (last["psi_memory"]["some_total_us"] - first["psi_memory"]["some_total_us"]) / 1000.0, 1)
    psi_mem_full_stall_ms = round(
        (last["psi_memory"]["full_total_us"] - first["psi_memory"]["full_total_us"]) / 1000.0, 1)
    psi_io_some_stall_ms = round(
        (last["psi_io"]["some_total_us"] - first["psi_io"]["some_total_us"]) / 1000.0, 1)
    psi_cpu_some_stall_ms = round(
        (last["psi_cpu"]["some_total_us"] - first["psi_cpu"]["some_total_us"]) / 1000.0, 1)
    sectors_read = last["disk"]["sectors_read"] - first["disk"]["sectors_read"]
    sectors_written = last["disk"]["sectors_written"] - first["disk"]["sectors_written"]
    vm_delta = {k: last["vmstat"].get(k, 0) - first["vmstat"].get(k, 0) for k in VMSTAT_KEYS}
    oom_delta = {k: oom_end.get(k, 0) - oom_start.get(k, 0) for k in set(oom_start) | set(oom_end)}
    first_outputs = [a["first_output_s"] for a in agent_results if a["first_output_s"] is not None]
    durations = [a["duration_s"] for a in agent_results]
    peak_process_count = max((s.get("total_processes", 0) for s in samples), default=0)
    swap_delta = round(last["swap_used_mib"] - first["swap_used_mib"], 1)
    zram_delta = round(last.get("zram_used_mib", 0.0) - first.get("zram_used_mib", 0.0), 2)
    return {
        "peak_process_count": peak_process_count,
        "disk_write_mb": round(sectors_written * 512.0 / (1024.0 * 1024.0), 2),
        "swap_delta_mib": swap_delta,
        "zram_delta_mib": zram_delta,
        "total_mem_mb": round(peak_pss + max(swap_delta, 0.0), 2),
        "first_answer_s": round(min(first_outputs), 3) if first_outputs else None,
        "samples": len(samples),
        "peak_total_pss_mib": peak_pss,
        "peak_total_rss_mib": peak_rss,
        "min_mem_available_mib": min_avail,
        "min_mem_available_pct": min_avail_pct,
        "psi_memory_some_max_avg10": mem_some_max,
        "psi_memory_full_max_avg10": mem_full_max,
        "psi_memory_some_stall_ms": psi_mem_some_stall_ms,
        "psi_memory_full_stall_ms": psi_mem_full_stall_ms,
        "psi_io_some_stall_ms": psi_io_some_stall_ms,
        "psi_cpu_some_stall_ms": psi_cpu_some_stall_ms,
        "psi_io_some_max_avg10": io_some_max,
        "disk_sectors_read": sectors_read,
        "disk_sectors_written": sectors_written,
        "vmstat_delta": vm_delta,
        "swap_used_start_mib": first["swap_used_mib"],
        "swap_used_end_mib": last["swap_used_mib"],
        "cgroup_memory_events_delta": oom_delta,
        "tasks_ok": sum(1 for a in agent_results if a["ok"]),
        "tasks_total": len(agent_results),
        "time_to_first_output_s": first_outputs,
        "time_to_complete_s": durations,
    }


# --------------------------------------------------------------------------- failures and retries

PROVIDER_TRANSIENT_PATTERNS = (
    "unexpectedstatus: 500",
    "unexpectedstatus: 529",
    "status code 529",
    "unexpectedstatus: 429",
    "unexpectedstatus: 502",
    "unexpectedstatus: 503",
    "unexpectedstatus: 504",
    "status code 500",
    "status code 502",
    "status code 503",
    "status code 504",
    "status code 429",
    "too many requests",
    "rate limit",
    "rate_limit",
    "overloaded",
    "internal server error",
    "bad gateway",
    "service unavailable",
    "gateway timeout",
    "econnreset",
    "etimedout",
    "fetch failed",
    "connection reset",
)


def log_tail(path: str, max_bytes: int = 131072) -> str:
    try:
        p = Path(path)
        size = p.stat().st_size
        with open(p, "rb") as f:
            if size > max_bytes:
                f.seek(size - max_bytes)
            return f.read().decode("utf-8", errors="replace")
    except OSError:
        return ""


PROVIDER_QUOTA_PATTERNS = (
    "free usage limit",
    "freeusagelimiterror",
    "quota exceeded",
    "quota exhausted",
    "usage limit reached",
    "usage_limit_reached",
    "insufficient quota",
    "out of credits",
    "credit balance",
    "billing limit",
    "resource_exhausted",
)

PROVIDER_OOM_PATTERNS = (
    "out of memory",
    "oom-kill",
    "oom_kill",
    "cannot allocate memory",
    "memory cgroup out of memory",
)


def classify_failure(result: dict[str, Any]) -> Optional[str]:
    """Return a failure class for a failed agent (quota/OOM/transient), or None."""
    text = (log_tail(result.get("stdout_log", "")) + "\n" + log_tail(result.get("stderr_log", ""))).lower()
    if not text.strip():
        text = ((result.get("stdout_tail") or "") + "\n" + (result.get("stderr_tail") or "")).lower()
    if ("create audit trace" in text or "create trace log" in text) and "file exists" in text:
        return "warden_trace_collision"
    if any(p in text for p in PROVIDER_QUOTA_PATTERNS):
        return "provider_quota"
    if any(p in text for p in PROVIDER_OOM_PATTERNS) or result.get("exit_code") in (-9, 137):
        return "oom"
    if any(p in text for p in PROVIDER_TRANSIENT_PATTERNS):
        return "provider_transient"
    return None


def current_cli_version(binary: str) -> str:
    try:
        r = subprocess.run([binary, "--version"], capture_output=True, text=True, timeout=20)
        return (r.stdout or r.stderr).strip()
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"


def expected_runtime_version(out_dir: Path, runtime: str) -> Optional[str]:
    meta = out_dir / "meta.json"
    if not meta.is_file():
        return None
    try:
        tools = json.loads(meta.read_text()).get("tools", {})
        return tools.get(f"{runtime}_version")
    except Exception:  # noqa: BLE001
        return None


# --------------------------------------------------------------------------- usability probe


class LagProbe:
    """1 Hz-ish scheduling-lag probe. Large overshoot means the host is lagging."""

    def __init__(self) -> None:
        self.samples: list[float] = []
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, daemon=True)

    def _run(self) -> None:
        while not self._stop.is_set():
            t0 = time.monotonic()
            time.sleep(0.1)
            lag_ms = (time.monotonic() - t0 - 0.1) * 1000.0
            if lag_ms > 0 and not self._stop.is_set():
                self.samples.append(lag_ms)

    def start(self) -> None:
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        self._thread.join(timeout=1.0)

    def result(self) -> dict[str, Any]:
        if not self.samples:
            return {"max_ms": 0.0, "p95_ms": 0.0, "note": "smooth"}
        vals = sorted(self.samples)
        p95 = vals[min(len(vals) - 1, int(len(vals) * 0.95))]
        max_ms = round(max(vals), 1)
        return {
            "max_ms": max_ms,
            "p95_ms": round(p95, 1),
            "note": "lagged" if max_ms >= 250.0 else "smooth",
        }


# --------------------------------------------------------------------------- runner


def run_attempt(args: argparse.Namespace, attempt: int, projects: list[str],
                attempt_log_dir: Path, opencode_bin: str) -> dict[str, Any]:
    """Run one full 5-agent attempt in fresh worktrees and return its record."""
    attempt_log_dir.mkdir(parents=True, exist_ok=True)
    Path(args.work_root).mkdir(parents=True, exist_ok=True)
    work_base = Path(tempfile.mkdtemp(prefix=f"run-{args.arm}-{args.run_id}-a{attempt}-",
                                      dir=args.work_root))
    created: list[tuple[str, Path]] = []
    agents: list[AgentRun] = []
    try:
        worktrees: list[Path] = []
        if args.arm == "base":
            for i, repo in enumerate(projects, start=1):
                name = Path(repo).name.replace(" ", "-")
                dest = work_base / f"a{i}-{name}"
                add_worktree(repo, dest)
                created.append((repo, dest))
                worktrees.append(dest)
        else:
            # Quel pooled arm: all N agents run in ONE shared workspace through one multi-agent
            # process, so they share ONE Warden-sandboxed daemon (opencode serve or devin acp).
            repo = projects[0]
            dest = work_base / f"shared-{Path(repo).name}"
            add_worktree(repo, dest)
            created.append((repo, dest))
            worktrees = [dest]

        base_env = os.environ.copy()
        for key in PROTECTIVE_ENV_KEYS + ("WARDEN_AUDIT_TRACE", "WARDEN_TRACE"):
            base_env.pop(key, None)

        probe = LagProbe()
        probe.start()
        agent_specs: list[dict[str, Any]] = []
        oom_start = read_memory_events()
        t_start = time.monotonic()
        if args.arm == "base":
            for i, (repo, wt) in enumerate(zip(projects, worktrees), start=1):
                if args.runtime == "devin":
                    cmd = [
                        opencode_bin, "--model", args.model,
                        "--respect-workspace-trust", "false",
                        "--process-model", "in-process",
                        "-p", "--", args.prompt,
                    ]
                else:
                    cmd = [
                        opencode_bin, "run", "--standalone", "--format", "json",
                        "-m", args.model, "--", args.prompt,
                    ]
                env = base_env
                agent_specs.append({"idx": i, "project": repo, "cmd": cmd, "wt": wt, "env": env})
                agents.append(AgentRun(i, repo, cmd, wt, env, attempt_log_dir,
                                       f"{args.arm}-{args.run_id}"))
                # Small stagger keeps all starts inside the 1 s window and gives Warden
                # distinct audit-trace timestamps.
                if i < len(projects) and args.launch_stagger > 0:
                    time.sleep(args.launch_stagger)
        else:
            wt = worktrees[0]
            cmd = [
                args.examples_bin, "--worktree", str(wt),
                "--runtime", args.runtime,
                "--model", args.model,
                "--prompt", args.prompt, "--timeout", str(int(args.timeout)),
                "--agents", str(len(projects)), "--linger-s", f"{args.linger_s:g}",
            ]
            env = os.environ.copy()
            env.pop("WARDEN_AUDIT_TRACE", None)
            env.pop("WARDEN_TRACE", None)
            if args.runtime == "devin" and not env.get("QUEL_DEVIN_DAEMON_ARGS"):
                # Use the same model for the pooled ACP daemon as the base arm.
                env["QUEL_DEVIN_DAEMON_ARGS"] = f"acp --model {args.model}"
            if args.reclaim_idle_s is not None:
                # Generic governor threshold for every pooled runtime; legacy opencode var kept
                # for older builds of the benchmark example.
                env["QUEL_IDLE_RECLAIM_S"] = str(args.reclaim_idle_s)
                env["QUEL_OPENCODE_RECLAIM_IDLE_S"] = str(args.reclaim_idle_s)
            agents.append(AgentRun(1, projects[0], cmd, wt, env, attempt_log_dir,
                                   f"{args.arm}-{args.run_id}"))
            agent_specs.append({"idx": 1, "project": projects[0], "cmd": cmd, "wt": wt, "env": env})

        deadline = t_start + args.timeout + (args.linger_s if args.arm == "quel" else 0.0) + 30.0
        samples: list[dict[str, Any]] = []
        next_tick = t_start
        while True:
            if all(a.poll() is not None for a in agents):
                samples.append(snapshot(agents))
                break
            if time.monotonic() >= deadline:
                break
            now = time.monotonic()
            if now >= next_tick:
                samples.append(snapshot(agents))
                next_tick += args.interval
            time.sleep(min(0.1, max(0.0, next_tick - time.monotonic())))

        for a in agents:
            if a.poll() is None:
                kill_pid_tree(a.pid)
        oom_end = read_memory_events()
        wall_time_s = round(time.monotonic() - t_start, 3)
        probe.stop()
        usability = probe.result()
        results: list[dict[str, Any]] = []
        pooled_meta: dict[str, Any] = {}
        if args.arm == "base":
            for a in agents:
                was_timeout = a.poll() is None
                try:
                    res = a.finish()
                except Exception as e:  # noqa: BLE001
                    res = {"index": a.idx, "project": a.project, "exit_code": -1, "ok": False,
                           "timed_out": was_timeout, "duration_s": round(time.monotonic() - t_start, 3),
                           "first_output_s": a.first_output_s, "stdout_bytes": a.stdout_bytes,
                           "stderr_bytes": a.stderr_bytes, "stdout_tail": "", "stderr_tail": str(e),
                           "stdout_log": str(a.stdout_path), "stderr_log": str(a.stderr_path)}
                res["timed_out"] = was_timeout or res.get("timed_out", False)
                res["retries"] = 0
                if res["timed_out"]:
                    res["ok"] = False
                res["failure_class"] = None if res["ok"] else classify_failure(res)
                results.append(res)
        else:
            # One multi-agent process produced N logical agent results on stderr.
            a = agents[0]
            was_timeout = a.poll() is None
            try:
                proc_res = a.finish()
            except Exception as e:  # noqa: BLE001
                proc_res = {"index": 1, "project": a.project, "exit_code": -1, "ok": False,
                            "timed_out": was_timeout, "duration_s": round(time.monotonic() - t_start, 3),
                            "first_output_s": a.first_output_s, "stdout_bytes": a.stdout_bytes,
                            "stderr_bytes": a.stderr_bytes, "stdout_tail": "", "stderr_tail": str(e),
                            "stdout_log": str(a.stdout_path), "stderr_log": str(a.stderr_path)}
            stderr_text = log_tail(str(a.stderr_path), max_bytes=2_000_000)
            markers: dict[int, dict[str, Any]] = {}
            for line in stderr_text.splitlines():
                m = re.search(r"QUEL_AGENT_RESULT index=(\d+) ok=([01]) first_output_ms=(-?\d+) duration_ms=(\d+)", line)
                if m:
                    markers[int(m.group(1))] = {
                        "ok": m.group(2) == "1",
                        "first_output_ms": int(m.group(3)),
                        "duration_ms": int(m.group(4)),
                    }
            stats_m = re.search(r"POOL_STATS daemons=(\d+) spawn_count=(\d+)", stderr_text)
            if stats_m:
                pooled_meta["daemons"] = int(stats_m.group(1))
                pooled_meta["spawn_count"] = int(stats_m.group(2))
            reclaim = []
            for line in stderr_text.splitlines():
                rm = re.search(r"POOL_RECLAIM pid=(\d+) freed_bytes=(\d+) freed_mib=([0-9.]+) active_turns=(\d+)", line)
                if rm:
                    reclaim.append({"pid": int(rm.group(1)), "freed_bytes": int(rm.group(2)),
                                    "freed_mib": float(rm.group(3)), "active_turns": int(rm.group(4))})
            pooled_meta["reclaim"] = reclaim
            lm_start = re.search(r"POOL_LINGER_START ts=([0-9.]+)", stderr_text)
            lm_end = re.search(r"POOL_LINGER_END ts=([0-9.]+)", stderr_text)
            if lm_start:
                pooled_meta["linger_start_ts"] = float(lm_start.group(1))
            if lm_end:
                pooled_meta["linger_end_ts"] = float(lm_end.group(1))
            for idx in range(1, len(projects) + 1):
                mk = markers.get(idx)
                if mk is not None:
                    ok = bool(mk["ok"])
                    first_s = round(mk["first_output_ms"] / 1000.0, 3) if mk["first_output_ms"] >= 0 else None
                    res = {
                        "index": idx, "project": projects[(idx - 1) % len(projects)],
                        "pid": proc_res.get("pid"), "exit_code": 0 if ok else 1, "ok": ok,
                        "timed_out": was_timeout, "duration_s": round(mk["duration_ms"] / 1000.0, 3),
                        "first_output_s": first_s,
                        "stdout_bytes": proc_res.get("stdout_bytes", 0),
                        "stderr_bytes": proc_res.get("stderr_bytes", 0),
                        "stdout_tail": proc_res.get("stdout_tail", ""),
                        "stderr_tail": stderr_text[-4000:],
                        "stdout_log": proc_res.get("stdout_log", ""),
                        "stderr_log": proc_res.get("stderr_log", ""),
                        "retries": 0,
                    }
                else:
                    res = {
                        "index": idx, "project": projects[(idx - 1) % len(projects)],
                        "pid": proc_res.get("pid"), "exit_code": proc_res.get("exit_code", -1),
                        "ok": False, "timed_out": was_timeout or proc_res.get("timed_out", False),
                        "duration_s": proc_res.get("duration_s", 0.0), "first_output_s": None,
                        "stdout_bytes": proc_res.get("stdout_bytes", 0),
                        "stderr_bytes": proc_res.get("stderr_bytes", 0),
                        "stdout_tail": proc_res.get("stdout_tail", ""),
                        "stderr_tail": stderr_text[-4000:],
                        "stdout_log": proc_res.get("stdout_log", ""),
                        "stderr_log": proc_res.get("stderr_log", ""),
                        "retries": 0,
                    }
                if res["timed_out"]:
                    res["ok"] = False
                res["failure_class"] = None if res["ok"] else classify_failure(res)
                results.append(res)

        # Retry an individual failed task for transient upstream errors (HTTP 500/502/503/529 etc.).
        retry_events: list[dict[str, Any]] = []
        task_retries = max(0, int(args.task_retries)) if args.arm == "base" else 0
        for idx, res in enumerate(list(results)):
            if res["ok"] or res.get("failure_class") != "provider_transient" or task_retries <= 0:
                continue
            spec = agent_specs[idx] if idx < len(agent_specs) else None
            if spec is None:
                continue
            for rt in range(1, task_retries + 1):
                print(f"  retrying agent {res['index']} (attempt {rt}/{task_retries}) "
                      f"after {args.task_retry_delay:.1f}s ...", file=sys.stderr)
                time.sleep(args.task_retry_delay)
                retry_agent = AgentRun(
                    spec["idx"], spec["project"], spec["cmd"], spec["wt"], spec["env"],
                    attempt_log_dir,
                    f"{args.arm}-{args.run_id}-r{attempt}-retry{rt}",
                )
                deadline_rt = time.monotonic() + args.timeout
                while retry_agent.poll() is None and time.monotonic() < deadline_rt:
                    time.sleep(0.1)
                was_timeout_rt = retry_agent.poll() is None
                if was_timeout_rt:
                    kill_pid_tree(retry_agent.pid)
                try:
                    r2 = retry_agent.finish()
                except Exception as e:  # noqa: BLE001
                    r2 = {"index": res["index"], "project": res["project"], "exit_code": -1,
                          "ok": False, "timed_out": was_timeout_rt,
                          "duration_s": round(time.monotonic() - t_start, 3),
                          "first_output_s": retry_agent.first_output_s,
                          "stdout_bytes": retry_agent.stdout_bytes,
                          "stderr_bytes": retry_agent.stderr_bytes,
                          "stdout_tail": "", "stderr_tail": str(e),
                          "stdout_log": str(retry_agent.stdout_path),
                          "stderr_log": str(retry_agent.stderr_path)}
                r2["timed_out"] = was_timeout_rt or r2.get("timed_out", False)
                if r2["timed_out"]:
                    r2["ok"] = False
                r2["failure_class"] = None if r2["ok"] else classify_failure(r2)
                retry_events.append({"agent": res["index"], "retry": rt,
                                     "ok": bool(r2["ok"]),
                                     "failure_class": r2.get("failure_class")})
                if r2["ok"]:
                    r2["retries"] = rt
                    r2["original_failure_class"] = res.get("failure_class")
                    results[idx] = r2
                    break
                res["retries"] = rt
                res["last_retry_failure_class"] = r2.get("failure_class")

        summary = summarize(samples, results, oom_start, oom_end)
        if args.arm == "base":
            summary["wall_time_s"] = wall_time_s
        else:
            summary["wall_time_s"] = round(max((r["duration_s"] for r in results), default=0.0), 3)
            summary["process_wall_time_s"] = wall_time_s
            summary["pool_daemons"] = pooled_meta.get("daemons")
            summary["pool_spawn_count"] = pooled_meta.get("spawn_count")
            summary["pool_reclaim"] = pooled_meta.get("reclaim", [])
            # Condition G / DV-E: resident PSS around the long idle-reclaim linger.
            if pooled_meta.get("linger_start_ts") is not None:
                alive_samples = [s for s in samples if s.get("agents_alive", 0) > 0]
                def nearest(ts: float) -> Optional[dict[str, Any]]:
                    return min(alive_samples, key=lambda s: abs(s.get("t", 0) - ts), default=None)
                before = nearest(pooled_meta["linger_start_ts"])
                after = nearest(pooled_meta.get("linger_end_ts", pooled_meta["linger_start_ts"]))
                if before:
                    summary["idle_reclaim_before_pss_mib"] = before.get("total_pss_mib")
                if after:
                    summary["idle_reclaim_after_pss_mib"] = after.get("total_pss_mib")
                if before and after:
                    summary["idle_reclaim_delta_mib"] = round(
                        after.get("total_pss_mib", 0.0) - before.get("total_pss_mib", 0.0), 2
                    )
                summary["idle_reclaim_before_ts"] = pooled_meta["linger_start_ts"]
                summary["idle_reclaim_after_ts"] = pooled_meta.get("linger_end_ts")
        summary["usability_max_lag_ms"] = usability["max_ms"]
        summary["usability_p95_lag_ms"] = usability["p95_ms"]
        summary["usability_note"] = usability["note"]
        summary["task_retry_count"] = len(retry_events)
        valid = (len(results) == len(projects) and all(r["ok"] for r in results)
                 and not any(r["timed_out"] for r in results))
        failed_classes = sorted({r["failure_class"] or "other" for r in results if not r["ok"]})
        transient = (not valid) and bool(failed_classes) and all(
            c in ("provider_transient", "warden_trace_collision") for c in failed_classes)
        return {
            "attempt": attempt,
            "valid": valid,
            "retryable": transient,
            "failure_classes": failed_classes,
            "retry_events": retry_events,
            "started_at": time.strftime("%Y-%m-%dT%H:%M:%S"),
            "summary": summary,
            "agents": results,
            "samples": samples,
        }
    finally:
        for a in agents:
            if a.poll() is None:
                kill_pid_tree(a.pid)
        if args.keep_worktrees:
            print(f"Kept worktrees under {work_base}", file=sys.stderr)
        else:
            for repo, dest in created:
                remove_worktree(repo, dest)
            shutil.rmtree(work_base, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser(description="Quel RAM benchmark harness")
    ap.add_argument("--arm", choices=["base", "quel"], required=True)
    ap.add_argument("--runtime", choices=["opencode", "devin"], default="opencode",
                    help="agent CLI runtime to benchmark")
    ap.add_argument("--run-id", required=True)
    ap.add_argument("--condition", default="", help="condition label for CSV (e.g. OC-A, DV-A)")
    ap.add_argument("--agents", type=int, default=5, help="number of concurrent agents")
    ap.add_argument("--projects", nargs="+", default=DEFAULT_PROJECTS)
    ap.add_argument("--model", default=None,
                    help="model id (default: opencode free model or devin swe-2-flash-medium)")
    ap.add_argument("--prompt", default=DEFAULT_PROMPT)
    ap.add_argument("--timeout", type=float, default=300.0, help="seconds per run")
    ap.add_argument("--interval", type=float, default=1.0, help="sampling interval seconds")
    ap.add_argument("--out", default="bench/results/2026-12-19")
    ap.add_argument("--opencode-bin", default=shutil.which("opencode") or "opencode")
    ap.add_argument("--devin-bin", default=shutil.which("devin") or "devin")
    ap.add_argument(
        "--examples-bin",
        default=str(REPO_ROOT / "target" / "release" / "examples" / "quel_bench_agent"),
    )
    ap.add_argument("--work-root", default="/tmp/quel-bench-worktrees")
    ap.add_argument("--keep-worktrees", action="store_true")
    ap.add_argument("--max-attempts", type=int, default=3,
                    help="max whole-run attempts for transient provider/warden failures (1 + 2 retries)")
    ap.add_argument("--retry-delay", type=float, default=5.0,
                    help="seconds to wait before a whole-run retry attempt")
    ap.add_argument("--task-retries", type=int, default=2,
                    help="retries for an individual task on transient provider error")
    ap.add_argument("--task-retry-delay", type=float, default=5.0,
                    help="seconds backoff before retrying an individual failed task")
    ap.add_argument("--launch-stagger", type=float, default=0.2,
                    help="delay between agent starts in seconds (5 agents -> <= 1s)")
    ap.add_argument("--reclaim-idle-s", type=int, default=None,
                    help="set QUEL_IDLE_RECLAIM_S for the quel pooled arm (idle reclaim conditions)")
    ap.add_argument("--linger-s", type=float, default=0.0,
                    help="keep the quel pooled process alive after turns so idle reaper can run")
    ap.add_argument("--allow-version-mismatch", action="store_true",
                    help="allow running even if CLI version differs from meta.json")
    args = ap.parse_args()
    if not args.model:
        args.model = DEFAULT_DEVIN_MODEL if args.runtime == "devin" else DEFAULT_MODEL

    # Fail fast on a broken or unsupported setup before creating worktrees or spending API quota.
    if os.environ.get("WARDEN_AUDIT_TRACE") or os.environ.get("WARDEN_TRACE"):
        print("ERROR: WARDEN_AUDIT_TRACE/WARDEN_TRACE must be unset for benchmark runs", file=sys.stderr)
        return 2
    cgroup_controllers = read_text("/sys/fs/cgroup/cgroup.controllers").split()
    if "memory" not in cgroup_controllers:
        print("ERROR: cgroup v2 memory controller is not available", file=sys.stderr)
        return 2
    warden_bin = shutil.which("warden")
    if not warden_bin:
        print("ERROR: warden not found on PATH", file=sys.stderr)
        return 2
    try:
        wdoc = subprocess.run([warden_bin, "doctor"], capture_output=True, text=True, timeout=30)
        if wdoc.returncode != 0 or "Status: READY" not in (wdoc.stdout + wdoc.stderr):
            print("ERROR: warden doctor is not READY", file=sys.stderr)
            return 2
    except (OSError, subprocess.TimeoutExpired) as exc:
        print(f"ERROR: warden doctor failed: {exc}", file=sys.stderr)
        return 2

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    base_projects = list(args.projects)
    if not base_projects:
        print("ERROR: no projects configured", file=sys.stderr)
        return 2
    n_agents = max(1, int(args.agents))
    projects = [base_projects[i % len(base_projects)] for i in range(n_agents)]
    if args.arm == "quel":
        args.examples_bin = str(Path(args.examples_bin).resolve())
        if not Path(args.examples_bin).is_file():
            print(f"ERROR: quel example binary not found: {args.examples_bin}", file=sys.stderr)
            return 2

    # Refuse to mix CLI versions into one results folder, and fail fast on a broken login.
    cli_bin = args.devin_bin if args.runtime == "devin" else args.opencode_bin
    if not shutil.which(cli_bin) and not Path(cli_bin).is_file():
        print(f"ERROR: {args.runtime} binary not found: {cli_bin}", file=sys.stderr)
        return 2
    if args.runtime == "devin":
        try:
            auth = subprocess.run([cli_bin, "auth", "status"], capture_output=True, text=True, timeout=20)
            auth_text = auth.stdout + auth.stderr
            if auth.returncode != 0 or "Logged in" not in auth_text:
                print(f"ERROR: devin login session is missing/broken: {auth_text.strip()[:240]}", file=sys.stderr)
                return 2
        except (OSError, subprocess.TimeoutExpired) as exc:
            print(f"ERROR: could not verify devin login: {exc}", file=sys.stderr)
            return 2
    if args.arm == "quel":
        path_bin = shutil.which(args.runtime)
        if path_bin and Path(path_bin).resolve() != Path(cli_bin).resolve():
            print(f"ERROR: --{args.runtime}-bin {cli_bin} differs from PATH {args.runtime} {path_bin}; "
                  f"refusing to mix CLI binaries", file=sys.stderr)
            return 3
        if path_bin:
            cli_bin = path_bin
    version = current_cli_version(cli_bin)
    if not version or version == "unknown":
        print(f"ERROR: could not read {args.runtime} version for {cli_bin}", file=sys.stderr)
        return 2
    expected = expected_runtime_version(out_dir, args.runtime)
    if expected and version != expected and not args.allow_version_mismatch:
        print(f"ERROR: {args.runtime} version mismatch: current '{version}' != recorded in meta.json '"
              f"{expected}'. Refusing to mix versions. Restore the original environment or pass "
              f"--allow-version-mismatch for a fresh results folder.", file=sys.stderr)
        return 3

    attempts_meta: list[dict[str, Any]] = []
    last_attempt: Optional[dict[str, Any]] = None
    for attempt in range(1, max(1, args.max_attempts) + 1):
        log_dir = out_dir / "logs" / f"{args.runtime}-{args.arm}-{args.run_id}" / f"attempt-{attempt}"
        rec = run_attempt(args, attempt, projects, log_dir, cli_bin)
        last_attempt = rec
        attempts_meta.append({
            "attempt": attempt,
            "valid": rec["valid"],
            "retryable": rec["retryable"],
            "failure_classes": rec["failure_classes"],
            "tasks_ok": rec["summary"].get("tasks_ok"),
            "tasks_total": rec["summary"].get("tasks_total"),
            "log_dir": str(log_dir),
        })
        if rec["valid"]:
            break
        print(f"ARM={args.arm} RUN={args.run_id} attempt={attempt} INVALID "
              f"failures={rec['failure_classes']} retryable={rec['retryable']}")
        if rec["retryable"] and attempt < args.max_attempts:
            print(f"  retrying whole run in {args.retry_delay:.0f}s ...")
            time.sleep(args.retry_delay)
        else:
            break

    assert last_attempt is not None
    summary = last_attempt["summary"]
    results = last_attempt["agents"]
    samples = last_attempt["samples"]
    tag = args.condition or args.arm
    run_doc = {
        "arm": args.arm,
        "condition": tag,
        "agents": n_agents,
        "pool_enabled": args.arm == "quel",
        "run_id": args.run_id,
        "valid": last_attempt["valid"],
        "retry_events": last_attempt.get("retry_events", []),
        "task_retry_count": len(last_attempt.get("retry_events", [])),
        "warden_audit_trace_env": os.environ.get("WARDEN_AUDIT_TRACE"),
        "failure_classes": last_attempt["failure_classes"],
        "attempt_used": last_attempt["attempt"],
        "attempts": attempts_meta,
        "runtime": args.runtime,
        "cli_version": version,
        "cli_bin": cli_bin,
        "opencode_version": version if args.runtime == "opencode" else None,
        "devin_version": version if args.runtime == "devin" else None,
        "opencode_bin": cli_bin if args.runtime == "opencode" else None,
        "devin_bin": cli_bin if args.runtime == "devin" else None,
        "started_at": last_attempt["started_at"],
        "model": args.model,
        "prompt": args.prompt,
        "timeout_s": args.timeout,
        "interval_s": args.interval,
        "launch_stagger_s": args.launch_stagger,
        "projects": projects,
        "summary": summary,
        "agent_results": results,
    }

    with open(out_dir / f"samples-{tag}-{args.run_id}.jsonl", "w") as f:
        for s in samples:
            f.write(json.dumps(s) + "\n")
    with open(out_dir / f"run-{tag}-{args.run_id}.json", "w") as f:
        json.dump(run_doc, f, indent=2)

    print(f"ARM={args.arm} RUNTIME={args.runtime} COND={tag} AGENTS={n_agents} RUN={args.run_id} "
          f"valid={last_attempt['valid']} attempt={last_attempt['attempt']} samples={len(samples)} "
          f"{args.runtime}='{version}' retries={run_doc['task_retry_count']} "
          f"attempts={len(attempts_meta)}")
    for k in (
        "peak_total_pss_mib",
        "peak_total_rss_mib",
        "swap_delta_mib",
        "zram_delta_mib",
        "total_mem_mb",
        "min_mem_available_mib",
        "psi_memory_some_stall_ms",
        "psi_memory_full_stall_ms",
        "psi_io_some_stall_ms",
        "disk_write_mb",
        "peak_process_count",
        "first_answer_s",
        "wall_time_s",
        "idle_reclaim_before_pss_mib",
        "idle_reclaim_after_pss_mib",
        "idle_reclaim_delta_mib",
        "usability_note",
        "tasks_ok",
        "tasks_total",
    ):
        if k in summary or k in ("swap_delta_mib", "zram_delta_mib", "total_mem_mb"):
            print(f"  {k}: {summary.get(k)}")
    for a in results:
        print(
            f"  agent {a['index']} exit={a['exit_code']} ok={a['ok']} "
            f"first_out={a['first_output_s']}s dur={a['duration_s']}s "
            f"out={a['stdout_bytes']}B err={a['stderr_bytes']}B timeout={a['timed_out']} "
            f"failure_class={a.get('failure_class')}"
        )
        if a.get("stderr_tail"):
            tail = a["stderr_tail"].strip().replace("\n", " | ")[:300]
            if tail:
                print(f"    stderr: {tail}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
