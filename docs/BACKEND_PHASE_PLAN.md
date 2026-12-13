# Quel Backend Phase Plan (`BACKEND_PHASE_PLAN.md`)

> **Prerequisite:** Complete [FRONTEND_PHASES.md](file:///home/abullah/Documents/agent-lean/quel/docs/FRONTEND_PHASES.md) (F1–F6) so the `QuelBackend` trait and NDJSON IPC contract are 100% frozen before daemon implementation begins.
> **Core Strategy:** Vendor/fork [`zeroclaw-labs/zeroclaw`](https://github.com/zeroclaw-labs/zeroclaw) (**Apache-2.0 / MIT**, `<5 MB` RAM) for commodity plumbing (30–70+ LLM providers, 10+ chat channels, encrypted secrets, `bwrap`, cron) and implement all Quel proprietary moats as clean private Rust crates behind `zeroclaw-api` traits. Swap `MockBackend` → `UdsDaemonBackend` in `quel/ui` with **zero UI rewrites**.

---

## Workspace Architecture (`quel-backend/`)

```text
quel/
├── protocol/              # Shared serde Request / Response / Event NDJSON structs (used by ui + daemon)
├── ui/                    # Native Rust egui UI (Alive/Low Dual-Mode) — swaps MockBackend -> UdsDaemonBackend
├── daemon/                # queld binary (systemd --user socket activation, 0.00 MiB idle)
│   ├── ipc/               # 0600 UDS NDJSON server + tab.subscribe / tab.unsubscribe lifecycle
│   ├── runtime/           # Vendored zeroclaw-api/runtime adapters + shared reqwest HTTP/2 pool
│   ├── guards/            # 4-tier atomic SQLite budgets, L1/L2/L3 loop breakers, TTL leases, No-Guessing Gate
│   ├── sandbox/           # bwrap (--unshare-net, ~/.ssh masked) + systemd-run cgroup v2 + zram/PSI + git_worktree
│   ├── pty/               # portable-pty + vt100 driver (freebuff, Claude Code, Codex)
│   └── mcp_gateway/       # 3-Stage Lazy MCP Gateway (SQLite FTS5 + rmcp, 30k–140k -> 450 tok)
└── crates/                # Quel Proprietary Moat Crates (cleanly separated from upstream zeroclaw)
    ├── quel-mind/         # quel_mind.db: Taste Graph, PRELUDE diff extractor, bi-temporal edges, 5-stage proactive loop
    ├── quel-vault/        # quel_vault.db: /llms.txt & rustdoc distiller, Research Ledger, lockfile resolver
    ├── quel-qlesson/      # .qlesson Trace Recorder, EXECUTE/DECIDE DAG Compiler, rubric.toml Verifier, Ed25519 signer
    ├── quel-rater/        # 2-Stage UI Rater (Playwright+axe+slop) & Backend Rater (EXPLAIN+Schemathesis+oha)
    ├── quel-seclab/       # tree-sitter ASG (<2k tok), static sweep, 3-POV Swarm, bwrap FAIL_BEFORE/PASS_AFTER Verifier
    ├── quel-rea/          # rea-agents@6.8.0 sandboxed bridge + AgentEnv server -> Lab handoff
    ├── quel-ram-ml/       # Phase B7: Pure-Rust <1.5 MB Tiny-ML (LinUCB TTL Bandit, AgentRanker, SpikePredictor)
    └── quel-license/      # Offline ed25519-dalek license verifier (BINARY_BUILD_DATE <= updates_until)
```

---

## Phase B1: Zero-Idle Daemon Core, `zeroclaw` Integration & `UdsDaemonBackend` Swap
**Goal:** Replace `MockBackend` with a real `0.00 MiB`-idle Rust daemon (`queld`) speaking the exact frozen `protocol` NDJSON contract.

- **Deliverables:**
  1. `protocol/`: Extract `QuelBackend` request/event types from `ui/src/backend/mod.rs` into shared crate.
  2. `daemon/` + `zeroclaw`: Socket activation (`LISTEN_FDS` FD 3, `0600` UDS, `0.00 MiB` idle, `<15 ms` cold wake), single-writer SQLite WAL blackboard (`tickets`, `ticket_deps`, `channels`, `thread_messages`, `escalations`), and `UdsDaemonBackend` in `quel/ui`.
  3. **Deterministic Safety & Anti-Token-Burn Foundation:**
     - `bwrap` (`0.40 MiB` PSS, `--unshare-net` default, `~/.ssh`/`~/.aws`/`.env` unmounted) + transient `systemd-run --user --scope` cgroup v2 caps + `git_worktree` 1-click rollback.
     - Cache-Safe Prompt Compiler (static prefix + volatile tail → 90–98% cache hits), Observation Masking ($W=4$), Rust stdout pruner (`cargo test`/`git`), 4-tier atomic USD/token budgets, and L1/L2 loop circuit breakers.
     - 3-Stage Lazy MCP Gateway (`rmcp` + SQLite FTS5: `search_tools` / `describe_tool` / `execute_tool`).
     - Cherry-pick `ironclaw`'s zero-exposure AES-256-GCM host-boundary secret injector.
  4. **Deterministic RAM Floor (80% of 8 GB Win):** Shared MCP Hub, shared Lightpanda/Chromium context pool, Senpai-style PSI `memory.pressure` monitor + `cgroup.freeze` → `zram` (`zstd`, `<50 ms` thaw), `Semaphore(1)` heavy-burst gate, and SQLite telemetry logger (`smaps_rollup` peak PSS, thaw latency, revisit interval).
- **Kill Numbers:** `0.00 MiB` idle PSS · `<15 ms` cold wake · `100%` `cat ~/.ssh` blocked in `bwrap` · `0` `SQLITE_BUSY` under 20 concurrent writers · `>=75%` token reduction vs. naive loop.

---

## Phase B2: `quel-mind` (Cognitive Twin & Proactive Autonomy) + `quel-vault` (Docs Vault & No-Guessing Gate)
**Goal:** Power Tab 1 (`Brief / Radar`) and Tab 4 (`Mind / Taste` + `Stack & Docs Vault`) with real local intelligence in `<20 MiB` total RSS.

- **Deliverables:**
  1. Shared `mmap`-ed `int8[256]` **Model2Vec (`potion-base-4M/8M`)** embedder (`2–4 MiB` RSS, `<1 ms` CPU) + `sqlite-vec` `vec0` + FTS5 hybrid RRF.
  2. **`quel-mind` (`quel_mind.db`):**
     - Passive `mind_episodes` capture on every UI edit/reject/approve (`diff_ratio >= 0.05`).
     - Async batched PRELUDE reflection + Zep/Graphiti bi-temporal `SUPERSEDES` consolidation.
     - Day-1 local Git history / notes Taste Bootstrap (`0` cloud upload).
     - Canonical `[TASTE_CONSTITUTION]` compiler (`<=600 tok` static prefix).
     - **5-Stage Silent-by-Default Proactive Loop:** Rust `inotify`/Git/RSS/ledger watchers (`0` tok) → local LinUCB Utility Gate (drops if $P(\text{accept}) < \tau$) → overnight `$0.50` cap `L1` sandbox execution → Morning Brief cards → dynamic $\tau$ calibration.
  3. **`quel-vault` (`quel_vault.db`)**
     - Migrate the [Stack & Docs profile](STACK_AND_DOCS.md) from local UI state. Preserve project scope, category, policy, user-specified version and instructions. Keep resolved versions and verified evidence separate. Require a repository binding before applying project choices to files.
     - One-time `/pin <url>` auto-detector (`Accept: text/markdown`, `/llms.txt`, `docs.rs` rustdoc JSON, shadcn registry, GitHub AST) + `ETag 304` refresh.
     - Pre/Post web-tool hooks for auto-captured `research_ledger` (`<5 ms`, `$0` on hit).
     - Deterministic **No-Guessing Gate** in `guards.rs` (lockfile resolver blocks unverified library writes until researched/vault-checked).
- **Kill Numbers:** `<16 MiB` combined Mind+Vault RSS · `<5 ms` local retrieval · `82–89%` doc/research token cut · `0` overnight LLM spend on filtered noise.

---

## Phase B3: `quel-qlesson` (AgentTube Compiler) + `quel-rea` (REA Tab) + Lab A/B Arena
**Goal:** Power Tab 5 (`AgentTube`), Tab 6 (`Lab` A/B Arena), and Tab 7 (`REA`), unlocking the **30×–95× cost-cut** killer demo.

- **Deliverables:**
  1. **`quel-qlesson`:**
     - ToS-safe Trace Recorder (strips secrets/PII and **all raw `<thinking>` CoT blocks**; records only environment actions, DOM/CLI diffs, HTTP statuses, exit codes).
     - Parameterizer + `EXECUTE` (deterministic HTTP/WASM/CLI) / `DECIDE` (bounded small model) / `GENERATE` DAG Compiler + `rubric.toml` Verifier + Ed25519 bundle signing + capability-escalation diff checker.
     - Student runner (DeepSeek-V3 / Qwen-14B / Local `llama.cpp`) with bounded retry + frontier/HITL fallback.
  2. **`quel-rea`:**
     - Lazy MCP / CLI bridge to `rea-agents@6.8.0` inside `bwrap --unshare-net` (default static/Electron/HAR/APK/binary/version-diff analysis).
     - Provenance gate enforcement + mandatory `L2 ApprovalCard` for dynamic/write capture.
     - 1-click **Export AgentEnv → `rea environment-serve` inside `bwrap` loopback → Quel Lab** pipeline.
  3. **Lab A/B Arena Engine:** Parallel `git_worktree` / `isolated_dir_dryrun` / `db_snapshot_dryrun` / AgentEnv runner streaming 5-axis telemetry (`Quality / $ / Cache % / Time / cgroup memory.peak`) + 1-click atomic `<slug>.toml` Promote & Rollback.
- **Kill Numbers:** Real verified benchmark showing `>=75–85%` frontier parity on DeepSeek/Qwen at `>=20×–50×` lower cost and `>=5×` faster replay.

---

## Phase B4: `quel-rater` (Multi-Lens UI & Backend Rater) + `quel-seclab` (Low-Token 3-POV Security Lab)
**Goal:** Wire the remaining two Lab sub-modes and connect them as automated quality/security gates on Org Board tickets and overnight PRs.

- **Deliverables:**
  1. **`quel-rater`:**
     - **UI Stage 1 (`$0`):** Headless Playwright (Desktop `1280×800` + Mobile `375×812`) + `@axe-core/playwright` + overflow/clipping/typography/4px-grid/Web Vitals + Anti-Slop heuristic scanner.
     - **Backend Stage 1 (`$0`):** `clippy`/`tsc`/`oxlint`/`ruff` + `lizard` + SQL `EXPLAIN QUERY PLAN`/N+1 hook + `schemathesis` fuzzing + `Idempotency-Key`/concurrency test + `oha` p99/RSS.
     - **Stage 2 (`$0.0007–$0.0022`):** Single-call cross-family judge aligned with `[TASTE_CONSTITUTION]`, bounded auto-fix loop (`git_worktree` regression guard), and `[Override & Teach Taste]` → `quel-mind` feedback.
  2. **`quel-seclab`:**
     - **Stage 1 (`$0`, `<3s`):** `gitleaks` + `osv-scanner`/`cargo-audit` + offline `semgrep` + pure-Rust `tree-sitter` **Attack Surface Graph (`asg_extract.rs`)** compressing repos to `<=2,000 tok` ASM + 2-hop taint slices.
     - **Stage 2 (Shared Cached ASM Prefix):** 3-POV Swarm (`Hacker` Frontier + `Clumsy User` Student + `Abusive Power-User` Student), max 4–6 `get_slice()` calls each.
     - **Stage 3 (`bwrap --unshare-net` `127.0.0.1` loopback):** Proof-by-Exploit Verifier enforcing `FAIL_BEFORE + PASS_AFTER` (`0%` false-positive alert fatigue) + 1-click `[Apply Patch + Save Test / .qlesson Gate]`.
- **Kill Numbers:** Full 80k LOC security scan **`<$0.50`** (`>=90%` cheaper than Codex/Claude Security), PR-diff scan **`<$0.05`**, UI/Backend Rater **`<$0.004/ticket`**, `0%` unverified security alerts in Confirmed tier.

---

## Phase B5: Channels External Bridges, Universal PTY Driver & Creator Media Actuators
**Goal:** Complete Tab 3 (`Channels` live bridges) and local-only media/CLI power skills.

- **Deliverables:**
  1. **Channels 4-Stage Anti-Token-Burn Ingress:** Deterministic Rust allowlist/dedupe (`0` tok) → debounce batcher (`0` tok) → cheap ~150-tok triage → scoped ticket creation; kernel-enforced `READ_ONLY` / `DRAFT_AND_APPROVE` / `SCOPED_AUTO` outbound gates across Slack, Discord, Telegram, Email, GitHub, YT/IG (reusing `zeroclaw-channels`).
  2. **Universal PTY Driver (`portable-pty` + `vt100`):** Supervise `freebuff`, Claude Code, and Codex with `<3 MiB` overhead.
  3. **Local VA-API Video Studio & `net=none` Finance Ledger:** Sequential `<1.0 GB` peak RAM video pipeline (`gpu-screen-recorder` → `auto-editor` → `whisper.cpp` → FFmpeg) + local Typst P&L PDF generator.

---

## Phase B6: Commercial Packaging, Offline Ed25519 Licensing & macOS / Windows Port
**Goal:** Ship a paid, notarized cross-platform release ready for Polar.sh + Show HN / Product Hunt launch.

- **Deliverables:**
  1. **`quel-license` (`ed25519-dalek`):** 100% offline license verification (`BINARY_BUILD_DATE <= license.updates_until`) + Polar.sh webhook signer + ParityDeals auto-PPP integration.
  2. **macOS Port (~90-day target, ~75–82% shared Rust core):** `launchd` socket activation (`0.00 MiB` idle), `sandbox-exec`/Seatbelt isolation, `eframe` native Metal/AppKit windowing (`Alive`/`Low` modes), VideoToolbox hardware capture, Apple Developer ID notarized `.dmg`.
  3. **Windows Port (Fast Follow):** Named Pipes IPC, Restricted Tokens + Job Objects, `eframe` Win32/DX12 windowing, signed MSIX/NSIS installer.

---

## Phase B7: Pure-Rust Tiny-ML RAM Optimizer & Public AgentTube Hub *(Post-Launch Moat)*
**Goal:** Upgrade the deterministic Phase B1 RAM floor with learned personal policies trained on real telemetry logged since Phase B1.

- **Deliverables:**
  1. **Pure-Rust Embedded ML (`<1.5 MB` weights, `<0.2 ms` inference, zero Python):** Online `LinUCB` TTL/reclaim bandit (`<50 KB`), `AgentRanker` GBDT (`~300 KB`), `SpikePredictor` GBDT (`~300 KB`), and `PreWarm` focus predictor.
  2. **Public Ed25519-Signed AgentTube Hub:** Community `.qlesson` registry with CI rubric verification, signed global revocations, and live Proof-of-Execution pass-rate leaderboards.
