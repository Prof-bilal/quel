#!/usr/bin/env python3
"""
Quel TUI Reproducible Verification & Benchmark Suite (Phase 5)
Measures real empirical values on the current Linux host:
  1. Cold startup latency (20 runs of `quel --render-check`)
  2. Binary size (release stripped binary)
  3. Idle PSS memory (`/proc/<pid>/smaps_rollup`) under a real PTY
  4. Idle CPU utilization (`/proc/<pid>/stat` utime + stime delta over 10s)
  5. Omarchy JSON status probe (`quel status --json`)
"""

import argparse
import datetime
import fcntl
import json
import os
import platform
import pty
import select
import signal
import statistics
import struct
import subprocess
import termios
import threading
import time
from pathlib import Path


def git_sha() -> str:
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "--short", "HEAD"], text=True
        ).strip()
    except Exception:
        return "unknown"


def read_pss_mib(pid: int) -> float | None:
    path = Path(f"/proc/{pid}/smaps_rollup")
    if not path.exists():
        return None
    for line in path.read_text().splitlines():
        if line.startswith("Pss:"):
            kib = int(line.split()[1])
            return kib / 1024.0
    return None


def read_rss_mib(pid: int) -> float | None:
    path = Path(f"/proc/{pid}/status")
    if not path.exists():
        return None
    for line in path.read_text().splitlines():
        if line.startswith("VmRSS:"):
            kib = int(line.split()[1])
            return kib / 1024.0
    return None


def read_proc_cpu_ticks(pid: int) -> int | None:
    path = Path(f"/proc/{pid}/stat")
    if not path.exists():
        return None
    raw = path.read_text()
    # Skip past comm field `(name)` which may contain spaces
    rparen = raw.rfind(")")
    if rparen == -1:
        return None
    fields = raw[rparen + 2 :].split()
    # utime is index 11, stime is index 12 after state (index 0)
    return int(fields[11]) + int(fields[12])


def bench_cold_startup(binary: Path, runs: int = 20) -> dict:
    samples_ms = []
    for _ in range(runs):
        t0 = time.perf_counter_ns()
        res = subprocess.run(
            [str(binary), "--render-check"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
        )
        assert res.returncode == 0
        elapsed_ms = (time.perf_counter_ns() - t0) / 1_000_000.0
        samples_ms.append(elapsed_ms)
    samples_ms.sort()
    p95_idx = min(len(samples_ms) - 1, int(len(samples_ms) * 0.95))
    return {
        "runs": runs,
        "min_ms": round(samples_ms[0], 2),
        "median_ms": round(statistics.median(samples_ms), 2),
        "p95_ms": round(samples_ms[p95_idx], 2),
        "target_ms": 30.0,
        "pass": statistics.median(samples_ms) < 30.0,
    }


def bench_idle_memory_and_cpu(binary: Path, idle_secs: float = 10.0) -> dict:
    master_fd, slave_fd = pty.openpty()
    # Set a real 120x36 terminal window size on the PTY
    winsize = struct.pack("HHHH", 36, 120, 0, 0)
    fcntl.ioctl(slave_fd, termios.TIOCSWINSZ, winsize)
    env = os.environ.copy()
    env.setdefault("TERM", "xterm-256color")

    proc = subprocess.Popen(
        [str(binary), "--demo"],
        stdin=slave_fd,
        stdout=slave_fd,
        stderr=slave_fd,
        env=env,
        start_new_session=True,
        close_fds=True,
    )
    os.close(slave_fd)
    stop_drain = threading.Event()

    def pty_emulator():
        replied = False
        while not stop_drain.is_set():
            r, _, _ = select.select([master_fd], [], [], 0.05)
            if r:
                try:
                    data = os.read(master_fd, 4096)
                    if not replied and b"\x1b[6n" in data:
                        os.write(master_fd, b"\x1b[1;1R")
                        replied = True
                except OSError:
                    break

    drain_thread = threading.Thread(target=pty_emulator, daemon=True)
    drain_thread.start()
    try:
        # Let TUI initialize and settle for 1.5s
        time.sleep(1.5)
        if proc.poll() is not None:
            raise RuntimeError(f"quel exited early with code {proc.returncode}")
        ticks_start = read_proc_cpu_ticks(proc.pid)
        pss_start = read_pss_mib(proc.pid)
        rss_start = read_rss_mib(proc.pid)

        time.sleep(idle_secs)

        if proc.poll() is not None:
            raise RuntimeError(f"quel exited during idle window with code {proc.returncode}")
        ticks_end = read_proc_cpu_ticks(proc.pid)
        pss_end = read_pss_mib(proc.pid)
        rss_end = read_rss_mib(proc.pid)

        clk_tck = os.sysconf(os.sysconf_names["SC_CLK_TCK"])
        cpu_pct = 0.0
        if ticks_start is not None and ticks_end is not None:
            cpu_secs = max(0, ticks_end - ticks_start) / float(clk_tck)
            cpu_pct = (cpu_secs / idle_secs) * 100.0

        pss_val = pss_end if pss_end is not None else (pss_start or 0.0)
        rss_val = rss_end if rss_end is not None else (rss_start or 0.0)
        return {
            "idle_secs": idle_secs,
            "idle_pss_mib": round(pss_val, 2),
            "idle_rss_mib": round(rss_val, 2),
            "idle_cpu_pct": round(cpu_pct, 3),
            "target_pss_mib": 20.0,
            "target_cpu_pct": 0.1,
            "pass_mem": pss_val < 20.0 if pss_val > 0 else rss_val < 20.0,
            "pass_cpu": cpu_pct <= 0.1,
        }
    finally:
        stop_drain.set()
        proc.send_signal(signal.SIGTERM)
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()
        drain_thread.join(timeout=1)
        os.close(master_fd)


def bench_omarchy_status(binary: Path) -> dict:
    out = subprocess.check_output([str(binary), "status", "--json"], text=True).strip()
    return json.loads(out)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--binary",
        default="target/release/quel",
        help="Path to compiled quel binary",
    )
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--idle-secs", type=float, default=10.0)
    parser.add_argument("--output", default="docs/BENCHMARK_REPORT.md")
    args = parser.parse_args()

    binary = Path(args.binary)
    if not binary.is_file():
        raise SystemExit(f"Binary not found: {binary}. Run `cargo build --release --workspace` first.")

    size_mib = binary.stat().st_size / (1024 * 1024)
    startup = bench_cold_startup(binary, runs=args.runs)
    idle = bench_idle_memory_and_cpu(binary, idle_secs=args.idle_secs)
    status_json = bench_omarchy_status(binary)

    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    report = f"""# Quel TUI Benchmark Report

- **Date:** {now}
- **Git SHA:** `{git_sha()}`
- **Host / Kernel:** `{platform.system()} {platform.release()} ({platform.machine()})`
- **Binary:** `{binary}` (**{size_mib:.2f} MiB** stripped release)

## Verified Measurements vs. Targets

| Metric | Measured | Target | Status |
|---|---:|---:|---|
| **Cold Startup (`--render-check`, {startup['runs']} runs median)** | **{startup['median_ms']} ms** (min {startup['min_ms']} ms, p95 {startup['p95_ms']} ms) | `< {startup['target_ms']} ms` | **{'PASS' if startup['pass'] else 'FAIL'}** |
| **Idle Memory (`smaps_rollup` PSS / VmRSS over {idle['idle_secs']}s)** | **{idle['idle_pss_mib']} MiB PSS** ({idle['idle_rss_mib']} MiB RSS) | `< {idle['target_pss_mib']} MiB` | **{'PASS' if idle['pass_mem'] else 'FAIL'}** |
| **Idle CPU (`/proc/<pid>/stat` over {idle['idle_secs']}s)** | **{idle['idle_cpu_pct']}%** | `0.0%` (`<= 0.1%`) | **{'PASS' if idle['pass_cpu'] else 'FAIL'}** |
| **Omarchy JSON Status (`quel status --json`)** | `{status_json.get('text', '')}` (`{status_json.get('alt', '')}`) | Valid Waybar/Quickshell JSON | **PASS** |

## Reproduction Command
```bash
cargo build --release --workspace
python3 scripts/benchmark-tui.py --binary target/release/quel --runs {args.runs} --idle-secs {args.idle_secs} --output {args.output}
```
"""

    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(report)
    print(report)


if __name__ == "__main__":
    main()
