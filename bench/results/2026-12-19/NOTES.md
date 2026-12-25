# Benchmark Notes — 2026-12-19

## Status: INCOMPLETE

Finished valid runs before the environment was changed by an outside cleanup:

| Run | Valid? | Peak total PSS (MiB) | Min MemAvailable (MiB) | Memory PSI some stall (ms) | IO PSI some stall (ms) | Agent median duration (s) |
|---|---|---|---|---|---|---|
| base 1 | yes (5/5 tasks) | 1904.09 | 2373.6 | 218.6 | 690.8 | 21.82 |
| base 2 | no (0/5 tasks) | — | — | — | — | — |
| base 3 | no (did not start: `python3` shim missing) | — | — | — | — | — |
| quel 1 | yes (5/5 tasks) | 1966.59 | 2533.7 | 431.9 | 475.8 | 19.33 |
| quel 2 | yes (5/5 tasks) | 1466.13 | 2425.5 | 1457.4 | 46369.6 | 94.71 |
| quel 3 | no (did not start) | — | — | — | — | — |

Warm-up runs (not counted):

- base warm (run id `warm`): invalid, 2/5 tasks; 3 agents got HTTP 500 from the free provider.
- base warm2: valid, 5/5 tasks, PSS 2686.9 MiB.
- quel warm: invalid, 4/5 tasks; one agent failed with a Warden trace filename collision
  (`warden run: create audit trace: create trace log: ... file exists`).
- quel warm2: valid, 5/5 tasks, PSS 1981.5 MiB.

## What interrupted the benchmark

At about 09:07, while base run 2 was starting:

- `~/.local/share/mise` became empty (about 23 GB freed).
- `~/.local/share/opencode` was deleted shortly after.
- External processes from another tmux session were seen running
  `rm -rf /home/abullah/.local/share/pnpm` (PPID 1 -> systemd user scope
  `tmux-spawn-...`), not from this chat or from the harness.
- `~/Projects/*` git worktrees were all cleaned by the harness; no leftover
  worktrees remain.

Consequences:

- `opencode` changed from `v2.6.3` (mise shim, used for all valid runs above)
  to `v2.1.3` (nvm path). Mixing versions would invalidate the comparison.
- `~/.local/share/opencode/opencode.db` and auth state were removed.
- Missing mise tools per `mise ls`: gemini, go, and others marked `(missing)`.

## Observations from valid runs so far (not a verdict)

- RAM: Quel peak PSS ranged 1466–1967 MiB vs base 1904 MiB in one run. Too few
  runs and too much spread to claim a saving; the ranges overlap.
- Pressure and time: Quel runs show much higher memory stall and IO stall in one
  run (46 s IO PSI stall, 94 s duration, ~5.2M disk sectors written). The
  likely cause is Warden's strace audit writing trace files. This needs a
  controlled test after the environment is restored.
- Warden trace filename collision happened once on a 5-way concurrent start.
- Free model provider returned HTTP 500 on 3 of 5 concurrent calls once; a retry
  run succeeded 5/5.

## Harness hardening (added after the incident)

`bench/quel_ram_bench.py` now:

- Retries a whole run up to `--max-attempts` (default 3) with fresh worktrees when
the only failures are transient:
  - `provider_transient` (`UnexpectedStatus: 500/429/502/503/504`, rate limit,
    timeout, connection reset, etc.)
  - `warden_trace_collision` (`create audit trace` + `file exists`)
- Staggers the 5 agent starts by `--launch-stagger` (default 0.2 s, total 0.8 s,
  still inside the 1 s window) to give Warden distinct audit-trace timestamps.
- Waits `--retry-delay` (default 20 s) before a retry.
- Refuses to run when the current `opencode --version` differs from the version
  recorded in `meta.json` (`opencode v2.6.3`), unless `--allow-version-mismatch`
  is passed. This stops accidental mixing of 2.6.3 and 2.1.3 data.
- Saves every attempt's logs under `logs/<arm>-<run>/attempt-<n>/` and records
  `attempts`, `failure_classes`, `attempt_used`, and `opencode_version` in the
  run JSON.

`bench/run_full_bench.sh` accepts an optional list of runs:

```bash
bash bench/run_full_bench.sh bench/results/2026-12-19 60 "base 2" "base 3" "quel 3"
```

Self-test: classifier passes for `UnexpectedStatus: 500` and Warden trace
collision samples; version guard exits 3 on the current v2.1.3 environment.

## Environment status at hardening time (not restored)

- `opencode` resolves to v2.1.3 (nvm path), not v2.6.3.
- `~/.local/share/mise` has no installed tools; `mise ls` shows node, python,
  opencode as lazy/missing and gemini/go missing.
- `~/.local/share/opencode` is a fresh empty data dir (no DB/auth).
- The remaining runs (`base 2`, `base 3`, `quel 3`) were NOT rerun because the
  original environment is not back.

## Next step (needs user decision)

1. Restore the mise toolchain and `opencode` 2.6.3 data, then repeat base 2,
   base 3, and quel 3 (about 5 minutes plus gaps), or
2. Restart the full benchmark from scratch with the new `opencode` 2.1.3 in both
   arms after re-authenticating opencode. This needs 3 valid runs per arm again.
