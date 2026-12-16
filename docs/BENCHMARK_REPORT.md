# Quel TUI Benchmark Report

- **Date:** 2026-12-16 05:06 UTC
- **Git SHA:** `872ca74`
- **Host / Kernel:** `Linux 7.2.15-4-omarchy (x86_64)`
- **Binary:** `target/release/quel` (**6.17 MiB** stripped release)

## Verified Measurements vs. Targets

| Metric | Measured | Target | Status |
|---|---:|---:|---|
| **Cold Startup (`--render-check`, 20 runs median)** | **6.45 ms** (min 5.87 ms, p95 8.07 ms) | `< 30.0 ms` | **PASS** |
| **Idle Memory (`smaps_rollup` PSS / VmRSS over 10.0s)** | **3.76 MiB PSS** (6.23 MiB RSS) | `< 20.0 MiB` | **PASS** |
| **Idle CPU (`/proc/<pid>/stat` over 10.0s)** | **0.0%** | `0.0%` (`<= 0.1%`) | **PASS** |
| **Omarchy JSON Status (`quel status --json`)** | `󰚩 0H·0W 0M` (`idle`) | Valid Waybar/Quickshell JSON | **PASS** |

## Reproduction Command
```bash
cargo build --release --workspace
python3 scripts/benchmark-tui.py --binary target/release/quel --runs 20 --idle-secs 10.0 --output docs/BENCHMARK_REPORT.md
```
