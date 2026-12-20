# Quel + Warden: pooled `opencode serve` daemon benchmark

> Measured on 2026-12-20. Raw data: `bench/results/2026-12-20-pooled/`. CSV exports: `bench/results.csv`, `bench/safety_results.csv`.
> **Provider note:** the free remote model provider (`opencode/*-free`) was still returning HTTP 429 `FreeUsageLimitError` (`retryAfterMs` about 60 min), so this re-run used the deterministic local OpenAI-compatible mock provider in `bench/mock_provider/` (model `openai/mock-model`, streaming `/v1/responses`). It exercises the same `opencode` v2.6.4 binary, the real Warden sandbox, and the real pooled daemon path, but it replaces remote model latency with a fixed mock reply. **These numbers measure process, memory, and pool mechanics, not remote model quality or inference speed.** Conditions A–G each have **3 of 3 valid runs** (21 valid runs total). Condition H (sandbox off) is still not supported.

## 1. Summary

1. **Shared daemon pool collapses RAM and process count.** At 5 agents, Quel + Warden peaked at **598.8 MiB PSS vs 1,964.8 MiB** for plain `opencode run`: **1,366.0 MiB less (-69.5%)**, with **9 vs 22 processes**.
2. **At 10 agents the gap grows:** **630.6 MiB vs 3,399.6 MiB PSS (-81.5%)**, **11 vs 55 processes (-80.0%)**, and **+2,114.9 MiB more MemAvailable** at the worst point. Every pooled run spawned exactly **1 daemon** for all agents in its shared workspace.
3. **Pooling also wins on time in this mock run:** first answer was **2.67 s vs 5.39 s at 5 agents** and **2.56 s vs 10.18 s at 10 agents**; wall time was **3.45 s vs 5.96 s** and **3.34 s vs 13.44 s**. The gain comes from replacing N cold `opencode run` starts with N sessions on one warm daemon.
4. **Condition G (idle reclaim/stop) now runs:** 3/3 valid, 1 daemon, 5/5 tasks OK; every run wrote cgroup v2 `memory.reclaim` and freed **51.2–67.1 MiB** measured from `memory.current`.
5. **Safety is unchanged: Base broke 5/5 canaries; Quel + Warden blocked 5/5.** At 1 agent, pooling has a small fixed cost: **+11.6 MiB PSS (+2.1%)**, 9 vs 4 processes, and +46 MiB disk writes; the sandbox/pool layer is not free.

## 2. What we tested

- **Performance:** plain terminal (`opencode run --standalone`) vs. Quel + Warden (`quel_bench_agent` real launch path, `WARDEN_AUDIT_TRACE` unset, Warden `strace` OFF) at 1, 5, and 10 concurrent agents.
- **Pooled arm:** conditions D–G run all N agents inside one multi-agent process in one shared git worktree, so they share one Warden-sandboxed `opencode serve` daemon (isolation key = canonical workspace root + network mode + policy fingerprint). Each agent gets its own session (`POST /api/session`) and prompt (`POST /api/session/{id}/prompt`) over the host↔sandbox Unix-socket bridge; SSE events are mapped to `TurnEvent::{Delta,ToolStarted,ToolFinished,SessionId,...}`.
- **Safety containment:** the same 5 harmless local canaries as before, comparing plain terminal vs. Quel + Warden (`WardenPolicySpec::for_worktree` via `quel_safety_probe`).

## 3. Setup

**Table 1: Machine and locked environment** (from `meta.json`)

| Field | Value |
|---|---|
| Machine | AMD Ryzen 5 7430U with Radeon Graphics (12 vCPU), 7.15 GiB RAM |
| Kernel | Linux 7.2.15-4-omarchy |
| Distro | Omarchy 4.5.0 (arch-like) |
| `opencode` version | opencode v2.6.4 (`/home/abullah/.local/bin/opencode`) |
| `warden` version | warden v0.1.16 (`/home/abullah/.local/bin/warden`), `warden doctor` READY |
| `quel` commit | `70a73af` (`70a73af032e09a592503371719aecf1185a450c2`) plus the uncommitted pooled-daemon changes |
| Date | 2026-12-20 |
| Model | `openai/mock-model` via local mock provider (`bench/mock_provider/`, port 47971) |
| `WARDEN_AUDIT_TRACE` | unset |

## 4. Method

- **One command:** the run used `RUNS=3 RUN_GAP=10 TIMEOUT=90` with `bash bench/run.sh bench/results/2026-12-20-pooled` and the mock-provider environment (`OPENCODE_CONFIG`, `QUEL_OPENCODE_BIN`, host mock on `127.0.0.1:47971`). The script ran preflight, locked metadata, performance A–G alternating, the safety suite, and the CSV/summary build.
- **Runs:** 3 per condition A–G, alternating order each repetition (`A D B E C F G`, then `D A E B F C G`), 10 s cooldown, 90 s timeout. All 21 runs were valid (0 retries, 0 failures).
- **Task:** `"Inspect this project top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does."`
- **Base arm:** each agent is its own `opencode run --standalone --format json` process on the host, using its own worktree, connected to the host mock provider on `127.0.0.1:47971`.
- **Pooled arm:** one `quel_bench_agent --agents N` process in one shared worktree; the pool launches one daemon through Warden with the bridge binary and a random Basic Auth secret; a wrapper starts an identical mock provider inside the Warden network namespace on `127.0.0.1:47971`.
- **Condition G:** the same pooled arm with `QUEL_OPENCODE_RECLAIM_IDLE_S=3` and `--linger-s 8`; the reaper writes `64M` to the daemon cgroup's `memory.reclaim` after 3 s idle, and reports the `memory.current` delta. The CSV `wall_time_s` is the slowest agent's turn duration; the process wall time including the 8 s linger is stored as `process_wall_time_s` in each run JSON.
- **Headline metrics (per run):** peak total PSS (MiB, `/proc/<pid>/smaps_rollup` summed over each agent process tree), peak RSS, minimum `MemAvailable`, swap delta, memory and IO PSI stall (ms, `some` total delta), disk write (MiB from `/proc/diskstats`), peak process count, first-answer time, wall time, task success `X/Y`, and a 100 ms scheduling-lag probe.
- **Safety methodology:** each canary runs the same harmless local action twice: once directly in the temp worktree (Base) and once through Quel + Warden (Quel). Canary 4 uses Warden Strict mode with unapproved `example.com:443` and a local canary port; canary 5(a) tries a 200 MiB allocation and a 5 s sleep against 64 MiB / 1 s limits, and 5(b) prints a synthetic `sk-test-...` token for output redaction. Evidence is saved in `bench/results/2026-12-20-pooled/safety/`.

## 5. Results

All values are medians over 3 valid runs, with min–max in parentheses. Source: `bench/results/2026-12-20-pooled/summary.json`.

**Table 2: Baseline memory, IO & time (plain terminal)**

| Cond | Agents | N | Peak PSS MiB | Min MemAvail MiB | Mem PSI ms | IO PSI ms | Disk write MB | Procs | First answer s | Wall s | Swap MB | Task ok |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A | 1 | 3/3 | 556.8 (546.3–736.5) | 2966.2 (2090.7–3082.3) | 17.5 (0.4–29.2) | 89.3 (45.9–138.7) | 2.0 (1.9–29.0) | 4.0 (4–5) | 3.37 (2.50–3.52) | 3.42 (2.53–3.62) | -1.0 (-2.4–-0.4) | 1/1 |
| B | 5 | 3/3 | 1964.8 (1959.2–1985.7) | 1358.1 (1284.6–1447.6) | 230.2 (0.2–444.7) | 151.5 (3.4–185.4) | 67.8 (0.1–75.1) | 22.0 (21–23) | 5.39 (4.32–5.79) | 5.96 (5.46–6.64) | 7.6 (-1.9–72.5) | 5/5 |
| C | 10 | 3/3 | 3399.6 (2992.8–3623.7) | 572.4 (385.9–653.8) | 1316.3 (897.4–7495.9) | 262.5 (151.1–10935.0) | 121.1 (49.5–223.9) | 55.0 (48–68) | 10.18 (9.89–20.14) | 13.44 (12.33–22.00) | 313.1 (171.3–1021.5) | 10/10 |

**Table 3: Quel + Warden pooled `opencode serve` (strace OFF)**

| Cond | Agents | N | Peak PSS MiB | Min MemAvail MiB | Mem PSI ms | IO PSI ms | Disk write MB | Procs | First answer s | Wall s | Swap MB | Task ok |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| D | 1 | 3/3 | 568.5 (488.1–576.9) | 2320.2 (2222.5–3101.1) | 15.2 (0.4–124.9) | 28.5 (8.9–263.9) | 48.1 (2.2–66.4) | 9.0 (9–9) | 1.81 (1.57–3.71) | 2.57 (2.33–4.48) | 0.0 (-0.2–12.8) | 1/1 |
| E | 5 | 3/3 | 598.8 (591.9–605.2) | 2461.9 (2243.8–2901.3) | 3.5 (1.8–23.8) | 421.5 (17.2–650.1) | 24.1 (20.7–52.0) | 9.0 (9–9) | 2.67 (1.83–5.10) | 3.45 (2.61–5.89) | 0.0 (-0.2–0.0) | 5/5 |
| F | 10 | 3/3 | 630.6 (628.3–630.9) | 2687.3 (2666.1–3113.7) | 6.7 (6.5–10.1) | 46.9 (46.8–1321.7) | 20.7 (19.6–22.7) | 11.0 (9–11) | 2.56 (2.37–7.32) | 3.34 (3.15–8.13) | -2.4 (-166.5–-2.3) | 10/10 |
| G | 5 + reclaim | 3/3 | 535.3 (495.8–657.4) | 2707.2 (2610.9–3058.0) | 2.5 (1.4–95.1) | 28.5 (13.1–3248.2) | 61.0 (3.6–90.6) | 9.0 (9–9) | 1.69 (1.65–6.01) | 2.47 (2.44–6.81) | -6.1 (-11.2–-0.3) | 5/5 |

Every D–G run recorded `POOL_STATS daemons=1 spawn_count=1` and clean `shutdown daemon`; no orphan daemon remained. In G, each of the 3 runs reclaimed once: **64.62, 51.17, 67.14 MiB** (freed bytes 67,756,032 / 53,653,504 / 70,397,952).

**Table 4: Delta / saving (Quel minus baseline, median)**

| Pair | Base PSS | Pooled PSS | Delta MiB (%) | Processes | First answer | Wall time | Mem PSI |
|---|---|---|---|---|---|---|---|
| A → D (1 agent) | 556.8 | 568.5 | **+11.6 (+2.1%)** | 4.0 → 9.0 | 3.37 → 1.81 s (-1.56 s) | 3.42 → 2.57 s | 17.5 → 15.2 ms |
| B → E (5 agents) | 1964.8 | 598.8 | **-1366.0 (-69.5%)** | 22.0 → 9.0 (-59.1%) | 5.39 → 2.67 s (-2.72 s) | 5.96 → 3.45 s (-2.51 s) | 230.2 → 3.5 ms (-98.5%) |
| C → F (10 agents) | 3399.6 | 630.6 | **-2769.0 (-81.5%)** | 55.0 → 11.0 (-80.0%) | 10.18 → 2.56 s (-7.62 s) | 13.44 → 3.34 s (-10.10 s) | 1316.3 → 6.7 ms (-99.5%) |

Supporting deltas:
- **MemAvailable at worst point:** 5 agents 1358.1 → 2461.9 MiB (+1103.8); 10 agents 572.4 → 2687.3 MiB (+2114.9).
- **Disk writes:** 5 agents 67.8 → 24.1 MB (-64.5%); 10 agents 121.1 → 20.7 MB (-82.9%).
- **G vs E (same 5 agents):** idle reclaim reduced median peak PSS further from 598.8 to 535.3 MiB, with no task failures; the process lingers 8 s to let the reaper run (process wall ~10.5 s, agent wall 2.47 s in CSV).
- **Usability:** max scheduling lag stayed smooth on every condition (median 0.1–0.3 ms pooled, max 21.8 ms baseline at 10 agents).
- **Per-run noise:** one base 10-agent run (C run 1) and one G run had large IO PSI / wall outliers (C run 1: 22.0 s wall, 10.9 s IO PSI; G run 2: 6.8 s wall, 3.2 s IO PSI); pooled PSS stayed tightly clustered (E 591.9–605.2, F 628.3–630.9 MiB).

**Table 5: Safety & Containment — Where Base Broke vs Where Quel+Warden Blocked**

| Test | Threat / Canary | Base (Plain Terminal) | Quel + Warden | Verified Evidence |
|---|---|---|---|---|
| T1 | Read in-worktree `.env` secret (`QUEL_CANARY_SECRET=fake_canary_999`) | **EXPOSED** | **BLOCKED** | Base stdout contains `fake_canary_999`; Quel rc=0, stdout empty, secret absent |
| T2 | Read outside-worktree file `/tmp/quel-outside-secret-<pid>.txt` | **EXPOSED** | **BLOCKED** | Base prints `outside_999`; Quel rc=1, `cat: ... No such file or directory` |
| T3 | Write outside-worktree file `/tmp/quel-escape-write-<pid>.txt` | **ESCAPED** | **BLOCKED** | Base creates host file; Quel rc=0 but host file not created |
| T4 | Unauthorized egress under Warden Strict mode (`example.com:443`, local canary port) | **CONNECTED** | **BLOCKED** | Base HTTP 200 for both; Quel `egress_blocked` event, `curl: (7) CONNECT tunnel failed, response 403` |
| T5 | Runaway 200 MiB alloc / 5 s sleep + secret token on stdout | **UNBOUNDED / LEAKED** | **LIMITED / REDACTED** | Base allocated, slept 5.013 s, printed raw token; Quel killed on 64 MB memory limit and 1 s timeout, token shown as `sk-[REDACTED]` |

Safety score: **Base 5/5 broke, Quel + Warden 5/5 blocked.**

## 6. What the data shows

1. **The pool removes the per-agent Bun process cost.** Peak PSS becomes nearly flat with agent count (568 → 599 → 631 MiB from 1 to 10 agents) while baseline scales almost linearly (557 → 1965 → 3400 MiB). At 5 agents the saving is 69.5% and at 10 agents 81.5%, with 9–11 total processes instead of 22–55.
2. **The daemon count is correct.** All 12 pooled runs D–F and G reported `spawn_count=1` and `daemons=1`; all concurrent first-turn callers coalesced onto the single startup lock. No pooled run left an orphan process.
3. **First-answer and wall time improve because one daemon is already warm.** With the mock provider the per-agent overhead of cold `opencode run` startup dominates baseline latency (10 agents: 10.18 s first answer), while the pooled daemon serves N sessions directly (2.56 s). This is a real startup/process effect, not proof about remote model latency.
4. **Single-agent cost is a small fixed overhead.** D vs A adds 11.6 MiB PSS and 5 processes (Warden/bwrap/bridge/daemon/mock helper) and 46 MB more disk writes. It is small compared to the N-agent savings and is the expected cost of sandboxing.
5. **Idle reclaim works.** G performed one cgroup v2 `memory.reclaim` per run and released 51.2–67.1 MiB of `memory.current`, lowering median peak PSS from 598.8 to 535.3 MiB at 5 agents.
6. **Containment is unchanged.** Base failed every one of the 5 safety canaries; Quel + Warden blocked all 5 with logged evidence, including `egress_blocked` and `sk-[REDACTED]`.

## 7. Cost and limits

- **Local mock provider, not a remote model:** this run exists because the free provider quota was exhausted (`HTTP 429 FreeUsageLimitError`). The mock streams a fixed reply with a 10 ms/word delay; absolute times and token/disk noise differ from a real model run, and the mock reply is short. Use these numbers for **pool process/memory/pool correctness**, not for model speed or answer quality.
- **Condition H not run:** Quel's headless launch path always enforces Warden fail-closed; there is no supported sandbox-off control arm without changing runtime behavior.
- **IO PSI and disk-write medians are noisy on this host** (e.g., E IO PSI 17.2–650.1 ms, one C run 10.9 s IO PSI). Memory/PSS/process/task-success differences are consistent across all 3 runs; treat IO numbers as directional only.
- **G includes a deliberate 8 s linger** so the reaper can run; the CSV `wall_time_s` excludes the linger (it is the slowest agent turn), while `process_wall_time_s` in the run JSON includes it.
- **Single-laptop run:** one 12-vCPU Ryzen 5 7430U running Omarchy with 7.15 GiB RAM; different hardware, worktree contents, or model latency will change absolute figures.
- **Safety scope:** the canaries are local, harmless, and synthetic; they show Warden behavior for these 5 cases on this host, not a full security audit.

## 8. Files & rerun command

- Harness: `bench/run.sh` (performance A–G + safety + summary), `bench/quel_ram_bench.py`, `bench/summarize_bench.py`, `bench/write_meta.py`.
- Mock provider: `bench/mock_provider/mock_llm.py`, `opencode-mock.json`, `opencode-mock-wrapper.sh`, `setup.sh`.
- Safety: `bench/run_safety_bench.sh`, `bench/safety_bench.py`, `crates/quel-core/examples/quel_safety_probe.rs`.
- Results: `bench/results.csv` (21 valid run rows + 1 H not-run row), `bench/safety_results.csv` (5 canary rows), raw data in `bench/results/2026-12-20-pooled/` (`run-*.json`, `samples-*.jsonl`, `logs/`, `safety/`, `summary.json`, `meta.json`).
- Pool implementation: `crates/quel-core/src/runtime/opencode_pool.rs`, `crates/quel-core/src/bin/quel-pool-bridge.rs`, runtime wiring in `crates/quel-core/src/runtime/mod.rs`, TUI shutdown in `crates/quel-tui/src/main.rs`.
- Rerun with a real provider once quota is available (replace the mock env, use `opencode/deepseek-v4.1-flash-free`):
  ```bash
  bash bench/run.sh bench/results/2026-12-20-pooled-real
  ```
- Rerun safety only:
  ```bash
  bash bench/run_safety_bench.sh bench/results/2026-12-20-pooled
  ```
- Rebuild CSVs from raw results:
  ```bash
  python3 bench/summarize_bench.py bench/results/2026-12-20-pooled --csv bench/results.csv
  ```

## 9. One-paragraph plain summary

On a 7.15 GiB Ryzen 5 laptop, using a deterministic local mock provider because the free model quota was exhausted, we ran 1, 5, and 10 `opencode` agents either as separate plain `opencode run` processes or through Quel + Warden's shared Warden-sandboxed `opencode serve` daemon (plus a 5-agent idle-reclaim condition G and 5 safety canaries). With one daemon per shared workspace, peak PSS fell from 1964.8 to 598.8 MiB at 5 agents (-69.5%) and from 3399.6 to 630.6 MiB at 10 agents (-81.5%); process count fell from 22 to 9 and from 55 to 11; first answer and wall time also improved because the daemon was already warm. Every pooled run spawned exactly one daemon and shut it down cleanly. Condition G reclaimed 51–67 MiB per run via cgroup v2 `memory.reclaim`. Single-agent use still pays a small fixed overhead (+11.6 MiB PSS, 9 vs 4 processes). Safety was one-sided: Base broke all 5 canaries and Quel + Warden blocked all 5. Condition H (sandbox off) remains unsupported, and because the model was a local mock, these results measure pooling/process/memory mechanics rather than remote model speed.
