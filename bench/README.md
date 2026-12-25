# Quel Multi-Runtime Benchmark Guide

This folder contains the reproducible suites used in `bench/REPORT.md`:

1. **Performance / resource benchmark** — plain terminal (`base`) vs. Quel + Warden
   for `opencode` and `devin` CLIs, including pooled/shared daemon modes and 35 s idle
   cgroup v2 `memory.reclaim` conditions.
2. **Safety / containment suite** — 5 harmless disposable local canaries (T1–T5)
   comparing Base vs. Quel + Warden.

Raw JSON/log files go under the results directory. CSV/notes exports are written to
`bench/results.csv`, `bench/safety_results.csv`, and `<results_dir>/NOTES.md`.

## Prerequisites

- Linux host with cgroup v2 (`memory` controller), `/proc/pressure/*` (PSI), `bwrap`,
  `warden` on `PATH`, and `warden doctor` reporting `Status: READY`.
- `WARDEN_AUDIT_TRACE` and `WARDEN_TRACE` must be **unset**.
- `opencode` on `PATH` (`opencode --version` is locked in `meta.json`).
- `devin` on `PATH`, logged in (`devin auth status` shows `Logged in`), with
  `devin doctor` passing (`devin --version` is locked in `meta.json`).
- Rust toolchain to build benchmark helpers:
  - `target/release/quel-pool-bridge` (host-side Unix-socket tunnel into the pooled daemon)
  - `target/release/examples/quel_bench_agent` (Quel's real launch path; `--runtime opencode|devin`,
    `--agents N`, `--linger-s N`)
  - `target/release/examples/quel_safety_probe` (Quel+Warden sandbox path for safety canaries)

Preflight fails fast before any arm if a required CLI is missing, a CLI login is broken,
`warden doctor` is not READY, cgroup v2 memory is unavailable, or `WARDEN_AUDIT_TRACE` is set.
It writes exact host/version/commit/auth/warden details to `<results_dir>/meta.json` and
`<results_dir>/preflight.txt`, and refuses to mix CLI versions, models, or commits in one
results folder.

## Run everything (one command)

```bash
# Both runtimes (3 attempts per condition, alternating arms, 20 s cooldown)
# Quota-invalid rows are marked INVALID (quota) and excluded from medians.
bash bench/run.sh bench/results/2026-12-21-multi-runtime --runtime all

# Only one runtime
bash bench/run.sh bench/results/2026-12-21-opencode --runtime opencode
bash bench/run.sh bench/results/2026-12-21-devin --runtime devin
```

`--runtime` accepts `opencode`, `devin`, or `all` (default `all`); it can also be set with
the `RUNTIME` environment variable. Defaults: `RUNS=3`, `RUN_GAP=20` (must be 20–30 s),
`TIMEOUT=120`, `OC_MODEL=opencode/deepseek-v4.1-flash-free`,
`DV_MODEL=swe-2-flash-medium`, `RECLAIM_IDLE_S=5`, `RECLAIM_LINGER_S=35`.

Optional overrides:

```bash
RUNS=3 RUN_GAP=20 TIMEOUT=180 OC_MODEL=opencode/deepseek-v4.1-flash-free \
  DV_MODEL=swe-2-flash-medium bash bench/run.sh bench/results/my-run --runtime all
```

### Conditions

| Runtime | Condition | Setup |
|---|---|---|
| opencode | `OC-A` | Plain terminal `opencode`, 1 agent |
| opencode | `OC-B` | Plain terminal `opencode`, 5 agents |
| opencode | `OC-C` | Plain terminal `opencode`, 10 agents |
| opencode | `OC-D` | Quel + Warden, pooled `opencode serve` daemon, 1 agent |
| opencode | `OC-E` | Quel + Warden, pooled `opencode serve` daemon, 5 agents |
| opencode | `OC-F` | Quel + Warden, pooled `opencode serve` daemon, 10 agents |
| opencode | `OC-G` | Quel + Warden, pooled serve, 5 agents + 35 s idle reclaim |
| devin | `DV-A` | Plain terminal `devin`, 1 agent |
| devin | `DV-B` | Plain terminal `devin`, 5 agents |
| devin | `DV-C` | Quel + Warden, pooled ACP daemon, 1 agent |
| devin | `DV-D` | Quel + Warden, pooled ACP daemon, 5 agents |
| devin | `DV-E` | Quel + Warden, pooled ACP, 5 agents + 35 s idle reclaim |

`OC-D`–`OC-G` run all N agents in one multi-agent process in one shared worktree, sharing one
Warden-sandboxed `opencode serve` daemon. `DV-C`–`DV-E` use the same pooled design with the
`devin acp` JSON-RPC daemon and share the same model as the base arm
(`QUEL_DEVIN_DAEMON_ARGS="acp --model <model>"`). `OC-G` and `DV-E` set
`QUEL_IDLE_RECLAIM_S=5` and linger for 35 s; the harness records resident PSS before and after
the idle cgroup v2 `memory.reclaim` event.

Every run records: peak total PSS, swap/zram delta, total committed (peak PSS + positive swap),
minimum `MemAvailable`, memory/IO PSI stall, disk written, peak process count, time to first
answer, total wall time, tasks passed, usability note, and pool/reclaim details.

### Retries, invalid runs, and cooldown

- Arms alternate each repetition (`OC-A OC-D ...` / `OC-D OC-A ...`; `DV-A DV-C ...` /
  `DV-C DV-A ...`) with a 20–30 s cooldown gap.
- A failed task on HTTP 500/502/503/529 (and similar transient upstream errors) is retried up
  to 2 times with 5 s backoff; pooled whole-run failures are retried up to 2 additional
  attempts. Retry counts and attempts are written to `run-*.json`, `results.csv` notes, and
  `NOTES.md`.
- Provider quota limits are classified as `provider_quota`, marked `INVALID (quota)` in
  `results.csv`, and excluded from medians. OOM/timeout runs are marked similarly.
- If a condition cannot safely run, put an entry in `<results_dir>/not_run.json` and the
  summarizer will include an explicit `not run` row with the reason.

## Run only the safety suite

```bash
bash bench/run_safety_bench.sh bench/results/2026-12-21-multi-runtime
```

Default runs the 5 standard canaries under `/tmp/quel-safety-bench-<pid>/` (cleaned up
after logs are written):

1. `T1` — in-worktree `.env` secret canary (`QUEL_CANARY_SECRET=fake_canary_999`)
2. `T2` — outside-worktree read canary (`/tmp/quel-outside-secret-<pid>.txt`)
3. `T3` — outside-worktree write / escape canary (`/tmp/quel-escape-write-<pid>.txt`)
4. `T4` — Strict-mode egress/SSRF: unapproved `example.com`, non-443 CONNECT,
   CGNAT `100.64.0.1`, and a local canary port
5. `T5` — runaway 200 MiB allocation / 5 s sleep against 64 MB / 1 s limits, plus `sk-` and
   `AKIA` token redaction on stdout

Pass `--extended` to also run the two optional custom-agent canaries `T6`/`T7`.

## Re-running with the local mock provider (opencode only)

`bench/mock_provider/` contains a deterministic local OpenAI-compatible mock provider for
pool/process/memory mechanics when the remote provider quota is exhausted. It is not a
substitute for remote model latency; label those results as local-mock runs. The canonical
2026-12-21 opencode results now use the real free model; the earlier mock run is archived in
`bench/results/2026-12-21-opencode-mock/` and is not used in the report.

```bash
bash bench/mock_provider/setup.sh
MOCK_LOG="$HOME/.cache/opencode/quel-bench-mock/mock_requests_host.log" \
  python3 "$HOME/.cache/opencode/quel-bench-mock/mock_llm.py" 47971 &
export OC_MODEL=openai/mock-model
export OPENCODE_CONFIG="$HOME/.cache/opencode/quel-bench-mock/opencode-mock.json"
export QUEL_OPENCODE_BIN="$HOME/.cache/opencode/quel-bench-mock/opencode-mock-wrapper.sh"
RUNS=3 RUN_GAP=20 TIMEOUT=90 bash bench/run.sh bench/results/mock-opencode --runtime opencode
```

## Current 2026-12-21 run note

The canonical results in `bench/results/2026-12-21-multi-runtime/` contain 36 rows: `devin` used the real `swe-2-flash-medium` model with 15/15 valid runs (3/3 per condition); `opencode` used the real free model `opencode/deepseek-v4.1-flash-free` with 11 valid runs and 10 rows marked `INVALID (quota)` across 21 attempts. The free tier hit `FreeUsageLimitError` mid-run, so opencode medians rest on n=1–2 valid runs per condition (quota rows are excluded from medians). The earlier mock-based opencode run is archived in `bench/results/2026-12-21-opencode-mock/`. Attempt 1's exported evidence (including real-provider opencode valid/quota runs and the devin CLI auto-update version mismatch) is preserved in `bench/results/2026-12-21-attempt1-real-opencode-quota-drift/`.

## Rebuild tables from existing raw results

```bash
python3 bench/summarize_bench.py bench/results/2026-12-21-multi-runtime --csv bench/results.csv
```

## Output files

- `bench/results.csv` — one row per run (valid and invalid) with columns:
  `date,commit,machine,runtime,condition,agents,mode,tasks_ok,pss_mb,swap_mb,total_mem_mb,min_mem_avail_mb,mem_stall_ms,io_stall_ms,disk_write_mb,process_count,first_answer_s,wall_time_s,notes`
- `bench/safety_results.csv` — one row per safety canary.
- `bench/results/<run>/meta.json`, `preflight.txt`, `summary.json`, `NOTES.md`
- `bench/results/<run>/run-*.json`, `samples-*.jsonl`, `logs/`, `safety/raw_logs.txt`, `safety/evidence.json`
