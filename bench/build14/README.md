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
