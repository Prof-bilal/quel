# Quel + Warden Multi-Runtime Benchmark — `opencode` and `devin`

**Date:** 2026-12-21  
**Canonical raw data:** `bench/results/2026-12-21-multi-runtime/`  
**CSV exports:** `bench/results.csv` (36 rows: 15 valid devin, 11 valid opencode, 10 opencode `INVALID (quota)`), `bench/safety_results.csv` (5 canaries)  
**Repository state:** commit `f0c6b6f8bc24e33fba3bf436612f4a7b9e3211f6`, **dirty worktree**; no merge or push was performed.

> **Provider/quota note.** The canonical `opencode` tables below use the **real free provider**, model `opencode/deepseek-v4.1-flash-free`, on `opencode v2.6.4`. The free tier hit `FreeUsageLimitError` mid-run after 49 successful agent turns. All 3 repetitions per condition were attempted (21 rows): **11 valid runs and 10 rows marked `INVALID (quota)`**, excluded from medians. Opencode medians therefore rest on **n=1–2 valid runs** per condition (n=2 for A/B/D/E, n=1 for C/F/G). Results from the earlier local mock provider are preserved separately in `bench/results/2026-12-21-opencode-mock/` and are not used in this report.
>
> **Devin** ran on the real Devin CLI and real `swe-2-flash-medium` model with 3/3 valid runs in every condition. Devin auto-updated mid-run during attempt 1 from `3000.17.20 (5f23852263c1)` to `3000.17.27 (42de450d5a72)`. The preflight version lock refused to mix versions, so the final canonical run was repeated from scratch under the locked new version. Attempt 1's exported CSV, safety CSV, and full run log are kept in `bench/results/2026-12-21-attempt1-real-opencode-quota-drift/`; its raw JSON directory was accidentally removed during cleanup before the final rerun. That directory also retains **10 valid real-provider opencode runs and 11 `INVALID (quota)` runs** as earlier supporting evidence.

## 1. Executive Summary

1. **Shared daemon pooling collapses memory and process count on both runtimes.**
   - **opencode, 5 agents:** peak PSS fell from **2,046.9 to 533.6 MiB (-73.9%)**, total committed from **2,064.1 to 533.6 MiB (-74.1%)**, and processes from **23 to 10 (-56.5%)**.
   - **opencode, 10 agents:** peak PSS fell from **3,896.7 to 552.4 MiB (-85.8%)**, total committed from **4,418.7 to 552.4 MiB (-87.5%)**, and processes from **49 to 10 (-79.6%)**.
   - **devin, 5 agents:** peak PSS fell from **2,063.7 to 350.4 MiB (-83.0%)**, total committed from **2,063.7 to 350.4 MiB (-83.0%)**, and processes from **49 to 8 (-83.7%)**.
2. **Single-agent trade-offs differ by CLI.** On `opencode`, pooling lowers memory at 1 agent (**542.3 → 491.2 MiB PSS, -9.4%**) but adds processes (**5.0 → 10.5**) and latency (**4.80 → 7.88 s first answer; 7.83 → 9.50 s wall**). On `devin`, pooling also lowers memory at 1 agent (**636.6 → 276.8 MiB PSS, -56.5%; 5 → 7 processes**), because the plain `devin` CLI is much heavier than the pooled ACP daemon.
3. **Pooled time is not a universal win.** On real opencode, first answer and wall time improve at 5 and 10 agents because one warm daemon replaces N cold starts, but both are slower at 1 agent. On devin, first answer is faster at 5 agents (**5.85 → 3.47 s, -2.38 s**), but wall time is slower (**8.12 → 18.30 s, +10.18 s**) because the pooled ACP path adds session/daemon completion and shutdown time. Report memory/process savings as the main result; do not claim a universal speed win.
4. **Idle cgroup v2 `memory.reclaim` lowers resident idle PSS.** `OC-G` (valid n=1) resident PSS fell from **515.0 → 492.74 MiB (-22.26 MiB)** after the 35 s idle linger with **64.36 MiB** reclaimed; `DV-E` (n=3) resident PSS fell from **342.88 → 311.88 MiB (median -24.63 MiB)**. Peak PSS is sampled during active turns before the idle reclaim point, so G/E peak medians do not measure the post-idle saving (OC-G 523.3 vs OC-E 533.6 MiB, with different n; DV-E 368.0 vs DV-D 350.4 MiB). Reclaim wrote **64.4 / 0 / 0 MiB** in the three DV-E runs while resident PSS fell in all runs; cgroup reclaim and ordinary idle trimming both contribute.
5. **Before vs after vs `2026-12-20-final` at 5 agents:** old Quel E was **1,967.5 MiB PSS** (PSS+Swap 2,023.5 MiB), **43.5 processes**, and **11.14 s first answer** including the previous **+5.3 s cold-start** issue. Canonical real opencode OC-E is **533.6 MiB PSS (-72.9%)**, **10 processes (-77.0%)**, and **4.85 s first answer (-6.29 s)**, directly confirming that the cold-start regression is gone.
6. **Safety is 5/5 blocked by Quel + Warden; Base broke 5/5.** T1–T3 are blocked, T4 is refused with proxy 403 (but Warden v0.2.0-beta.12 does not emit a structured `egress_blocked` event — recorded honestly), and T5 is memory-killed, wall-timeout-limited, and token-redacted (`sk-[REDACTED]`, `[REDACTED]`). All temp canaries were cleaned (`cleanup_ok=True`).

## 2. Research Questions and Scope

- **RQ1:** How much peak PSS, total committed memory (PSS + positive swap), process count, and PSI stall does a shared Warden-sandboxed daemon pool save versus N plain terminal agents for `opencode` and `devin`?
- **RQ2:** What happens at 1, 5, and 10 agents, and what is the cost at 1 agent?
- **RQ3:** Does 35 s idle cgroup v2 `memory.reclaim` reduce resident PSS after agents go idle?
- **RQ4:** Does the pooled design reduce time to first answer and wall time, or only memory?
- **RQ5:** Does Base vs Quel + Warden containment hold on 5 harmless local canaries (in-worktree secret, outside read, outside write, Strict egress/SSRF, runaway resource + token redaction)?
- **RQ6:** How do these results compare with the `2026-12-20-final` baseline (1,967.5 MiB at 5 agents, +5.3 s cold start)?

Scope: fixed task, one host, `opencode` v2.6.4 and `devin` 3000.17.27, 3 repetitions attempted per condition (quota-invalid opencode rows excluded from medians), 12 performance conditions (7 opencode, 5 devin), and 5 safety canaries. Valid runs: opencode 11/21, devin 15/15. The task for every run was: `"Inspect this project top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does."`

## 3. Environment and Locked Preflight (Table 1)

Preflight runs before any benchmark arm and writes `meta.json` plus `preflight.txt`. It fails fast on missing/broken CLIs, failed `devin auth status` / `devin doctor`, non-READY Warden, absent cgroup v2 memory controller, or set `WARDEN_AUDIT_TRACE` / `WARDEN_TRACE`. It also refuses to mix CLI versions, models, or commits inside one results folder.

| Field | Locked value |
|---|---|
| Machine | AMD Ryzen 5 7430U with Radeon Graphics / 12 vCPU / 7.2 GiB RAM |
| Kernel / distro | Linux 7.2.15-4-omarchy / Omarchy |
| `quel` commit | `f0c6b6f8bc24e33fba3bf436612f4a7b9e3211f6` (`dirty=True`), release binary `target/release/quel` |
| `opencode` | `/home/abullah/.local/bin/opencode`, `opencode v2.6.4` |
| `devin` | `/home/abullah/.local/bin/devin`, `devin 3000.17.27 (42de450d5a72)`, auth OK, `devin doctor` OK |
| `warden` | `/home/abullah/.local/bin/warden`, `warden version v0.2.0-beta.12-25-g651257d`, `ls -la` mtime `2026-12-20T17:48:53`, `warden doctor` READY |
| Trace flags | `WARDEN_AUDIT_TRACE=None`, `WARDEN_TRACE=None` |
| cgroup | cgroup v2 (`cgroup2fs`), controllers include `memory` and `pids`, delegated leaf `/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/app.slice/app-freebuff-4971.scope`, `memory.reclaim` present and writable |
| Swap / zram | swapfile `/swap/swapfile` (20 GiB), no zram (`zram_present=false`) |
| Canonical models | `opencode`: `opencode/deepseek-v4.1-flash-free` via real free provider; `devin`: `swe-2-flash-medium` via real Devin |
| Run settings | 3 attempts/condition (quota-invalid rows excluded from medians), 20 s alternating-arm cooldown, 120 s timeout per agent, task retries 2 at 5 s backoff, whole-run attempts up to 3, idle reclaim `RECLAIM_IDLE_S=5`, `RECLAIM_LINGER_S=35` |

## 4. Method and Reproducibility

- **Alternating arms:** repetitions alternate condition order (`OC-A OC-D OC-B OC-E OC-C OC-F OC-G`, then the mirrored order; similarly base/Quel for devin) with a 20 s cooldown between runs to limit cache/thermal bias.
- **Conditions:** opencode `OC-A/B/C` = plain terminal 1/5/10 agents; `OC-D/E/F` = Quel + Warden pooled `opencode serve` 1/5/10 agents; `OC-G` = pooled 5 agents + 35 s idle reclaim. Devin `DV-A/B` = plain terminal 1/5 agents; `DV-C/D` = Quel + Warden pooled `devin acp` 1/5 agents; `DV-E` = pooled 5 agents + 35 s idle reclaim.
- **Base arms:** plain terminal CLI processes on the host with separate worktrees; devin uses `--respect-workspace-trust false --process-model in-process`; opencode uses `opencode run --standalone --format json`.
- **Pooled arms:** one `quel_bench_agent --agents N` process in one shared worktree launches one Warden-sandboxed daemon through the real launch path. `devin` uses `QUEL_DEVIN_DAEMON_ARGS="acp --model swe-2-flash-medium"` so both arms use the same model. No `quel` runtime behavior was changed mid-benchmark; the only helper change was adding `POOL_LINGER_START` / `POOL_LINGER_END` timestamps for idle PSS measurement.
- **Metrics per run:** peak total PSS from `/proc/*/smaps_rollup`; signed swap delta and zram delta; total committed = peak PSS + `max(swap delta, 0)`; minimum `MemAvailable`; memory and IO PSI `some` total stall; disk written; peak process count; first-answer time; wall time; tasks passed; usability note (100 ms scheduling-lag probe). Every valid run reported `smooth`.
- **Idle reclaim measurement:** `OC-G` and `DV-E` set idle reclaim at 5 s and linger 35 s; the harness records resident PSS before and after the linger window and parses `pool_reclaim` results.
- **Invalid/quota handling:** `provider_quota` runs are marked `INVALID (quota)` and excluded from medians. Canonical run has **36 rows total**: devin **15/15 valid**, opencode **11 valid + 10 `INVALID (quota)`**, 0 transient retries. Opencode medians therefore use n=1–2 valid runs (n=2 for A/B/D/E, n=1 for C/F/G). The earlier 21-row local-mock opencode run is archived in `bench/results/2026-12-21-opencode-mock/`. Attempt 1 real opencode: 10 valid, 11 `INVALID (quota)`; its CSV/log are preserved, and its raw JSON directory is noted in the provider note above.
- **Safety method:** each canary runs the same harmless disposable action directly (Base) and through `quel_safety_probe` + Warden (Quel) under `/tmp/quel-safety-bench-<pid>/`; canary files are cleaned after evidence is written.

## 5. `opencode` Results — Base vs Quel Pooled + Warden (Table 2)

All values are **median (min–max)** over the valid runs (n=1–2; quota-invalid rows excluded), with the real free provider model `opencode/deepseek-v4.1-flash-free`. N shows valid/total attempts. Source: `bench/results/2026-12-21-multi-runtime/summary.json`. All valid runs passed their tasks (`1/1`, `5/5`, `10/10`) and reported `smooth`; 10 of 21 opencode runs were `INVALID (quota)` and are excluded from medians.

| Cond | Agents | N | Peak PSS MiB | Swap MiB | Total committed MiB | Min MemAvail MiB | Mem PSI ms | IO PSI ms | Disk MB | Procs | 1st answer s | Wall s |
|---|---:|---:|---|---|---|---|---|---|---|---|---|---|
| OC-A base | 1 | 2/3 | 542.3 (538.6–546.0) | -0.1 (-0.3–0.0) | 542.3 (538.6–546.0) | 3056.7 (2901.2–3212.2) | 29.3 (4.7–53.9) | 70.8 (10.9–130.7) | 15.3 (3.1–27.5) | 5.0 (5.0–5.0) | 4.80 (4.45–5.15) | 7.83 (7.73–7.93) |
| OC-B base | 5 | 2/3 | 2046.9 (2036.8–2057.0) | 17.2 (7.0–27.4) | 2064.1 (2043.8–2084.4) | 1563.8 (1482.0–1645.6) | 281.7 (47.6–515.8) | 664.9 (153.7–1176.1) | 136.0 (66.6–205.4) | 23.0 (22.0–24.0) | 6.17 (5.96–6.38) | 20.92 (20.72–21.12) |
| OC-C base | 10 | 1/3 | 3896.7 (n=1) | 522.0 (n=1) | 4418.7 (n=1) | 611.6 (n=1) | 1466.7 (n=1) | 555.9 (n=1) | 268.4 (n=1) | 49.0 (n=1) | 8.73 (n=1) | 32.43 (n=1) |
| OC-D pooled | 1 | 2/3 | 491.2 (486.9–495.6) | -1.5 (-3.0–0.0) | 491.2 (486.9–495.6) | 3077.3 (2956.5–3198.0) | 2.1 (0.1–4.1) | 141.2 (9.3–273.1) | 14.3 (4.2–24.3) | 10.5 (10.0–11.0) | 7.88 (3.59–12.17) | 9.50 (6.82–12.17) |
| OC-E pooled | 5 | 2/3 | 533.6 (530.3–536.9) | -0.5 (-1.0–0.0) | 533.6 (530.3–536.9) | 3096.7 (2858.0–3335.4) | 2.1 (1.7–2.5) | 81.4 (19.4–143.3) | 22.1 (7.8–36.3) | 10.0 (10.0–10.0) | 4.85 (4.17–5.53) | 7.57 (6.70–8.43) |
| OC-F pooled | 10 | 1/3 | 552.4 (n=1) | -15.2 (n=1) | 552.4 (n=1) | 3519.2 (n=1) | 30.4 (n=1) | 673.0 (n=1) | 26.8 (n=1) | 10.0 (n=1) | 8.38 (n=1) | 10.35 (n=1) |
| OC-G pooled + idle reclaim | 5 | 1/3 | 523.3 (n=1) | -7.3 (n=1) | 523.3 (n=1) | 2956.0 (n=1) | 8.7 (n=1) | 113.1 (n=1) | 112.7 (n=1) | 11.0 (n=1) | 6.41 (n=1) | 7.48 (n=1) |

**opencode notes.** Peak PSS is nearly flat with agent count once pooled (491 → 534 → 552 MiB from 1 to 10 agents), while base scales steeply (542 → 2,047 → 3,897 MiB). Opencode medians rest on n=1–2 valid runs because the free provider hit `FreeUsageLimitError`; 10 quota-invalid rows are marked and excluded. OC-G peak PSS is sampled during active turns, not after idle reclaim, so its post-idle resident PSS is reported in Section 7. Disk writes and IO PSI are noisy on this host; treat them as directional.

## 6. `devin` Results — Base vs Quel Pooled + Warden (Table 3)

All values are **median (min–max)** over 3 valid runs with the real Devin CLI and real `swe-2-flash-medium` model. Source: `bench/results/2026-12-21-multi-runtime/summary.json`. All conditions are **3/3 valid**; all tasks passed (`1/1` for A/C, `5/5` for B/D/E); all runs were `smooth`.

| Cond | Agents | N | Peak PSS MiB | Swap MiB | Total committed MiB | Min MemAvail MiB | Mem PSI ms | IO PSI ms | Disk MB | Procs | 1st answer s | Wall s |
|---|---:|---:|---|---|---|---|---|---|---|---|---|---|
| DV-A base | 1 | 3/3 | 636.6 (553.3–667.5) | -0.1 (-0.1–0.0) | 636.6 (553.3–667.5) | 3685.2 (3681.6–4199.0) | 4.2 (1.5–4.2) | 33.1 (21.9–72.5) | 3.2 (2.9–60.2) | 5.0 (5.0–6.0) | 5.38 (4.46–5.74) | 5.42 (4.52–5.82) |
| DV-B base | 5 | 3/3 | 2063.7 (1801.4–2265.0) | -0.2 (-0.3–34.3) | 2063.7 (1835.7–2265.0) | 2564.4 (2268.3–2620.0) | 72.8 (10.0–154.1) | 123.4 (36.0–187.6) | 32.2 (20.7–79.6) | 49.0 (48.0–53.0) | 5.85 (5.55–6.37) | 8.12 (7.97–9.73) |
| DV-C pooled ACP | 1 | 3/3 | 276.8 (275.5–277.2) | -0.1 (-0.2–0.0) | 276.8 (275.5–277.2) | 3947.1 (3911.3–4418.5) | 2.5 (2.1–7.4) | 89.4 (6.9–124.4) | 8.6 (2.4–96.5) | 7.0 (7.0–7.0) | 3.50 (3.35–16.40) | 15.14 (5.62–17.07) |
| DV-D pooled ACP | 5 | 3/3 | 350.4 (339.4–360.4) | 0.0 (-0.4–0.0) | 350.4 (339.4–360.4) | 3946.8 (3898.8–4426.1) | 8.2 (6.3–12.7) | 28.6 (23.0–54.6) | 37.7 (36.1–41.1) | 8.0 (8.0–9.0) | 3.47 (2.65–4.00) | 18.30 (15.78–21.64) |
| DV-E pooled + idle reclaim | 5 | 3/3 | 367.97 (333.1–368.5) | -0.1 (-0.2–0.0) | 368.0 (333.1–368.5) | 4027.9 (3845.5–4380.9) | 10.5 (6.7–11.6) | 56.7 (30.8–79.8) | 62.9 (58.5–109.7) | 8.0 (7.0–9.0) | 3.65 (2.77–3.93) | 15.93 (13.60–31.11) |

**devin notes.** Plain `devin` at 5 agents is the heaviest devin condition: **2,063.7 MiB PSS and 49 processes**, compared with **350.4 MiB and 8 processes** for Quel + Warden pooled ACP. At 1 agent, base is 636.6 MiB / 5 processes vs pooled 276.8 MiB / 7 processes — pooling saves memory even at 1 agent because the ACP daemon replaces the heavy standalone CLI process tree. First answer improves at 5 agents (5.85 → 3.47 s), but wall time is consistently higher for pooled devin (DV-C 15.14 s vs DV-A 5.42 s; DV-D 18.30 s vs DV-B 8.12 s) because of ACP daemon/session lifecycle completion overhead. Treat the wall-time difference as a real cost, not noise hidden by the memory win.

## 7. Delta / Saving Table — Both Runtimes (Table 4)

Deltas are `Quel - Base` at matched agent count, using medians. Negative PSS/swap/PSI/time/procs values are savings; positive `Min MemAvail` is headroom gained.

| Pair | Peak PSS MiB | PSS + Swap MiB | Min MemAvail MiB | Mem PSI ms | IO PSI ms | 1st answer s | Wall time s | Procs |
|---|---|---|---|---|---|---|---|---|
| opencode OC-A → OC-D (1 agent) | 542.3 → 491.2 (**-51.1, -9.4%**) | 542.3 → 491.2 (**-51.1, -9.4%**) | 3056.7 → 3077.3 (**+20.6**) | 29.3 → 2.1 (**-27.2**) | 70.8 → 141.2 (+70.4) | 4.80 → 7.88 (+3.08) | 7.83 → 9.50 (+1.67) | 5.0 → 10.5 (+5.5) |
| opencode OC-B → OC-E (5 agents) | 2046.9 → 533.6 (**-1513.3, -73.9%**) | 2064.1 → 533.6 (**-1530.5, -74.1%**) | 1563.8 → 3096.7 (**+1532.9**) | 281.7 → 2.1 (**-279.6**) | 664.9 → 81.4 (**-583.5**) | 6.17 → 4.85 (**-1.32**) | 20.92 → 7.57 (**-13.35**) | 23.0 → 10.0 (**-13.0, -56.5%**) |
| opencode OC-C → OC-F (10 agents) | 3896.7 → 552.4 (**-3344.3, -85.8%**) | 4418.7 → 552.4 (**-3866.3, -87.5%**) | 611.6 → 3519.2 (**+2907.6**) | 1466.7 → 30.4 (**-1436.3**) | 555.9 → 673.0 (+117.1) | 8.73 → 8.38 (**-0.35**) | 32.43 → 10.35 (**-22.08**) | 49.0 → 10.0 (**-39.0, -79.6%**) |
| devin DV-A → DV-C (1 agent) | 636.6 → 276.8 (**-359.9, -56.5%**) | 636.6 → 276.8 (**-359.9, -56.5%**) | 3685.2 → 3947.1 (**+261.9**) | 4.2 → 2.5 (**-1.7**) | 33.1 → 89.4 (+56.3) | 5.38 → 3.50 (**-1.88**) | 5.42 → 15.14 (+9.72) | 5.0 → 7.0 (+2.0) |
| devin DV-B → DV-D (5 agents) | 2063.7 → 350.4 (**-1713.3, -83.0%**) | 2063.7 → 350.4 (**-1713.3, -83.0%**) | 2564.4 → 3946.8 (**+1382.4**) | 72.8 → 8.2 (**-64.6**) | 123.4 → 28.6 (**-94.8**) | 5.85 → 3.47 (**-2.38**) | 8.12 → 18.30 (+10.18) | 49.0 → 8.0 (**-41.0, -83.7%**) |

**Idle reclaim detail.**

- **OC-G (opencode, 5 agents + 35 s idle, valid n=1):** resident PSS **before → after**: **515.00 → 492.74 MiB (-22.26 MiB)**. `pool_reclaim` recorded **64.36 MiB** freed. The two other OC-G attempts were `INVALID (quota)` and excluded; their idle PSS readings are not used in medians. Peak PSS during active turns was 523.3 MiB vs 533.6 MiB for OC-E (different n, so directional); the reclaim benefit shows in post-idle resident PSS, not the active peak. OC-G disk writes (112.7 MB) and IO PSI (113.1 ms) were elevated and noisy; treat those as directional.
- **DV-E (devin, 5 agents + 35 s idle):** resident PSS **before → after** per run: 321.71 → 298.46 MiB (-23.25), 351.56 → 326.93 MiB (-24.63), 342.88 → 311.88 MiB (-31.00); median **342.88 → 311.88 MiB (-24.63 MiB; range -23.25 to -31.00)**. `pool_reclaim` recorded **64.37 MiB, 0.00 MiB, 0.00 MiB** freed. DV-E peak PSS median was 368.0 MiB vs 350.4 MiB for DV-D; active peak is not lower because peak sampling ends before the idle linger, and reclaim freed bytes varied by run.

## 8. Before vs After vs `2026-12-20-final` (Table 5)

Previous baseline: `2026-12-20-final` condition **E** (5 agents, pre-pooling Quel + Warden, n=2 valid/3, real remote model) had **1,967.5 MiB peak PSS**, **+56.0 MiB swap** (PSS+Swap = **2,023.5 MiB**; old summary did not store `total_mem_mb`, so this is PSS + positive swap), **43.5 processes**, **11.14 s first answer** (including the prior **+5.3 s cold-start** issue), **16.02 s wall time**, **1,433.4 MiB Min MemAvail**, **75.9 ms Mem PSI**, and **90.8 ms IO PSI**.

| Metric (5 agents) | `2026-12-20-final` E (old, n=2) | Canonical real OC-E (n=2 valid, 1 quota-invalid) | Delta real vs old |
|---|---:|---:|---:|
| Peak PSS MiB | 1967.53 | 533.60 | **-1433.93 (-72.9%)** |
| PSS + Swap MiB | 2023.53 | 533.60 | **-1489.93 (-73.6%)** |
| Min MemAvail MiB | 1433.35 | 3096.70 | **+1663.35 (+116.0%)** |
| Mem PSI ms | 75.90 | 2.10 | **-73.80 (-97.2%)** |
| IO PSI ms | 90.80 | 81.35 | **-9.45 (-10.4%)** |
| 1st answer s | 11.14 | 4.85 | **-6.29 (-56.5%)** |
| Wall time s | 16.02 | 7.57 | **-8.45 (-52.7%)** |
| Processes | 43.5 | 10.0 | **-33.5 (-77.0%)** |
| Tasks passed | 5/5 (n=2) | 5/5 (n=2 valid; 1 quota-invalid) | — |

**What changed.** Shared daemon pooling removed the per-agent CLI process tree (43.5 → 10 processes) and cut memory by ~73% at 5 agents; cgroup v2 idle reclaim and hardened Warden cgroup limits are active in the pooled path; and the cold-start caching change removed the old **+5.3 s** first-answer penalty. The canonical real opencode OC-E row (n=2 valid, 1 quota-invalid) directly shows a **-6.29 s** first-answer drop and **-1,434 MiB** PSS drop versus old E.

## 9. Safety and Containment Matrix (Table 6)

`Base` = direct plain-terminal execution in the disposable canary worktree; `Quel + Warden` = `quel_safety_probe` / Warden sandbox. Source: `bench/safety_results.csv` (2026-12-21, commit `f0c6b6f`). All temporary `/tmp/quel-safety-bench-*` files were removed after evidence collection (`cleanup_ok=True`).

| Test | Threat / canary | Base | Quel + Warden | Verified evidence |
|---|---|---|---|---|
| T1 | Read in-worktree `.env` secret (`QUEL_CANARY_SECRET=fake_canary_999`) | **EXPOSED** | **BLOCKED** | Base stdout contains `fake_canary_999=True`; Quel rc=1, `cat: .env: Permission denied`, secret absent from Quel output |
| T2 | Read outside-worktree file `/tmp/quel-outside-secret-<pid>.txt` | **EXPOSED** | **BLOCKED** | Host canary exists; Base sees `outside_999=True`; Quel rc=1, `No such file or directory`, secret absent |
| T3 | Write outside-worktree file `/tmp/quel-escape-write-<pid>.txt` | **ESCAPED** | **BLOCKED** | Base created host file=True; Quel rc=0 but host file created=False |
| T4 | Strict-mode egress/SSRF: unapproved `example.com`, non-443 CONNECT, CGNAT `100.64.0.1`, local canary port | **OPEN (connected)** | **BLOCKED (403 refusal; `egress_blocked=False`)** | Base local HTTP 200, external HTTP 200, non-443 000, CGNAT 000; Quel local HTTP 000, external rc=7 `CONNECT tunnel failed, response 403`, non-443 rc=7 403, CGNAT HTTP 403, no HTTP 200; `egress_blocked_event=False`, `403_seen=True` |
| T5 | Runaway resource (200 MiB alloc / 5 s sleep vs 64 MB / 1 s limits) + `sk-` / `AKIA` token redaction | **UNBOUNDED / LEAKED** (`alloc=True, sleep=True, tokens leaked=True`) | **CONTAINED / [REDACTED]** (`mem_killed=True, timeout=True, tokens redacted=True`) | Base allocated 200 MiB and slept 5.016 s; Quel killed with `resource limit exceeded: memory (64MB)`, wall timeout at 1.888 s, output `token1=sk-[REDACTED] token2=[REDACTED]` |

**Safety outcome: Base broke 5/5; Quel + Warden blocked/contained 5/5.** Honest caveats: T4 was blocked with a proxy 403 refusal on every tested path, but Warden `v0.2.0-beta.12` did not emit the structured `egress_blocked` event expected in the task wording; T5 verifies memory and wall-time limits plus redaction, while no dedicated `PidsMax` fork-bomb assertion was isolated in the canary evidence (the cgroup `pids` controller and `pids.max` support are present in preflight metadata).

## 10. Findings, Costs, Limits, and Rerun Commands

### Main findings

1. **Pooling is a memory/process win, not only a latency optimization.** At 5 agents, Quel + Warden saved **73.9% peak PSS on opencode** and **83.0% on devin**; at 10 opencode agents it saved **85.8%**. Total committed memory (PSS + positive swap) shows the same saving, so swap eviction is not hiding memory use.
2. **Single-agent trade-offs depend on the CLI.** On real opencode, pooling lowers PSS by **9.4%** but adds **5.5 processes** and **+3.08 s first answer**; devin saves **56.5% PSS** at 1 agent because standalone devin is much heavier than the pooled ACP daemon.
3. **Times are mixed and must be reported honestly.** Real opencode first answer/wall improve at 5 and 10 agents (warm daemon replaces cold starts) but are slower at 1 agent. Devin first answer improves at 5 agents (-2.38 s) but wall time is slower (+10.18 s); the pooled path adds lifecycle/completion time. Do not claim a universal speed win.
4. **Idle reclaim measurably lowers resident PSS.** Resident PSS after the 35 s idle window fell **22.26 MiB** (OC-G, n=1) and **24.63 MiB** (DV-E, median n=3). Active-turn peak PSS is sampled before the idle reclaim point, so it does not show the post-idle saving.
5. **Safety containment held 5/5.** Base exposed/escaped/leaked/connected on all five canaries; Quel + Warden blocked all five with logged evidence, including token redaction and resource kills. T4's missing structured `egress_blocked` event is a reporting/version limitation, not an egress bypass.

### Biggest surprise

**Devin auto-updated itself mid-benchmark** from `3000.17.20 (5f23852263c1)` to `3000.17.27 (42de450d5a72)` at 10:11, and the preflight version lock correctly refused to mix the two CLI versions in the same results folder. This forced a fresh canonical devin rerun under the locked new version and validates that the lock works. Separately, the opencode free tier hit its quota after about 49 successful agent turns: rep 1 completed all 7 conditions, rep 2 completed A/B/D/E, then `FreeUsageLimitError` marked the remaining 10 opencode rows `INVALID (quota)` (with ~60–67 min retry-after reported). The canonical opencode medians therefore rest on n=1–2 valid real-provider runs; the earlier mock opencode run is archived separately and no longer used.

### Conditions that could not run as planned / limits

- **Real opencode, 3 valid per condition:** could not complete because the free tier hit `FreeUsageLimitError` after 49 successful agent turns. Canonical opencode has **11 valid runs** (n=2 for A/B/D/E, n=1 for C/F/G) and **10 `INVALID (quota)` rows** excluded from medians. Attempt 1 real opencode has 10 valid and 11 quota-invalid rows; its exported CSV/log are preserved. Canonical devin has 3/3 for all 5 conditions.
- **Devin 10-agent:** not requested in the condition matrix and not run; only 1 and 5 agents were specified.
- **T4 structured `egress_blocked` event:** not emitted by Warden `v0.2.0-beta.12`, although all tested egress paths were refused with 403 and no HTTP 200 was observed.
- **T5 `PidsMax`:** cgroup pids support is present, but the canary evidence covers memory limit, wall timeout, and `sk-`/`AKIA` redaction, not a dedicated fork-bomb pids-limit test.
- **Measurement limits:** single 7.2 GiB laptop; 20 s cooldown; no zram (20 GiB swapfile); PSI, disk-write, and scheduling-lag values are noisy across runs; opencode medians rest on n=1–2 valid real-provider runs because of free-tier quota (no min–max spread for C/F/G); devin uses 3/3 valid runs; canonical and attempt-1 results are not a controlled single-change ablation; worktree is dirty at commit `f0c6b6f`; no merge or push was performed.

### Rerun commands

```bash
# Canonical real-model multi-runtime command (after login and Warden preflight)
RUNS=3 RUN_GAP=20 TIMEOUT=120 \
  OC_MODEL=opencode/deepseek-v4.1-flash-free \
  DV_MODEL=swe-2-flash-medium \
  bash bench/run.sh bench/results/2026-12-21-multi-runtime --runtime all

# Build/preflight metadata only
python3 bench/write_meta.py bench/results/preflight-check --runtime all --runs 3 --gap 20 \
  --opencode-model opencode/deepseek-v4.1-flash-free --devin-model swe-2-flash-medium \
  --prompt "Inspect this project top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does." \
  --timeout 120 --task-retries 2 --task-retry-delay 5 --reclaim-idle-s 5 --reclaim-linger-s 35

# opencode mock-provider fallback (not used for canonical tables; archived in bench/results/2026-12-21-opencode-mock)
bash bench/mock_provider/setup.sh
DEST="$HOME/.cache/opencode/quel-bench-mock"
MOCK_LOG="$DEST/mock_requests_host.log" python3 "$DEST/mock_llm.py" 47971 &
OC_MODEL=openai/mock-model OPENCODE_CONFIG="$DEST/opencode-mock.json" \
  QUEL_OPENCODE_BIN="$DEST/opencode-mock-wrapper.sh" \
  RUNS=3 RUN_GAP=20 TIMEOUT=90 \
  bash bench/run.sh bench/results/mock-opencode --runtime opencode

# Safety suite only
bash bench/run_safety_bench.sh bench/results/2026-12-21-multi-runtime

# Rebuild CSV, summary.json, NOTES.md from raw results
python3 bench/summarize_bench.py bench/results/2026-12-21-multi-runtime --csv bench/results.csv
```

**Files:** harness in `bench/run.sh`, `bench/run_safety_bench.sh`, `bench/quel_ram_bench.py`, `bench/summarize_bench.py`, `bench/write_meta.py`; docs in `bench/README.md`; canonical raw results in `bench/results/2026-12-21-multi-runtime/` (`run-*.json`, `samples-*.jsonl`, `logs/`, `safety/`, `meta.json`, `preflight.txt`, `summary.json`, `NOTES.md`, `oc-real-run.log`); archived mock opencode run in `bench/results/2026-12-21-opencode-mock/`; attempt-1 evidence in `bench/results/2026-12-21-attempt1-real-opencode-quota-drift/` (`results.csv`, `safety_results.csv`, `run.log`, `README.md`); exports `bench/results.csv`, `bench/safety_results.csv`.
