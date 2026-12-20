# Today Plan — Quel RAM Optimizer Benchmark

Status: plan for today. No benchmark code written yet.

Date: 2026-12-19
Branch: `feat/quel-tui-v2-phases-6-9`
Machine: Arch Linux / Hyprland laptop, ~7.2 GiB RAM, Ryzen 5 7430U, zram.

## 1. Goal

Find out how much RAM and I/O pressure Quel saves when 5 agents run at the same time.

We compare:

- **Arm A (baseline):** 5 `opencode` agents in 5 different projects, started from the base terminal. No Quel.
- **Arm B (Quel):** the same 5 agents in the same 5 projects, started and supervised by Quel. Same prompt, same model, same time.

We also measure how long each agent takes to start writing output and to finish, and we check that no task fails or gets OOM-killed.

This is a "before feature work" baseline. It tells us what Quel's current RAM features really do, and it gives numbers to compare after the next-phase work.

## 2. What Quel does today (what the benchmark can prove)

Only test features that exist in the current code. These are:

| # | Feature | Code | What to measure |
|---|---|---|---|
| F1 | Warden sandbox per agent (`bwrap`), no `/home` secrets, egress allowlist | `crates/quel-core/src/security/warden.rs`, `exec/local.rs` | Works, PID/tree visible, no failure |
| F2 | Policy `memory_mb` (2048 normal, 3072 video) and `timeout_s` | `warden.rs` `WardenPolicySpec` | Does the limit actually kill an over-cap child? (Micro-check M3) |
| F3 | Protective child env: `NODE_OPTIONS=--max-old-space-size=1536`, `OPENCODE_DISABLE_LSP=true`, `OPENCODE_DISABLE_LSP_DOWNLOAD=true`, `CARGO_BUILD_JOBS=cpus/2` | `crates/quel-core/src/runtime/mod.rs` | Child `/proc/<pid>/environ` shows these values |
| F4 | Heavy command semaphore (4 slots; Hot cap 2 on <= 8 GiB) | `crates/quel-mux/src/governor.rs` | Limit never exceeded; queue delay recorded |
| F5 | `nice -n 10` + `ionice -c 3` on heavy commands | `exec/local.rs` | Applied only to heavy commands; check desktop lag |
| F6 | cgroup v2 `memory.reclaim` on cold bots (zram-aware swappiness, max 64 MiB per call) | `crates/quel-mux/src/governor.rs`, `crates/quel-tui/src/pool_tracker.rs` | Bytes freed, PSS after reclaim, skipped if controller not delegated |
| F7 | PSI + `MemAvailable` memory pressure read | `governor.rs` `MemoryPressure::read_host()` | Sampled values match `/proc` during the run |

Important honesty rule for the report:

- Do **not** claim "Quel caps each agent at X MB" unless M3 shows the cap kills the process.
- Do **not** claim a RAM saving without a measured peak or reclaimed MiB.
- If `memory.reclaim` is skipped because the cgroup `memory` controller is not delegated, write that down and still run the rest.

## 3. Test rig and fixed controls

Everything must be the same for Arm A and Arm B, except Quel itself.

### 3.1 Before the run (once, record in `meta.json`)

- Git commit of Quel. Build the release binary and record the path + SHA-256.
- `opencode --version`, `node --version`, `bwrap --version`, kernel `uname -a`.
- CPU governor (`/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor`), on AC power, balanced/performance profile.
- Swap and zram: `cat /proc/swaps`, `cat /sys/block/zram0/mm_stat`.
- cgroup: `cgroup.controllers`, `cgroup.subtree_control`, test `memory.reclaim` exists and is writable.
- Create a tag or tar snapshot of the Quel binary so code changes during the day do not mix arms.

### 3.2 Host hygiene before each run

- Close browser, IDE, chat apps, and other heavy windows. Only terminal + benchmark script.
- Wait 10 s. Start a run only when:
  - `MemAvailable` changes by less than 1% over 10 s, and
  - memory PSI `some avg10 < 1.0`.
- Do not run `cargo build` or other heavy commands during a run.
- Wait at least 60 s between runs for zram and caches to settle.

### 3.3 The 5 projects (identical for both arms)

Use 5 different real project folders, all on the same disk, all clean (`git status` clean), all with the same size class (avoid one huge repo and four tiny ones).

Frozen project list (all under `~/Projects`, small-to-medium repos):

| Agent | Project path | Size (`du -sh`, no `.git`/`target`/`node_modules`) |
|---|---|---|
| A1 | `/home/abullah/Projects/ModelChecker` | 25M |
| A2 | `/home/abullah/Projects/aiskills-library` | 19M |
| A3 | `/home/abullah/Projects/portfolio` | 19M |
| A4 | `/home/abullah/Projects/FiftyIdeas` | 9.5M |
| A5 | `/home/abullah/Projects/MarginMax` | 1.1M |

Frozen model: `opencode/deepseek-v4.1-flash-free` (free list from `opencode models` on this host).

Worktrees: the harness creates fresh `git worktree add --detach <tmp> HEAD` copies under `/tmp/quel-bench-worktrees/` and removes them after every run. It never edits the source repos. `/tmp` is tmpfs on this host, so the worktree files stay small and identical across both arms.

Rules:

- Arm A and Arm B use the same 5 paths. Reset each project to the same commit before every run (`git stash` / `git checkout -- .` / remove new files).
- Same model and provider for all 10 agent runs. Record model name.
- Same prompt for all agents (read-only task, so both arms have the same tool-permission behavior):
  > Inspect this project's top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does.
- Do not use prompts that trigger network downloads, LSP installs, or model switches.
- Start all 5 agents together (within 1 s), and keep them running until all finish or a 5-minute timeout hits.

## 4. Experimental design

- **Warm-up:** 1 short single-agent run in each arm to warm caches and provider auth. Not counted.
- **Measured:** 3 runs per arm, **n = 3**, alternating order to reduce drift:
  - Run 1: A, then B
  - Run 2: B, then A
  - Run 3: A, then B
- Each measured run takes about 2–5 minutes. Total measured time about 25–35 minutes.
- Same host session, no reboot between arms unless something breaks.
- If one arm fails for a non-Quel reason (provider 429/5xx, network down), mark the run invalid and repeat that run; do not mix a partial run into the median.

## 5. Metrics and how to read them

Sampling: 1 Hz inside the harness. All values saved as JSONL, one line per second, plus one summary row per agent and one per run.

### 5.1 RAM (main metric)

- **Per-agent tree:** sum `Pss` and `Rss` from `/proc/<pid>/smaps_rollup` for the agent and all descendants (reuse logic in `governor.rs::process_tree_mem_mib` / `bench/run_bench.py`).
- **Run peak RAM:** sum of per-agent PSS at each sample; report max.
- **Host:** `MemAvailable` and `MemFree` from `/proc/meminfo`; report min `MemAvailable` and `MemAvailable` at 90% run time.
- **Reclaim:** bytes freed by `memory.reclaim` (from Quel logs), and PSS before/after a bot goes cold.
- **Process count:** number of processes/threads in the tree.

### 5.2 Pressure (main metric)

- `/proc/pressure/memory`: `some avg10`, `full avg10`, and `total` stall microseconds. Report avg10 mean, p95/max, and total stall ms.
- `/proc/pressure/io`: same fields.
- `/proc/pressure/cpu`: same fields.
- `/proc/vmstat`: `pgscan_direct`, `pgsteal_direct`, `pswpin`, `pswpout`.

### 5.3 Swap / zram / I/O

- `/proc/swaps` usage before/after; `zram0/mm_stat` (orig data, compressed data, mem used) before/after.
- `/proc/diskstats`: read/write sectors delta for the run disk.
- Optional: `iostat -x 1` if present.

### 5.4 Time to output

- **Start:** wall time when the agent process is spawned.
- **Time to first output:** first byte written by the agent to its stdout/PTY log.
- **Time to first token:** first streamed text in `--format json` events, if Quel's runner exposes it. If not available, use first output byte and say so.
- **Time to complete:** process exit time.
- **Per agent and per run:** report median and max. Provider latency is noisy, so time is a secondary metric. Use the same model and alternating order.

### 5.5 Reliability and responsiveness

- Exit codes, task success (output file exists and is non-empty), timeout count, OOM kills (`dmesg` or cgroup `memory.events` `oom_kill` delta).
- Semaphore: max concurrent heavy commands, max queue wait.
- Optional desktop lag: during the run, run a 1 Hz `sleep 0.1` probe and record overshoot; or use Hyprland frame time if easy. Nice-to-have, not a blocker.
- Quel overhead: PSS of the Quel TUI/daemon process tree itself.

## 6. Micro-checks before the big run (~20 min)

| ID | Check | Command idea | Pass condition |
|---|---|---|---|
| M1 | Rig ready | Read cgroup, zram, ps, `nice`, `ionice`, `bwrap` | All recorded; note if memory controller is not delegated |
| M2 | Protective env applied | Start one Quel bot, read `/proc/<child>/environ` | `NODE_OPTIONS` has `--max-old-space-size=1536`; LSP disabled vars present |
| M3 | Warden `memory_mb` cap enforced | Run a tiny test child that allocates past 256 MiB under a 256 MB policy | Process is killed or allocation fails; record the actual behavior |
| M4 | Reclaim works | Put a bot cold, read Quel log + `/proc/<pid>/smaps_rollup` | Freed bytes > 0, or log says skipped with reason |
| M5 | Heavy semaphore + priority | Trigger 5 heavy commands via Quel | At most 4 run at once (2 for Hot on <=8 GiB); `nice`/`ionice` visible in `ps` |
| M6 | Baseline opencode | Run one `opencode` alone in a terminal with the prompt | Completes, output file written, auth works |

If M2 fails, stop and fix first; the benchmark would not measure Quel's intended behavior.

## 7. Noise limit and decision rule

`bench-planner` rule: fixed baseline, several runs, and a noise limit fixed before looking at data.

- Use the **median of the 3 runs** per arm. Report the min–max range next to every median.
- **RAM saving counts as real** only if Arm B's peak total PSS is lower than Arm A's by **≥ 10% and ≥ 100 MiB**, and the ranges do not overlap.
- **Lower pressure counts as real** only if the memory PSI `some` stall total is lower by **≥ 20%** or the difference is larger than the run-to-run range.
- **Time difference counts as real** only if it is **≥ 15%** and larger than the run-to-run range. Otherwise report "no measured time difference".
- If ranges overlap, report "no measured difference" — do not pick the nicer number.
- **Run is valid** only if all 5 agents exit 0 (or complete the task) and 0 OOM kills happen in the arm.

## 8. Pass / fail targets for today

We want a clear verdict, not a vague one.

- **Good (Quel clearly helps):** peak total agent PSS falls ≥ 20% or ≥ 500 MiB; pressure stalls do not rise; all tasks pass; time is not more than 10% slower.
- **Meh (some help):** peak PSS falls 10–20% with no task failures. Report which feature caused it (env, LSP off, reclaim, sandbox overhead).
- **Bad (no help):** saving under noise limit, or tasks fail/OOM, or time is > 20% slower with no RAM gain.
- **Stop condition:** if 2 measured runs are invalid for host/provider reasons, stop, fix, and reschedule. Do not force a result.

Kill numbers for the RAM features (from the next-phase plan):

- Kill reclaim path if it frees 0 bytes and the log shows it ran, with no reason.
- Kill any cap claim if M3 shows the limit is not enforced.
- Kill automatic spill later if it oscillates more than once per 10 minutes (not tested today).

## 9. Deliverables

Put all outputs in `bench/results/2026-12-19/`:

- `meta.json` — rig, versions, commits, hardware, cgroup/zram state.
- `samples-A-{1..3}.jsonl`, `samples-B-{1..3}.jsonl`.
- `summary.json` — per-run and per-arm medians, ranges, noise check.
- `SCORECARD.md` — filled table below.
- `NOTES.md` — what broke, what was skipped, what surprised us.

Scorecard template:

| Metric | Arm A (base) median [min–max] | Arm B (Quel) median [min–max] | Delta | Beyond noise? |
|---|---|---|---|---|
| Peak total agent PSS (MiB) | | | | |
| Min host `MemAvailable` (MiB) | | | | |
| Reclaimed MiB (cold bots) | | | | |
| Memory PSI `some` total stall (ms) | | | | |
| Memory PSI `full` total stall (ms) | | | | |
| IO PSI `some` total stall (ms) | | | | |
| zram used delta (MiB) | | | | |
| Disk read+write sectors delta | | | | |
| Time to first output (s) | | | | |
| Time to complete, max agent (s) | | | | |
| Task success (of 5) | | | | |
| OOM kills | | | | |
| Quel overhead PSS (MiB) | 0 | | | |

## 10. Harness plan (build only if needed)

Existing `bench/run_bench.py` only measures one short process; it is not enough. Write one new script later: `bench/quel_ram_bench.py`.

It should:

- take `--arm base|quel`, `--projects ...`, `--prompt ...`, `--out ...`, `--timeout 300`, `--interval 1.0`;
- for base: spawn `opencode run ...` directly per project, in its own process group;
- for quel: start the frozen Quel release binary in a test config with the 5 bots, OR (simpler, safer for day 1) spawn opencode through the same Warden + protective env path and record what Quel sets, so the arm is reproducible headless;
- sample `/proc` trees, PSI, meminfo, vmstat, diskstats, zram at 1 Hz;
- log wall time for spawn, first byte, completion;
- kill the whole process group at timeout;
- write JSONL + summary JSON, no interpretation inside the script.

Keep the harness read-only with respect to the repo. Do not edit production code to make the benchmark easier.

## 11. Today's time-boxed schedule

| Block | Time | Work | Done when |
|---|---|---|---|
| 1 | 00:00–00:25 | Freeze rig: versions, zram, cgroup, AC power, governor; build/snapshot Quel release binary; freeze 5 projects + prompt + model | `meta.json` filled |
| 2 | 00:25–00:45 | Write the headless harness and run M1–M6 micro-checks | 6 checks recorded; env + reclaim behavior known |
| 3 | 00:45–01:00 | Warm-up runs (1 base, 1 Quel) | Auth and task prompt work |
| 4 | 01:00–01:45 | 6 measured runs, alternating A/B | 6 valid runs in `bench/results/2026-12-19/` |
| 5 | 01:45–02:10 | Fill `summary.json` and `SCORECARD.md`; apply noise rule; write `NOTES.md` | Verdict: good / meh / bad |
| 6 | 02:10–02:30 | Decide next step from the verdict | One clear decision line |
| 7 | after | Only then start Module 1 (job ledger + placement gate) if the baseline is recorded | Next-phase plan phase 1 starts |

Definition of done for today: one honest benchmark report with medians, ranges, noise check, and a verdict. Feature work for the five new modules does not start before the baseline data is saved.

## 12. Threats to validity (write these in the report)

- Provider network latency affects time-to-output and completion time. That is why time is secondary and runs alternate.
- 7.2 GiB laptop with zram: results do not generalize to 16–32 GiB machines.
- Thermal throttling can change CPU and IO numbers over the hour; record temperatures if `sensors` is present.
- Background desktop processes add noise; keep the host clean and use a control check on PSI.
- `opencode` may cache LSP/auth/config between runs; reset projects and use fresh sessions.
- If Warden's `memory_mb` is only a policy field and not enforced, the benchmark proves env/reclaim/scheduling savings only, not capping.
- cgroup `memory.reclaim` depends on user delegation; if not delegated, F6 is untested today.
