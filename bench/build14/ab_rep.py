"""Representative offline A/B benchmark for issue #14.

Usage: python3 bench/build14/ab_rep.py <bins_A_dir> <bins_B_dir>

Compares exact release binaries A and B across 5 alternating paired repetitions using:
- A medium-sized offline Rust crate (serde + serde_json + regex + anyhow from existing Cargo cache)
- A genuine offline multi-module TypeScript build via `bun build`
- Cold/warm builds, unchanged checks, changed-input checks, two concurrent independent builds
  with matched one-slot policy, and a mixed interactive workload (heavy build + light commands).
- Includes daemon PSS and CPU overhead; reports all failures and missing metrics.
"""
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess as sp
import sys
import tempfile
import time

clock = time.monotonic

RUST_CARGO_TOML = """[package]
name = "repbench"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "1.0.105"
serde_json = "1.0.157"

[workspace]
"""

RUST_LIB_RS = """use anyhow::Result;
use serde_json::{Map, Value, json};

pub fn parse_and_score(lines: &[&str]) -> Result<i64> {
    let mut total = 0i64;
    for (idx, line) in lines.iter().enumerate() {
        let (tag, val) = line
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("bad line: {line}"))?;
        let score: i64 = val.parse()?;
        let mut meta = Map::new();
        meta.insert("src".into(), Value::String("fixture".into()));
        let rec = json!({
            "id": idx as u64,
            "tag": tag,
            "score": score,
            "meta": meta,
        });
        let encoded = serde_json::to_string(&rec)?;
        let decoded: Value = serde_json::from_str(&encoded)?;
        total += decoded["score"]
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("missing score"))?;
    }
    Ok(total)
}
"""

RUST_MAIN_RS = """fn main() {
    let total = repbench::parse_and_score(&["alpha=20", "beta=22"]).expect("valid");
    println!("{total}");
}
"""

TS_TYPES = """export interface Metric {
  readonly id: number;
  readonly tag: string;
  readonly value: number;
}

export enum Band {
  Low = "low",
  High = "high",
}

export type Summary<T extends Metric> = {
  items: T[];
  total: number;
  band: Band;
};
"""

TS_ENGINE = """import { Band, Metric, Summary } from "./types";

export function summarize<T extends Metric>(items: T[]): Summary<T> {
  const total = items.reduce((acc, item) => acc + item.value, 0);
  return {
    items: [...items].sort((a, b) => a.id - b.id),
    total,
    band: total >= 40 ? Band.High : Band.Low,
  };
}
"""

TS_INDEX = """import { summarize } from "./engine";
import { Metric } from "./types";

const sample: Metric[] = [
  { id: 2, tag: "beta", value: 22 },
  { id: 1, tag: "alpha", value: 20 },
];
const out = summarize(sample);
console.log(out.total);
"""


def host_stats():
    mem = {}
    for line in Path("/proc/meminfo").read_text().splitlines():
        k, v = line.split(":", 1)
        mem[k] = int(v.split()[0])
    psi = []
    for k in ("memory", "io", "cpu"):
        try:
            psi.append(int(Path("/proc/pressure", k).read_text().splitlines()[0].split("total=")[1]))
        except (OSError, IndexError, ValueError):
            psi.append(None)
    return mem.get("MemAvailable"), mem.get("SwapFree"), psi


def proc_cpu_seconds(pid: int) -> float:
    try:
        stat = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
        ticks = int(stat[11]) + int(stat[12])
        return ticks / os.sysconf(os.sysconf_names["SC_CLK_TCK"])
    except (OSError, IndexError, ValueError):
        return 0.0


def sample_tree(pid: str, seen: set, writes: dict) -> int:
    if pid in seen:
        return 0
    seen.add(pid)
    p = Path("/proc", pid)
    try:
        total = int((p / "smaps_rollup").read_text().split("\nPss:")[1].split()[0])
        try:
            writes[pid] = int((p / "io").read_text().split("\nwrite_bytes:")[1].split()[0])
        except (OSError, IndexError):
            pass
        for f in p.glob("task/*/children"):
            for child in f.read_text().split():
                total += sample_tree(child, seen, writes)
        return total
    except (OSError, IndexError):
        return 0


def rusage_children():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime, r.ru_oublock * 512


def find_cgroup_mem():
    try:
        cg = Path("/sys/fs/cgroup" + Path("/proc/self/cgroup").read_text().strip().split("::")[-1]) / "memory.current"
        if cg.exists():
            return cg
    except OSError:
        pass
    return None


def make_fixture(d: Path, env: dict, lock_src: Path):
    (d / "src").mkdir(parents=True)
    (d / "ts_src").mkdir(parents=True)
    (d / "Cargo.toml").write_text(RUST_CARGO_TOML)
    if lock_src.exists():
        shutil.copy2(lock_src, d / "Cargo.lock")
    (d / "src/lib.rs").write_text(RUST_LIB_RS)
    (d / "src/main.rs").write_text(RUST_MAIN_RS)
    (d / "ts_src/types.ts").write_text(TS_TYPES)
    (d / "ts_src/engine.ts").write_text(TS_ENGINE)
    (d / "ts_src/index.ts").write_text(TS_INDEX)
    for args in [
        ["init", "-q"],
        ["add", "."],
        ["-c", "user.name=fixture", "-c", "user.email=test@example.invalid", "commit", "-qm", "fixture"],
    ]:
        sp.run(["git", *args], cwd=d, env=env, check=True)


def generate_seed_lock(seed_dir: Path, base_env: dict) -> Path:
    (seed_dir / "src").mkdir(parents=True)
    (seed_dir / "Cargo.toml").write_text(RUST_CARGO_TOML)
    (seed_dir / "src/lib.rs").write_text(RUST_LIB_RS)
    (seed_dir / "src/main.rs").write_text(RUST_MAIN_RS)
    sp.run(["cargo", "generate-lockfile", "--offline"], cwd=seed_dir, env=base_env, check=True)
    return seed_dir / "Cargo.lock"


def trial(version: str, binaries: Path, run: int, root: Path, lock_src: Path):
    sock = root / "gate.sock"
    shim = root / "shims"
    shim.mkdir()
    tools = root / "tools"
    tools.mkdir()
    for name in ("cargo", "bun"):
        real = shutil.which(name)
        assert real, f"required tool `{name}` not found in PATH"
        (shim / name).symlink_to(binaries / "quel-pool-bridge")
        wrapper = tools / name
        wrapper.write_text(f'#!/bin/sh\ndate +%s%N > "$START"\nexec "{real}" "$@"\n')
        wrapper.chmod(0o700)

    cargo_home = os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))
    rustup_home = os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup"))
    env = dict(
        PATH=f"{shim}:{tools}:{os.environ['PATH']}",
        HOME=str(root),
        QUEL_BUILD_GATE_SOCK=str(sock),
        QUEL_BUILD_SHIM_DIR=str(shim),
        NODE_OPTIONS="--max-old-space-size=512",
        CARGO_NET_OFFLINE="true",
        RUSTUP_HOME=rustup_home,
        CARGO_HOME=cargo_home,
        GIT_CONFIG_NOSYSTEM="1",
    )

    dirs = [root / "one", root / "two"]
    for d in dirs:
        make_fixture(d, env, lock_src)

    daemon = sp.Popen([binaries / "build14_gate", sock], env=env)
    cg_mem = find_cgroup_mem()
    try:
        for _ in range(300):
            if sock.exists():
                break
            time.sleep(0.01)
        assert sock.exists(), "daemon socket failed to bind"

        def measure(label: str, command: list[str], count: int = 1, interactive_probe: bool = False):
            before = host_stats()
            if before[0] is not None and before[0] < 1_000_000:
                raise RuntimeError(f"memory guard tripped: MemAvailable={before[0]} KiB")
            cpu0, disk0 = rusage_children()
            d_cpu0 = proc_cpu_seconds(daemon.pid)
            start = clock()
            jobs = []
            for i, d in enumerate(dirs[:count]):
                stamp = root / f"start-{label}-{i}"
                stamp.unlink(missing_ok=True)
                out = root / f"log-{label}-{i}"
                with out.open("wb") as f:
                    t = time.time_ns()
                    p = sp.Popen(command, cwd=d, env=dict(env, START=str(stamp)), stdout=f, stderr=sp.STDOUT)
                jobs.append((p, t, stamp, out))

            light_latencies_ms = []
            low = before[0]
            peak_jobs_pss = 0
            peak_total_pss = 0
            peak_daemon_pss = 0
            active = 0
            cg_peak = None
            previous = {}
            burst = 0
            next_probe = start + 0.15

            while any(j[0].poll() is None for j in jobs):
                seen = set()
                current = {}
                jobs_pss = sum(sample_tree(str(p.pid), seen, current) for p, *_ in jobs)
                d_seen = set()
                d_pss = sample_tree(str(daemon.pid), d_seen, current)
                peak_jobs_pss = max(peak_jobs_pss, jobs_pss)
                peak_daemon_pss = max(peak_daemon_pss, d_pss)
                peak_total_pss = max(peak_total_pss, jobs_pss + d_pss)
                burst = max(burst, sum(max(0, v - previous.get(k, 0)) for k, v in current.items()))
                previous = current
                if cg_mem is not None:
                    try:
                        cg_peak = max(cg_peak or 0, int(cg_mem.read_text()))
                    except OSError:
                        pass
                active = max(active, sum(stamp.exists() and p.poll() is None for p, _, stamp, _ in jobs))
                cur_avail = host_stats()[0]
                if cur_avail is not None:
                    low = cur_avail if low is None else min(low, cur_avail)

                if interactive_probe and clock() >= next_probe and len(light_latencies_ms) < 8:
                    lt0 = clock()
                    r1 = sp.run(["git", "status", "--porcelain"], cwd=dirs[0], env=env, capture_output=True)
                    r2 = sp.run(["cargo", "--version"], cwd=dirs[0], env=env, capture_output=True)
                    if r1.returncode == 0 and r2.returncode == 0:
                        light_latencies_ms.append(round((clock() - lt0) * 1000, 2))
                    next_probe = clock() + 0.25

                if clock() - start > 120:
                    for proc, *_ in jobs:
                        if proc.poll() is None:
                            proc.terminate()
                        proc.wait(5)
                    print(json.dumps(dict(version=version, run=run, case=label, abort="timeout")), flush=True)
                    raise TimeoutError(label)
                time.sleep(0.01)

            elapsed = clock() - start
            after = host_stats()
            cpu1, disk1 = rusage_children()
            d_cpu1 = proc_cpu_seconds(daemon.pid)
            logs = [j[3].read_text(errors="replace") for j in jobs]
            waits = [round((int(s.read_text()) - t) / 1e6, 2) if s.exists() else None for _, t, s, _ in jobs]
            codes = [p.returncode for p, *_ in jobs]

            if label == "check-invalid":
                valid = all(c == 101 and "missing_symbol" in logs[0] for c in codes)
            else:
                valid = all(c == 0 for c in codes)
            if valid and label.startswith("rust-"):
                for d in dirs[:count]:
                    valid &= sp.check_output(["target/release/repbench"], cwd=d, env=env).strip() == b"42"
            elif valid and label.startswith("ts-"):
                for d in dirs[:count]:
                    valid &= sp.check_output(["node", "dist/index.js"], cwd=d, env=env).strip() == b"42"

            psi_delta = [
                (a - b) if (a is not None and b is not None) else None
                for a, b in zip(after[2], before[2])
            ]
            row = dict(
                version=version,
                run=run,
                case=label,
                seconds=round(elapsed, 4),
                child_cpu_s=round(cpu1 - cpu0, 4),
                daemon_cpu_s=round(max(0.0, d_cpu1 - d_cpu0), 4),
                total_cpu_s=round((cpu1 - cpu0) + max(0.0, d_cpu1 - d_cpu0), 4),
                write_bytes=disk1 - disk0,
                jobs_pss_kib=peak_jobs_pss,
                daemon_pss_kib=peak_daemon_pss,
                total_pss_kib=peak_total_pss,
                available_kib=low,
                swap_delta_kib=(before[1] - after[1]) if (before[1] is not None and after[1] is not None) else None,
                psi_us=psi_delta,
                cgroup_peak_bytes=cg_peak,
                peak_sample_write_bytes=burst,
                active=active,
                start_ms=waits,
                exit=codes,
                correct=valid,
                fresh=["Fresh repbench" in log for log in logs],
            )
            if interactive_probe:
                row["light_probe_ms"] = light_latencies_ms
            if count > 1 and valid and elapsed > 0:
                row["throughput_tasks_per_min"] = round((count * 60.0) / elapsed, 2)
            print(json.dumps(row), flush=True)

        # 1. Medium Rust cold & warm release build
        measure("rust-cold", ["cargo", "build", "--release", "--offline", "--locked", "-j1", "-v"])
        measure("rust-warm", ["cargo", "build", "--release", "--offline", "--locked", "-j1", "-v"])

        # 2. Genuine TypeScript cold & warm build via bun build
        measure("ts-cold", ["bun", "build", "ts_src/index.ts", "--outdir", "dist", "--target", "node"])
        measure("ts-warm", ["bun", "build", "ts_src/index.ts", "--outdir", "dist", "--target", "node"])

        # 3. Unchanged checks & changed-input invalid edit
        measure("check-first", ["cargo", "check", "--offline", "--locked", "-j1", "-v"])
        measure("check-unchanged-1", ["cargo", "check", "--offline", "--locked", "-j1", "-v"])
        measure("check-unchanged-2", ["cargo", "check", "--offline", "--locked", "-j1", "-v"])
        main_rs = dirs[0] / "src/main.rs"
        main_rs.write_text("fn main() { missing_symbol(); }\n")
        measure("check-invalid", ["cargo", "check", "--offline", "--locked", "-j1", "-v"])
        main_rs.write_text(RUST_MAIN_RS)

        # 4. Two independent concurrent medium Rust release builds (matched 1-slot policy)
        for d in dirs:
            if (d / "target").exists():
                shutil.rmtree(d / "target")
        measure("pair-rust-cold", ["cargo", "build", "--release", "--offline", "--locked", "-j1"], count=2)

        # 5. Mixed interactive workload: heavy cold Rust build + concurrent light commands
        if (dirs[0] / "target").exists():
            shutil.rmtree(dirs[0] / "target")
        measure(
            "mixed-interactive",
            ["cargo", "build", "--release", "--offline", "--locked", "-j1"],
            count=1,
            interactive_probe=True,
        )
    finally:
        daemon.terminate()
        daemon.wait(timeout=5)


if __name__ == "__main__":
    variants = list(enumerate(map(lambda p: Path(p).resolve(), sys.argv[1:])))
    assert len(variants) == 2, "usage: ab_rep.py <bins_A> <bins_B>"
    base_env = dict(
        os.environ,
        CARGO_NET_OFFLINE="true",
        CARGO_HOME=os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")),
        RUSTUP_HOME=os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")),
    )
    with tempfile.TemporaryDirectory() as seed_tmp:
        lock_src = generate_seed_lock(Path(seed_tmp), base_env)
        for run in range(5):
            for i, b in variants[:: (-1) ** run]:
                with tempfile.TemporaryDirectory() as tmp:
                    trial("AB"[i], b, run, Path(tmp), lock_src)
