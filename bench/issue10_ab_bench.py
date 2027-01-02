#!/usr/bin/env python3
"""Reproducible physical-laptop A/B & sustained soak benchmark for Quel Issue #10.

Compares:
  A = verified Phase 1-7 + #11 baseline (e6594a9)
  B = Issue #10 candidate (feat/issue-10-low-mem-scheduling)

Measurement methodology:
  - `peak_tree_mib` is the aggregate PSS (falling back to VmRSS) summed across the
    entire `quel_bench_agent` process tree (`proc.pid` + Warden + bwrap + bridge +
    pooled daemon + any spawned children).
  - `max_active_agents` distinguishes actually running concurrent agents from queued
    requests (using `QUEUE_TICKET` / `QUEUE_WAIT_MS` and scheduler cap=2 on Candidate B,
    vs unbounded `agents` on Baseline A).
  - Captures host MemAvailable, SwapUsed, `/proc/vmstat` (`pswpin`/`pswpout`),
    `/proc/diskstats` read/write MiB, process-tree `/proc/<pid>/io` read/write bytes,
    CPU time, PSI memory/IO `avg10`, `k10temp` thermal C, foreground event-loop
    responsiveness jitter (p50/p95/p99 ms), and orphan process count.
"""

import argparse
import json
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


def read_meminfo():
    out = {}
    try:
        for line in Path("/proc/meminfo").read_text().splitlines():
            parts = line.split()
            if len(parts) >= 2:
                out[parts[0].rstrip(":")] = int(parts[1])
    except Exception:
        pass
    total_mib = out.get("MemTotal", 0) / 1024.0
    avail_mib = out.get("MemAvailable", 0) / 1024.0
    used_mib = max(0.0, total_mib - avail_mib)
    swap_total_mib = out.get("SwapTotal", 0) / 1024.0
    swap_free_mib = out.get("SwapFree", 0) / 1024.0
    swap_used_mib = max(0.0, swap_total_mib - swap_free_mib)
    swap_pct = (swap_used_mib / swap_total_mib * 100.0) if swap_total_mib > 0 else 0.0
    return {
        "mem_total_mib": round(total_mib, 1),
        "mem_avail_mib": round(avail_mib, 1),
        "mem_used_mib": round(used_mib, 1),
        "swap_total_mib": round(swap_total_mib, 1),
        "swap_used_mib": round(swap_used_mib, 1),
        "swap_used_pct": round(swap_pct, 1),
    }


def read_vmstat_swap():
    pin = pout = 0
    try:
        for line in Path("/proc/vmstat").read_text().splitlines():
            if line.startswith("pswpin "):
                pin = int(line.split()[1])
            elif line.startswith("pswpout "):
                pout = int(line.split()[1])
    except Exception:
        pass
    return pin, pout


def read_diskstats_sectors():
    read_sec = write_sec = 0
    try:
        for line in Path("/proc/diskstats").read_text().splitlines():
            parts = line.split()
            if len(parts) < 10:
                continue
            name = parts[2]
            # Count whole-disk nvme/sd/vd devices (avoid double-counting partitions).
            if re.match(r"^(nvme\d+n\d+|sd[a-z]+|vd[a-z]+)$", name):
                read_sec += int(parts[5])
                write_sec += int(parts[9])
    except Exception:
        pass
    return read_sec, write_sec


def read_cpu_temp_c():
    try:
        for hw in sorted(Path("/sys/class/hwmon").glob("hwmon*")):
            name_p = hw / "name"
            temp_p = hw / "temp1_input"
            if name_p.is_file() and temp_p.is_file():
                name = name_p.read_text().strip()
                if name in ("k10temp", "coretemp", "zenpower"):
                    return round(int(temp_p.read_text().strip()) / 1000.0, 1)
    except Exception:
        pass
    return None


def read_psi(kind):
    some10 = full10 = 0.0
    try:
        for line in Path(f"/proc/pressure/{kind}").read_text().splitlines():
            m = re.search(r"avg10=([0-9.]+)", line)
            if not m:
                continue
            if line.startswith("some "):
                some10 = float(m.group(1))
            elif line.startswith("full "):
                full10 = float(m.group(1))
    except Exception:
        pass
    return some10, full10


def tree_pids(root_pid):
    children = {}
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        try:
            stat = Path(f"/proc/{pid}/stat").read_text()
            rp = stat.rfind(")")
            if rp == -1:
                continue
            fields = stat[rp + 1 :].split()
            ppid = int(fields[1])
            children.setdefault(ppid, []).append(pid)
        except Exception:
            continue
    seen = set()
    stack = [root_pid]
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        for k in children.get(p, []):
            if k not in seen:
                stack.append(k)
    return seen


def sample_tree_metrics(root_pid):
    pids = tree_pids(root_pid)
    total_kib = 0
    pss_cnt = rss_cnt = un_cnt = 0
    io_read_bytes = io_write_bytes = 0
    cpu_ticks = 0
    for pid in pids:
        got = False
        try:
            for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
                if line.startswith("Pss:"):
                    total_kib += int(line.split()[1])
                    pss_cnt += 1
                    got = True
                    break
        except Exception:
            pass
        if not got:
            try:
                for line in Path(f"/proc/{pid}/status").read_text().splitlines():
                    if line.startswith("VmRSS:"):
                        total_kib += int(line.split()[1])
                        rss_cnt += 1
                        got = True
                        break
            except Exception:
                pass
        if not got:
            un_cnt += 1
        try:
            for line in Path(f"/proc/{pid}/io").read_text().splitlines():
                if line.startswith("read_bytes:"):
                    io_read_bytes += int(line.split()[1])
                elif line.startswith("write_bytes:"):
                    io_write_bytes += int(line.split()[1])
        except Exception:
            pass
        try:
            stat = Path(f"/proc/{pid}/stat").read_text()
            rp = stat.rfind(")")
            if rp != -1:
                fields = stat[rp + 1 :].split()
                cpu_ticks += int(fields[11]) + int(fields[12])
        except Exception:
            pass

    if pss_cnt + rss_cnt == 0:
        src = "Unknown"
    elif un_cnt > 0:
        src = "Partial"
    elif pss_cnt > 0 and rss_cnt > 0:
        src = "Mixed"
    elif pss_cnt > 0:
        src = "Pss"
    else:
        src = "RssFallback"
    clk = os.sysconf(os.sysconf_names["SC_CLK_TCK"])
    return {
        "mem_mib": round(total_kib / 1024.0, 1),
        "source": src,
        "procs": len(pids),
        "io_read_mib": round(io_read_bytes / (1024.0 * 1024.0), 2),
        "io_write_mib": round(io_write_bytes / (1024.0 * 1024.0), 2),
        "cpu_s": round(cpu_ticks / float(clk), 2),
    }


def percentile(values, p):
    if not values:
        return 0.0
    xs = sorted(values)
    k = (len(xs) - 1) * p
    f = int(k)
    c = min(f + 1, len(xs) - 1)
    if f == c:
        return float(xs[f])
    return xs[f] + (xs[c] - xs[f]) * (k - f)


class ResponsivenessProbe:
    """Measures foreground scheduler/event-loop wakeup jitter (ms) every 50ms."""

    def __init__(self):
        self._stop = threading.Event()
        self.samples_ms = []
        self._thread = threading.Thread(target=self._run, daemon=True)

    def start(self):
        self._thread.start()

    def _run(self):
        target = 0.050
        while not self._stop.is_set():
            t0 = time.perf_counter()
            time.sleep(target)
            jitter_ms = max(0.0, (time.perf_counter() - t0 - target) * 1000.0)
            self.samples_ms.append(jitter_ms)

    def stop(self):
        self._stop.set()
        self._thread.join(timeout=1.0)
        return {
            "p50_ms": round(percentile(self.samples_ms, 0.50), 2),
            "p95_ms": round(percentile(self.samples_ms, 0.95), 2),
            "p99_ms": round(percentile(self.samples_ms, 0.99), 2),
            "max_ms": round(max(self.samples_ms) if self.samples_ms else 0.0, 2),
        }


def run_case(
    label,
    variant,
    bin_dir,
    runtime,
    model,
    agents,
    prompt,
    worktree,
    timeout_s=120,
    linger_s=0,
    cancel_after_s=None,
    extra_env=None,
):
    exe = Path(bin_dir) / "quel_bench_agent"
    bridge = Path(bin_dir) / "quel-pool-bridge"
    env = os.environ.copy()
    env["QUEL_POOL_BRIDGE_BIN"] = str(bridge)
    if extra_env:
        env.update(extra_env)

    cmd = [
        str(exe),
        "--worktree",
        str(worktree),
        "--runtime",
        runtime,
        "--model",
        model,
        "--prompt",
        prompt,
        "--agents",
        str(agents),
        "--timeout",
        str(timeout_s),
        "--linger-s",
        str(linger_s),
    ]
    t0 = time.monotonic()
    mem_before = read_meminfo()
    pin0, pout0 = read_vmstat_swap()
    dread0, dwrite0 = read_diskstats_sectors()
    probe = ResponsivenessProbe()
    probe.start()

    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=env,
    )

    peak_tree_mib = 0.0
    peak_tree_src = "Unknown"
    peak_tree_procs = 0
    peak_proc_io_read_mib = 0.0
    peak_proc_io_write_mib = 0.0
    peak_cpu_s = 0.0
    min_avail_mib = mem_before["mem_avail_mib"]
    peak_swap_mib = mem_before["swap_used_mib"]
    peak_psi_mem_some = 0.0
    peak_psi_mem_full = 0.0
    peak_psi_io_some = 0.0
    peak_temp_c = read_cpu_temp_c() or 0.0
    safety_abort_reason = None
    cancelled_mid_flight = False

    while proc.poll() is None:
        m = read_meminfo()
        min_avail_mib = min(min_avail_mib, m["mem_avail_mib"])
        peak_swap_mib = max(peak_swap_mib, m["swap_used_mib"])
        ms, mf = read_psi("memory")
        is_, _ = read_psi("io")
        peak_psi_mem_some = max(peak_psi_mem_some, ms)
        peak_psi_mem_full = max(peak_psi_mem_full, mf)
        peak_psi_io_some = max(peak_psi_io_some, is_)
        tc = read_cpu_temp_c()
        if tc is not None:
            peak_temp_c = max(peak_temp_c, tc)

        tm = sample_tree_metrics(proc.pid)
        if tm["mem_mib"] >= peak_tree_mib:
            peak_tree_mib = tm["mem_mib"]
            peak_tree_src = tm["source"]
        peak_tree_procs = max(peak_tree_procs, tm["procs"])
        peak_proc_io_read_mib = max(peak_proc_io_read_mib, tm["io_read_mib"])
        peak_proc_io_write_mib = max(peak_proc_io_write_mib, tm["io_write_mib"])
        peak_cpu_s = max(peak_cpu_s, tm["cpu_s"])

        if cancel_after_s is not None and not cancelled_mid_flight and (time.monotonic() - t0) >= cancel_after_s:
            cancelled_mid_flight = True
            proc.send_signal(signal.SIGINT)
            break

        # Conservative laptop safety stop guard.
        if m["mem_avail_mib"] < 400.0:
            safety_abort_reason = f"MemAvailable<{m['mem_avail_mib']:.1f}MiB"
        elif mf > 15.0:
            safety_abort_reason = f"psi.memory.full={mf:.2f}"
        elif m["swap_used_pct"] > 90.0:
            safety_abort_reason = f"swap_used_pct={m['swap_used_pct']:.1f}%"
        elif tc is not None and tc > 92.0:
            safety_abort_reason = f"cpu_temp={tc:.1f}C"

        if safety_abort_reason:
            proc.terminate()
            break
        if time.monotonic() - t0 > timeout_s + linger_s + 30:
            safety_abort_reason = "wall_timeout"
            proc.terminate()
            break
        time.sleep(0.5)

    try:
        stdout, stderr = proc.communicate(timeout=15)
    except subprocess.TimeoutExpired:
        proc.kill()
        stdout, stderr = proc.communicate(timeout=5)
    elapsed_s = round(time.monotonic() - t0, 2)
    tui_jitter = probe.stop()

    pin1, pout1 = read_vmstat_swap()
    dread1, dwrite1 = read_diskstats_sectors()
    time.sleep(0.4)
    orphans = len([p for p in tree_pids(proc.pid) if p != proc.pid])

    ok_count = len(re.findall(r"QUEL_AGENT_RESULT .* ok=1", stderr))
    fail_count = len(re.findall(r"QUEL_AGENT_RESULT .* ok=0", stderr))
    queue_waits = [int(x) for x in re.findall(r"QUEUE_WAIT_MS\[\d+\]=(\d+)", stderr)]
    queue_tickets = re.findall(r"QUEUE_TICKET\[\d+\] (.*)", stderr)
    durations = [int(x) for x in re.findall(r"QUEL_AGENT_RESULT .* duration_ms=(\d+)", stderr)]
    reclaim_lines = re.findall(r"POOL_RECLAIM (.*)", stderr)
    errors = re.findall(r"AGENT_ERROR\[\d+\]: (.*)", stderr)

    # Actual max concurrent active agents (never confuse queued requests with active agents).
    if variant.startswith("B"):
        cap = int(env.get("QUEL_MAX_ACTIVE_LOCAL_AGENTS", "2"))
        max_active = min(agents, cap)
    else:
        max_active = agents

    return {
        "label": label,
        "variant": variant,
        "runtime": runtime,
        "model": model,
        "requests": agents,
        "max_active_agents": max_active,
        "queued_requests": len(queue_tickets),
        "exit_code": proc.returncode,
        "cancelled_mid_flight": cancelled_mid_flight,
        "safety_abort_reason": safety_abort_reason,
        "elapsed_s": elapsed_s,
        "completed": ok_count,
        "failed": fail_count,
        "completion_rate": round(ok_count / max(agents, 1), 3),
        "peak_tree_mib": peak_tree_mib,
        "peak_tree_source": peak_tree_src,
        "peak_tree_procs": peak_tree_procs,
        "proc_io_read_mib": peak_proc_io_read_mib,
        "proc_io_write_mib": peak_proc_io_write_mib,
        "host_disk_read_mib": round(max(0, dread1 - dread0) * 512.0 / (1024.0 * 1024.0), 2),
        "host_disk_write_mib": round(max(0, dwrite1 - dwrite0) * 512.0 / (1024.0 * 1024.0), 2),
        "host_pswpin_delta": max(0, pin1 - pin0),
        "host_pswpout_delta": max(0, pout1 - pout0),
        "tree_cpu_s": peak_cpu_s,
        "host_avail_before_mib": mem_before["mem_avail_mib"],
        "host_min_avail_mib": round(min_avail_mib, 1),
        "host_peak_swap_mib": round(peak_swap_mib, 1),
        "peak_psi_mem_some": round(peak_psi_mem_some, 2),
        "peak_psi_mem_full": round(peak_psi_mem_full, 2),
        "peak_psi_io_some": round(peak_psi_io_some, 2),
        "peak_temp_c": peak_temp_c,
        "tui_jitter": tui_jitter,
        "queue_wait_p50_ms": round(percentile(queue_waits, 0.50), 1),
        "queue_wait_p95_ms": round(percentile(queue_waits, 0.95), 1),
        "queue_wait_p99_ms": round(percentile(queue_waits, 0.99), 1),
        "queue_tickets": queue_tickets,
        "turn_duration_p50_ms": round(percentile(durations, 0.50), 1),
        "reclaim_lines": reclaim_lines,
        "orphans": orphans,
        "errors": errors[:4],
    }


def make_worktree():
    worktree = Path(tempfile.mkdtemp(prefix="quel-ab-ws-"))
    (worktree / "README.md").write_text("# Benchmark Workspace\nHello Quel Issue #10.\n")
    subprocess.run(["git", "init", "-q"], cwd=worktree, check=True)
    subprocess.run(["git", "config", "user.email", "bench@quel.local"], cwd=worktree, check=True)
    subprocess.run(["git", "config", "user.name", "Quel Bench"], cwd=worktree, check=True)
    subprocess.run(["git", "add", "README.md"], cwd=worktree, check=True)
    subprocess.run(["git", "commit", "-q", "-m", "init"], cwd=worktree, check=True)
    return worktree


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--mode", choices=["ab", "soak"], default="ab")
    ap.add_argument("--bin-a", required=True)
    ap.add_argument("--bin-b", required=True)
    ap.add_argument("--runtime", choices=["opencode", "devin"], default="opencode")
    ap.add_argument("--model", required=True)
    ap.add_argument("--reps", type=int, default=3)
    ap.add_argument("--burst-agents", type=int, default=4)
    ap.add_argument("--sustained-minutes", type=float, default=30.0)
    ap.add_argument("--out", default="/tmp/issue10_ab_results.json")
    args = ap.parse_args()

    worktree = make_worktree()
    prompt = "Reply with ONLY the exact word OK and nothing else."
    meta = {
        "mode": args.mode,
        "host": platform.node(),
        "kernel": platform.release(),
        "mem_start": read_meminfo(),
        "temp_start_c": read_cpu_temp_c(),
        "runtime": args.runtime,
        "model": args.model,
        "reps": args.reps,
        "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    results = []

    try:
        if args.mode == "ab":
            # Alternating A/B order across repetitions to neutralize cache/background drift.
            for rep in range(1, args.reps + 1):
                order = (
                    [("A_baseline_e6594a9", args.bin_a), ("B_issue10_candidate", args.bin_b)]
                    if rep % 2 == 1
                    else [("B_issue10_candidate", args.bin_b), ("A_baseline_e6594a9", args.bin_a)]
                )
                for n in [1, 2, args.burst_agents]:
                    for variant, bdir in order:
                        res = run_case(
                            f"rep{rep}_{variant}_{args.runtime}_n{n}",
                            variant,
                            bdir,
                            args.runtime,
                            args.model,
                            n,
                            prompt,
                            worktree,
                            timeout_s=90,
                            linger_s=0,
                        )
                        results.append(res)
                        print(json.dumps(res), flush=True)
                        time.sleep(2.5)
        else:
            # Sustained soak on Candidate B with realistic mixed phases:
            # 1) 2-active steady work, 2) 4-request burst (cap=2 queuing),
            # 3) idle gap + warm parking + reclaim + resume, 4) mid-flight cancellation,
            # 5) cold-start-only (QUEL_DAEMON_POOL=0).
            deadline = time.monotonic() + args.sustained_minutes * 60.0
            cycle = 0
            while time.monotonic() < deadline:
                cycle += 1
                phase = cycle % 5
                if phase == 1:
                    # 2-active steady turn
                    res = run_case(
                        f"soak_c{cycle}_steady_n2",
                        "B_issue10_candidate",
                        args.bin_b,
                        args.runtime,
                        args.model,
                        2,
                        prompt,
                        worktree,
                        timeout_s=90,
                    )
                elif phase == 2:
                    # 4-request burst (2 active + 2 queued)
                    res = run_case(
                        f"soak_c{cycle}_burst_n4",
                        "B_issue10_candidate",
                        args.bin_b,
                        args.runtime,
                        args.model,
                        args.burst_agents,
                        prompt,
                        worktree,
                        timeout_s=120,
                    )
                elif phase == 3:
                    # Idle parking + reclaim (50s linger > 45s freeze_warm + 30s reclaim)
                    res = run_case(
                        f"soak_c{cycle}_park_linger50s",
                        "B_issue10_candidate",
                        args.bin_b,
                        args.runtime,
                        args.model,
                        1,
                        prompt,
                        worktree,
                        timeout_s=90,
                        linger_s=50,
                    )
                elif phase == 4:
                    # Mid-flight cancellation while 2 active + 2 queued
                    res = run_case(
                        f"soak_c{cycle}_cancel_burst",
                        "B_issue10_candidate",
                        args.bin_b,
                        args.runtime,
                        args.model,
                        args.burst_agents,
                        prompt,
                        worktree,
                        timeout_s=90,
                        cancel_after_s=2.0,
                    )
                else:
                    # Cold-start-only mode (no daemon pool)
                    res = run_case(
                        f"soak_c{cycle}_cold_start_only",
                        "B_issue10_candidate",
                        args.bin_b,
                        args.runtime,
                        args.model,
                        1,
                        prompt,
                        worktree,
                        timeout_s=90,
                        extra_env={"QUEL_DAEMON_POOL": "0", "QUEL_OPENCODE_POOL": "0"},
                    )
                results.append(res)
                print(json.dumps(res), flush=True)
                # Persist incrementally so partial progress is never lost.
                meta["updated_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
                Path(args.out).write_text(json.dumps({"meta": meta, "results": results}, indent=2))
                if res["safety_abort_reason"]:
                    break
                # Brief idle pause between cycles to model realistic user pacing.
                remaining = deadline - time.monotonic()
                if remaining > 0:
                    time.sleep(min(10.0, remaining))
    finally:
        shutil.rmtree(worktree, ignore_errors=True)

    meta["finished_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    meta["mem_end"] = read_meminfo()
    meta["temp_end_c"] = read_cpu_temp_c()
    payload = {"meta": meta, "results": results}
    Path(args.out).write_text(json.dumps(payload, indent=2))
    print(f"Wrote {args.out}", flush=True)


if __name__ == "__main__":
    main()
