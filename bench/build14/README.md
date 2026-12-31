# Local build admission, issue #14

**The candidate restored correct checks. The paired memory change was below noise.**
No shared target, result cache, compiler service or new concurrency default is recommended.

A was `619c007dabb727b634d8c62ef7232fc71d1c36d0` including #19 and #20.
B was `7862b11d72674fc7eb2635edfc5c7b70d26114c6`.
Both used the normal release profile, the same example daemon driver and release
bridge. No AI clients or provider workloads ran. The benchmark runs disposable
local tools directly. The separate Warden check covers a strict sandbox.

## What changed

* The TUI installs PATH links and starts the daemon outside demo mode.
  The CLI launcher supplies the shim directory and socket when present.
  Heavy invocations request a slot before spawning. Descendant tools inherit
  that slot through their parent and run with the shim directory removed from PATH.
  The bridge inherits byte streams directly, waits for the tool, returns its
  exit status and acknowledges completion. The host receives no tool output.
* Tier 1 shell execution uses WardenLocal and the same process-local
  HeavyExecGate. The existing agent scheduler supplies its pressure band,
  including existing process accounting when available. Fresh host PSI is
  checked after waiting. Missing data limits shim jobs to one. Severe pressure
  defers execution. No second agent reservation or host-wide controls are added.
  The ordinary Warden policy keeps its masks, timeout, task limits and bounded
  redacted capture. Heavy local execution caps memory at 1024 MiB or less.
* The default is one slot. The gate allows 32 waiters with a five-minute
  timeout. The listener allows 32 connections including active requests.
  Split status shows running, waiting and interrupted counts on demand.
  Deploy the matching bridge and TUI together. The socket protocol changed.
* Commands always execute. Native Cargo freshness checks remain local to
  each project and its configured target. Quel stores zero output entries,
  so there is no TTL, eviction or cross-client replay. Native artifacts
  follow the project's existing storage policy. Only fixture directories
  are discarded. Port, database and Compose leases are unchanged.

## Five alternating pairs

Each cell gives the median and full range. Elapsed times are milliseconds.
PSS is sampled in MiB for the unique live shim and tool trees.

| Scenario | A ms | B ms | A peak PSS | B peak PSS |
|---|---:|---:|---:|---:|
| Rust release cold | 209 (200–307) | 196 (192–294) | 151.7 (142.7–155.1) | 139.9 (137.1–152.2) |
| Rust release warm | 47 (46–74) | 35 (35–63) | 11.9 (11.8–14.1) | 11.7 (11.3–13.4) |
| JS/TS first | 502 (481–974) | 487 (465–759) | 115.8 (113.3–117.5) | 115.4 (112.6–118.7) |
| JS/TS repeat | 325 (286–525) | 278 (275–463) | 96.9 (96.4–98.7) | 95.6 (94.9–95.8) |
| Two cold Rust builds | 368 (351–536) | 361 (339–545) | 150.5 (149.3–152.1) | 148.8 (141.9–152.0) |
| Rust check first | 85 (71–115) | 73 (72–115) | 72.2 (54.9–87.3) | 64.3 (63.1–80.3) |
| Rust check warm | 12 (12–14) | 47 (35–62) | <1 (0–13) | 11.6 (11.5–15.1) |
| Rust check repeat | 12 (12–23) | 46 (35–61) | <1 (0–1) | 11.7 (10.6–15.5) |
| Invalid edit | 12 (11–24) | 101 (87–210) | <1 (0–1) | 103.6 (98.3–120.0) |

Both versions peaked at one observed tool for paired requests. The later tool
started after 186 ms on A and 178 ms on B including startup and queueing.
Paired throughput was 327 vs 333 tasks/minute. The 1.1% median PSS decrease
missed the 10% floor. Two initial on-disk A controls had similar PSS but
elapsed times of 3.74 s and 0.34 s during unrelated build I/O. Timing gains
are inconclusive. Both versions reported Cargo Fresh on 5/5 warm builds.
A skipped Cargo on 15 checks including five incorrect successes after an edit.
B ran Cargo every time, reported Fresh on 10 unchanged checks and correctly
failed all five invalid edits. All other timed outputs matched.

| Guard across timed cases | A | B |
|---|---:|---:|
| Child CPU seconds | 9.598 | 10.329 |
| Accounted block writes, bytes | 9,408,512 | 11,771,904 |
| Largest sampled write increment, bytes | 483,328 | 483,328 |
| Peak fixture artifact bytes | 1,900,586 | 2,326,570 |
| Minimum host MemAvailable, KiB | 3,994,240 | 3,998,712 |
| Sum of swap use deltas, KiB | −7,456 | −892 |
| Enclosing cgroup peak bytes | 2,577,575,936 | 2,582,519,808 |
| Host PSI some µs, memory / I/O / CPU | 857 / 77,795 / 108,326 | 475 / 76,392 / 240,258 |
| PTY p50 / p95 / p99 ms | 1.557 / 1.847 / 1.930 | 1.436 / 1.806 / 2.124 |

The extra checks cost CPU and writes. Measurements include failed cases.
Process sampling every ~10 ms can miss short tasks, PID exits and peaks.
CPU and block writes use waited child usage, excluding the daemon and driver.
Write increments from procfs are approximate and can include reaped children.
Artifact sizes exclude parked cold targets. Host and enclosing cgroup counters
include other work. PTY samples measure key to matching glyph in the release
demo terminal stream, 120 per revision, separately during CI activity.
They cannot establish latency under an integrated agent workload.

## Reproduce

Linux 7.2.15, Ryzen 5 7430U, 7,500,376 KiB RAM, Btrfs, rustc/Cargo 1.99.1,
Node 26.12.0 and npm 11.20.0. Use a short checkout path on Linux with
Git, Python 3.11+, rustup and offline Cargo dependencies. Use separate clean
trees at A and B. Copy only the B example build14_gate.rs into A's
crates/quel-core/examples. In each tree run the following with OUT pointing
to an absolute private directory for that revision.

```sh
cargo build --offline --locked --release -j1 --workspace --bins
cargo build --offline --locked --release -j1 -p quel-core --example build14_gate --example quel_safety_probe
mkdir -p "$OUT"
cp target/release/quel target/release/quel-pool-bridge target/release/examples/build14_gate "$OUT/"
```

From B, set A and B to those binary directories. Use a disposable checkout
for new recordings. The summary reads files beside the scripts.

```sh
python3 bench/build14/run.py "$A" "$B" >bench/build14/results.jsonl
python3 bench/build14/frames.py "$A" "$B" >bench/build14/pty.jsonl
python3 bench/build14/inputs.py "$B"
python3 bench/build14/lifecycle.py "$A" "$B"
python3 bench/build14/warden.py "$B"
python3 bench/build14/summary.py
```

The tiny Rust projects use one job. The npm script strips TypeScript types
using Node and executes the JS result. No package downloads or tsc are needed.
Both arms use a supported 512 MiB Node heap setting. Cold means new artifacts
with normal OS caching. The pair uses separate Git repositories. The additional
inputs test uses linked worktrees, real Cargo test, a changed compiler path,
broken configuration and lockfile, and verifies the unaffected worktree.

## Failure and coverage notes

The first sandboxed socket bind was denied. Initial RAM-backed controls are in
tmpfs.jsonl. An initial disk fixture inherited the enclosing Cargo workspace
and failed Rust builds, recorded in nested-workspace.jsonl. Disregard its
invalid-case flag because the original assertion only checked for failure.
Explicit independent workspaces fixed this before the disk baseline
(baseline.jsonl). A redundant fresh dependency build overlapped edits and
failed on the intermediate tree. Neither measured release used it.
Three preliminary PTY launches ended before measurement until the harness
answered the terminal cursor query. An initial Warden slot request was
deferred during high I/O. The strict Make check passed on retry.

Queued cancellation ran on both arms. A's leader was allowed to finish for
safety. B's leader was cancelled and the next command completed within 52 ms.
Those intervals are not comparable. B also passed a 2 MiB binary stream with
exit 17, launch failure, disconnect and daemon restart. The strict Warden
fixture manually wires paths inside a disposable worktree. It does not prove
automatic agent setup. The gate coordinates participating invocations only.
An abrupt supervisor loss or detached descendants still require independent
containment evidence. No 30-minute soak, real providers or capacity claims.

## Local validation at 7862b11

Formatting, workspace Clippy with warnings denied and 408 workspace tests
passed. Cargo deny passed all four categories with 17 duplicate-version
warnings after retrying with advisory database access. The first workspace
run used the installed Warden development build. The subsequent
`bash scripts/verify.sh` used CI's Warden 0.2.0-beta.13 and passed core,
TUI, both release steps and five standard safety checks including cleanup.
Cargo ran offline with one job. The test environment isolated temporary
files and disabled user service bus access. External curl proxy variables
pointed to a closed loopback port, with localhost exempted. The network
canary therefore has different baseline connectivity from unrestricted CI.

## Independent validation pass

### Reliability fixes applied

1. **Pooled CLI shim parity (`runtime/mod.rs`, `runtime/opencode_pool.rs`, `runtime/pool.rs`)**:
   Extracted shared `apply_build_gate_to_warden_spec` and `apply_build_gate_to_command`
   helpers and wired them into both `launch_opencode_daemon` and `launch_pooled_daemon`
   (ACP and OpenAI-compat HTTP pools) so pooled CLI agents receive the same read-only
   shim mount, socket mount, env allowlist, and prepended `PATH` as standalone CLI runs.
   Unit test `build_gate_helpers_mount_and_prepend_only_when_socket_and_shims_exist`
   verifies both present and absent states.
2. **Verified owned descendant containment (`runtime/build_gate.rs`)**:
   `run_admitted` now enables `PR_SET_CHILD_SUBREAPER` on Linux before spawning the build
   tool (failing conservatively if unavailable) and drains all verified owned descendants
   via `/proc/<self>/task/*/children` + `SIGKILL` + `waitpid(-1, WNOHANG)` until `ECHILD`
   on cancellation, daemon disconnect/SIGKILL, and prior to lease release on exit.
   Verified by `bench/build14/reliability.py` (active/queued cancel with `setsid()` and
   `setpgid()` detached descendants, abrupt daemon `SIGKILL` + stale-socket restart,
   stray detached descendant on normal exit, abrupt shim `SIGKILL` direct-child death,
   unrelated canary untouched, 2 MiB binary stream + exit 17, failed launch 125).

3. **Abrupt shim `SIGKILL` containment & fail-closed quarantine (`runtime/build_gate.rs`, `runtime/exec_gate.rs`)**:
   - The shim now sends `ACK_CLEAN_EXIT (1)` or `ACK_CLEAN_INTERRUPTED (2)` **only after**
     `kill_and_reap_owned_descendants()` confirms `ECHILD`.
   - At socket accept, `BuildGateDaemon` captures `PeerContainment` from kernel `SO_PEERCRED`:
     1. **Tier 1 (`WardenCgroup`)**: dedicated `warden-*.scope` cgroup v2 distinct from the
        daemon's cgroup and owned by `geteuid()` -> on raw EOF (abrupt shim death), retains the
        permit, writes `1` to `cgroup.kill`, and polls until `populated 0` and `cgroup.procs`
        is empty, or the pinned scope directory is removed. A replacement at the same path is never targeted.
     2. **Tier 2 (`PidNamespace`)**: dedicated PID namespace distinct from the daemon's
        `/proc/self/ns/pid` (when systemd user scope is unavailable) -> retains the permit,
        opens `pidfd_open`, re-verifies `/proc/<pid>/ns/pid` and effective UID to close PID-reuse
        races, sends `SIGKILL` via `pidfd_send_signal`, and polls until zero members remain
        and the pinned namespace init pidfd confirms exit. Incomplete procfs observations
        leave the permit quarantined. Both tiers require a live socket peer and a verified
        Warden ancestor. Missing identity support falls back to quarantine on abrupt loss.
     3. **Tier 3 (`Uncontained`)**: same cgroup and same PID namespace -> fails closed by
        quarantining the permit (`HeavyExecGate::quarantine_permit`) across daemon restart so no
        second build is admitted while detached host descendants remain unconfirmed.
   - **Verified inside real strict Warden (`bench/build14/warden_abrupt_shim.py`, `warden_abrupt_shim.json`)**:
     - `warden_cgroup_scope`: 7 -> 0 PIDs in `6.74 ms`, next build admitted `+71.7 ms` *after*
       all `setsid()`/`setpgid()` descendants exited (`next_build_rc=0`), host & sibling Warden
       canaries alive.
     - `warden_pid_ns_fallback` (shared host cgroup, no `warden-*.scope`): 7 -> 0 PIDs in
       `13.4 ms`, next build admitted `+67.32 ms` *after* all descendants exited (`next_build_rc=0`),
       host & sibling Warden canaries alive.
     - `reliability.py` uncontained host shim `SIGKILL`: direct child killed via `PR_SET_PDEATHSIG`,
       both detached descendants alive across restart, new admission refused and canary untouched.

### Recovery after an unverified exit

Before granting a build the daemon creates an empty, uniquely named file in
`<socket>.pending/` beside its socket. The file is removed after a clean
acknowledgment or verified containment cleanup. A restart with outstanding
markers or unreadable state disables heavy admission. The default socket
and its state directory must remain private to the coordinator.

There is no timeout-based reset. Stop the coordinator and independently
verify that all previous work is gone before retiring outstanding markers
and restarting. If ownership is uncertain, leave admission disabled.
The disposable test knows every child and uses a private finish file to
let its orphans exit. It only removes its own marker after verifying exit.
This mechanism covers process restarts at the same state path. It does
not protect against deletion of coordinator state or storage failure.

### Representative offline A/B (`bench/build14/ab_rep.py`, `ab_rep.jsonl`)

Five alternating paired repetitions (`AB`, `BA`, `AB`, `BA`, `AB`) comparing normal
release binaries at baseline A (`619c007`) and candidate B (updated head) using a
medium 7-crate offline Rust project (`anyhow` + `serde_json` from existing Cargo cache)
and a genuine multi-module TypeScript build (`bun build --target node`, `bun 1.4.2`).
PSS includes the `build14_gate` daemon (`0.5–0.8 MiB`; daemon CPU `0.010 s` total).

| Scenario | A s (range) | B s (range) | A peak PSS MiB | B peak PSS MiB | Active | Correct |
|---|---:|---:|---:|---:|---:|---:|
| Medium Rust cold | 11.531 (10.376–14.009) | 11.390 (11.105–12.223) | 340.4 (338.7–341.0) | 338.7 (338.3–342.1) | 1 / 1 | 5/5 / 5/5 |
| Medium Rust warm | 0.107 (0.085–0.108) | 0.089 (0.070–0.092) | 19.0 (18.9–19.2) | 18.5 (18.3–18.6) | 1 / 1 | 5/5 / 5/5 |
| TypeScript cold (`bun build`) | 0.075 (0.054–0.077) | 0.044 (0.028–0.218) | 3.8 (3.4–8.5) | 2.5 (1.4–11.7) | 1 / 1 | 5/5 / 5/5 |
| TypeScript warm (`bun build`) | 0.058 (0.042–0.059) | 0.030 (0.029–0.048) | 4.7 (3.3–10.7) | 1.6 (1.3–2.2) | 1 / 1 | 5/5 / 5/5 |
| Rust check first | 5.788 (5.516–6.984) | 5.695 (4.689–7.486) | 300.2 (298.3–302.1) | 298.0 (296.1–303.7) | 1 / 1 | 5/5 / 5/5 |
| Rust check unchanged #1 | 0.030 (0.029–0.032) | 0.088 (0.071–0.124) | 3.5 (2.9–3.8) | 18.5 (18.5–18.7) | 0 / 1 | 5/5 / 5/5 |
| Rust check unchanged #2 | 0.029 (0.028–0.030) | 0.089 (0.069–0.122) | 3.5 (2.9–3.7) | 18.5 (18.3–18.7) | 0 / 1 | 5/5 / 5/5 |
| Rust check invalid | 0.178 (0.168–0.279) | 0.159 (0.142–0.257) | 107.8 (100.0–120.6) | 107.9 (101.2–123.0) | 1 / 1 | 5/5 / 5/5 |
| Pair cold Rust (1-slot) | 22.694 (22.402–22.969) | 22.580 (22.353–22.612) | 341.1 (338.5–342.5) | 338.9 (338.5–342.1) | 1 / 1 | 5/5 / 5/5 |
| Mixed interactive | 10.329 (10.275–10.615) | 10.284 (10.250–10.455) | 341.2 (338.5–342.6) | 338.3 (338.0–341.8) | 1 / 1 | 5/5 / 5/5 |

* Paired throughput: A `5.29 tasks/min` (queue wait `12,266.5 ms`) vs B `5.31 tasks/min` (queue wait `12,182.2 ms`).
* Mixed interactive light probes (`git status --porcelain` + `cargo --version`, n=40 per arm) bypassed the occupied build slot without blocking: A median `47.1 ms` (`38.7–58.5`), B median `44.6 ms` (`38.7–53.8`).
* Aggregate guards: total CPU A `242.013 s` vs B `239.280 s` (daemon `0.010 s` each); min `MemAvailable` A `3,910,140 KiB` vs B `4,176,532 KiB`; cgroup peak A `946.1 MB` vs B `945.6 MB`; PSI some µs (mem/io/cpu) A `244,806 / 470,821 / 2,839,108` vs B `261,165 / 552,142 / 2,297,973`.
* *Limitation*: `ab_rep.py` ran fixtures in `/tmp` (`tmpfs`), so block `write_bytes` reported `0 B`; on-disk block write accounting remains recorded in `results.jsonl`.
* **Performance verdict**: **NEUTRAL** (−0.6% peak paired PSS, +0.4% throughput, both within noise; +58 ms on unchanged `cargo check` due to removing unsafe cached success). No speculative optimizations were added.

### Integrated release TUI (`bench/build14/tui_integrated.py`, `tui_integrated.json`)

Ran the live release `quel` binary (not `--demo`, zero AI provider calls) in a PTY with
its own `BuildGateDaemon` and shims while a 12-crate offline Rust release build
(`anyhow` + `serde` derive + `serde_json`, `28.263 s`) ran through the gate:

* Samples: `721` (`8` missed during Ctrl-U clear/redraw)
* Input-to-frame latency: **p50 `2.174 ms`**, **p95 `8.923 ms`**, **p99 `72.477 ms`**, **max `75.093 ms`**
* Pressure: min `MemAvailable` `4,151,672 KiB`; PSI delta (mem/io/cpu) `615,681 / 1,140,904 / 3,091,058 µs`
* Active cancellation & recovery: cancelled build exited `125`, post-cancel TUI echo latency `1.508–2.447 ms` (8/8), follow-up gated `cargo check` exited `0`, TUI remained alive.

### Final validation at updated head

* `cargo fmt --all -- --check`: PASS
* `cargo clippy --offline --locked --workspace --all-targets -- -D warnings`: PASS
* `cargo test --offline --locked --workspace`: PASS (409 tests including real Warden ACP/OpenAI pool tests and new build-gate wiring test)
* `cargo deny --offline check`: PASS (`advisories ok, bans ok, licenses ok, sources ok`)
* Strict Warden build-gate test (`bench/build14/warden.py`): PASS (`EXIT_CODE=0`)
* Warden safety suite (`bench/run_safety_bench.sh`): PASS (`T1–T5` blocked/contained/redacted, `cleanup_ok=True`)
