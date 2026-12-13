# Product Requirements Document (PRD): **Quel** (`v2.0`)

**Status:** Active Master PRD (Commercial One-Time-Pay Native Desktop OS)  
**Target Hardware Baseline:** 8 GB RAM Laptops (Linux, macOS, Windows — benchmarked on AMD Ryzen 5 7430U, 7.15 GiB usable RAM)  
**Companion Docs:** [DESIGN.md](file:///home/abullah/Documents/agent-lean/quel/docs/DESIGN.md) · [FRONTEND_PHASES.md](file:///home/abullah/Documents/agent-lean/quel/docs/FRONTEND_PHASES.md) · [BACKEND_PHASE_PLAN.md](file:///home/abullah/Documents/agent-lean/quel/docs/BACKEND_PHASE_PLAN.md) · [MVP.md](file:///home/abullah/Documents/agent-lean/quel/docs/MVP.md) · [QUEL_COMMERCIALIZATION_AND_BASE_REPO.md](file:///home/abullah/Documents/agent-lean/quel/docs/QUEL_COMMERCIALIZATION_AND_BASE_REPO.md)

---

## 1. Executive Vision & Positioning

### 1.1 One-Line Pitch
**"Quel — The Self-Compiling Personal Agent That Learns Your Taste & Works While You Sleep (For Pennies, On Your Own Machine — Pay Once, Own Forever)."**

### 1.2 The 2026 Market Problem
- **AI Subscription Fatigue & Runaway Token Burn:** Users pay $80–$150/mo across fragmented cloud AI subscriptions (Claude, ChatGPT, Cursor, Lindy, Raycast) while autonomous agents (OpenClaw, Codex Security, Paperclip) burn $5–$50/run re-solving identical workflows and grepping full repos.
- **Generic AI Slop & Dumb Cron:** Existing schedulers require spoon-fed instructions and produce generic outputs because agents don't learn *how the user thinks* from edits, rejections, and approvals.
- **Cloud Privacy & Bloat Walls:** Cloud agents cannot reverse-engineer local apps, process 20 GB local video, or reconcile private financial ledgers inside a `net=none` kernel sandbox—and Electron/Node desktop clones eat 500 MB–4 GB idle RAM.
- **Blind Coding & Unverified Security:** Agents guess outdated library APIs without reading docs, ship unrated UI/backend slop, and produce 30–50% false-positive security noise.

### 1.3 Quel's 3 Compounding, Uncopyable Moats
1. **Local OS Actuators (Cloud-Impossible):** Built-in **REA Tab** (reverse-engineer any web/Electron/desktop app into a local API/AgentEnv), **`net=none` Finance** sandboxing, local hardware-accelerated **VA-API/VideoToolbox Video Studio**, and **8 GB multi-agent physics** (`0.00 MiB` idle daemon + `15–22 MiB` Low Mode UI).
2. **Compiled Workflow Distillation (`.qlesson` / AgentTube):** Solve a task once ($0.40) → compile 70–90% of steps into deterministic `EXECUTE` code/scripts + bounded small-model `DECIDE` nodes + `rubric.toml` assertions (100% ToS-safe, zero CoT scraping or weight training) → replay on DeepSeek/Qwen/local 7B at **70–85%+ frontier parity and 30×–95× lower cost**.
3. **Personal Thinking-Level / Taste Graph (`Quel Mind`) + Silent-by-Default Morning Brief:** Passively learns your taste and decision rules from every edit/approval/rejection (`quel_mind.db`, `<16 MiB` RSS), filtering event-driven overnight work at `$0` on noise and delivering 3–5 ready-to-approve deliverables at 8:00 AM.

### 1.4 Non-Negotiable Architecture Laws
1. **Zero Electron, Zero WebView Core:** Native Rust `egui 0.32.3` UI ([DESIGN.md](file:///home/abullah/Documents/agent-lean/quel/docs/DESIGN.md)) with neutral Graphite Grey surfaces and Dual-Mode **`Alive` / `Low (Static)`** in-place `execve` switching (`15–22 MiB` PSS, `0.00%` idle CPU/GPU in Low Mode).
2. **Zero Idle Daemon RAM (`0.00 MiB`):** Socket-activated Rust daemon (`queld` built on Apache-2.0 `zeroclaw` plumbing + private Quel moat crates).
3. **Deterministic Kernel Safety Floor:** `bwrap --unshare-net` / Seatbelt + cgroup v2 + `zram` + `git_worktree` rollback + 4-tier hard budgets. Never put ML or LLMs in the OOM or security boundary.
4. **Local-First Commercial Licensing:** Pay once, own forever + 1 year of updates (`$49 Personal` / `$89 Pro` / `$199 Lifetime` / `$299 Team` + auto-PPP), verified **100% offline** via `ed25519-dalek` (`BINARY_BUILD_DATE <= updates_until`).

---

## 2. Core Product Modules (M1–M8)

### M1: Dual-Mode Native UI (`quel/ui`) & 7 Curated Lazy Power Tabs
- **Graphite Grey Design System:** Neutral graphite dark (`#111214` → `#2A2E35`) & stone light themes, WCAG 2.2 AA/AAA contrast, `Inter` + `JetBrains Mono`, hot-reloaded `theme.toml`, `egui_tiles` customizable pane layouts, `Quel-A2UI` agent-generated native widgets.
- **Dual Visual/Performance Modes:**
  - **Alive Mode (`wayland_gl.rs`):** Animated 3D shader avatar, 3-tier adaptive FPS (`60` → `25` → `0 FPS` `IdleSleep` after 15s), soft elevation shadows.
  - **Low / Static Mode (`wayland_shm.rs`):** Static CPU-baked avatar (`mascot_cpu.rs`), `0 ms` animations, flat 1px borders, `execve` drops 36 MiB Mesa/LLVM in `<70 ms` → `15–22 MiB` PSS, `0%` GPU.
- **7 Lazy-Mounted Power Tabs (`0.00 MiB` when closed; Role Packs pin 4–5 by default):**
  1. **`Brief / Radar`** — Morning Executive Brief (`ApprovalCard`s), overnight spend/cache telemetry, Emergency Pause All kill switch.
  2. **`Org Board`** — Agent-Native Kanban (`tickets` with WIP limits, OCC leases, cost/RAM receipts) + Agent Roster.
  3. **`Channels`** — Dual-namespace Internal Agent Org Channels + External Live Bridges (Slack, Discord, Telegram, Email, GitHub, YT/IG) behind a 4-stage `$0`-noise Rust filter and `READ_ONLY`/`DRAFT_AND_APPROVE` outbound gates.
  4. **`Mind / Taste` + `Stack & Docs Vault`** — Inspectable Cognitive Twin principles, Goal Tree, one-time `/pin <url>` library docs vault, and auto-saved Research Ledger.
  5. **`AgentTube`** — `.qlesson` workflow browser, DAG inspector, Proof-of-Execution pass-rate leaderboards, Ed25519 capability diff cards.
  6. **`Lab`** — 3-in-1 Engineering Lab: **A/B Model Arena** + **Multi-Lens UI/Backend Rater** + **Low-Token 3-POV Adversarial Security Lab**.
  7. **`REA`** — Reverse Engineer Anything (`rea-agents@6.8.0` in `bwrap --unshare-net`): drop URLs, Electron/ASAR, HAR/PCAP, APKs, binaries, or v1/v2 versions → epistemic `OBSERVED`/`INFERRED`/`UNKNOWN` ledger + 1-click **Export AgentEnv → Lab**.

### M2: Quel Mind — Cognitive Twin & Proactive Autonomy (`quel-mind`)
- Pure-Rust SQLite WAL + FTS5 + `sqlite-vec` `int8[256]` + `mmap`-ed Model2Vec (`<16 MiB` RSS).
- Passively extracts bi-temporal Taste Principles from user edits/rejections/approvals (PRELUDE + Hindsight + Zep/Graphiti), bootstrapped Day 1 from local Git/notes.
- Compiles top-12 principles (`<=600 tok`) into static `[TASTE_CONSTITUTION]` (90–98% cache hit).
- 5-stage Silent-by-Default proactive loop: Standing Goals → Local Signal Watchers (`0` tok) → Local LinUCB Utility Gate (`0` tok drop on noise) → `$0.50`-capped `L1` sandboxed execution → 8:00 AM Brief → auto-calibrated $\tau$ threshold.

### M3 — Stack & Docs and verification

The [Stack & Docs frontend](STACK_AND_DOCS.md) supports scoped preferences, user-provided versions, local task matching and inspectable context. The following retrieval and verification capabilities are backend targets.
- One-time `/pin <url>` auto-detects `Accept: text/markdown`, `/llms.txt`, `docs.rs` rustdoc JSON, or shadcn registries → distills `<=300-tok` API signature cards with `ETag 304` refresh.
- Auto-captures every agent web search into `research_ledger` (`<5 ms`, `$0` on reuse).
- Deterministic `guards.rs` gate resolves `package.json`/`Cargo.toml`/`pyproject.toml` lockfiles and blocks `write_file`/`apply_patch` if an unfamiliar library hasn't been verified, with a proposed **82–89%** reduction in documentation tokens to validate against a baseline.

### M4: Multi-Lens Automated UI & Backend Rater (`quel-rater`)
- **Stage 1 (`$0`):** Deterministic Playwright + `axe-core` + overflow/typography/anti-slop (UI) and `clippy`/`tsc` + `lizard` + SQL `EXPLAIN`/N+1 + `schemathesis` + idempotency + `oha` (Backend). Short-circuits 60–75% of broken drafts before spending LLM tokens.
- **Stage 2 (`$0.0007–$0.0022/pass`):** Single-call cross-family judge aligned with `[TASTE_CONSTITUTION]` rating 5 UI lenses or 4 Backend lenses, with bounded auto-fix loop (`>=82/100`, `0` criticals) and `[Override & Teach Taste]`.

### M5: Low-Token Adversarial Security Lab (`quel-seclab`)
- **Stage 1 (`$0`, `<3s`):** `gitleaks` + `osv-scanner`/`cargo-audit` + offline `semgrep` + pure-Rust `tree-sitter` Attack Surface Graph compressing an 80k LOC repo to `<=2,000 tok` ASM + 2-hop taint slices.
- **Stage 2:** 3-POV Swarm sharing the cached ASM prefix: **Hacker POV** (Frontier on high-risk slices), **Clumsy User POV** (Student), **Abusive Power-User / Economic POV** (Student).
- **Stage 3 (`bwrap --unshare-net` `127.0.0.1` loopback):** Proof-by-Exploit Verifier enforcing `FAIL_BEFORE + PASS_AFTER` (`0%` false-positive alert fatigue). **95–97% cheaper** than Codex/Claude Security (`$0.28–$0.45` full scan; `$0.015–$0.04` PR diff).

### M6: AgentTube `.qlesson` Compiler & Runtime (`quel-qlesson`)
- ToS-safe compilation (no frontier CoT, no weight training) into signed Zstd bundles (`workflow.graph.json` + `scripts/` + `selectors.json` + `rubric.toml` + `<1,500 tok` `playbook.md`).
- Immune to *ClawHavoc* via `bwrap`/Landlock capability separation, Ed25519 pinning, capability-escalation diff cards, and Proof-of-Execution pass-rate leaderboards.

### M7: Anti-Token-Burn Router & 8 GB Hybrid RAM Optimizer
- 5-layer anti-burn stack (75–92% reduction): Cache-Safe Compiler, 3-Stage Lazy MCP Gateway (30k–140k → 450 tok), Observation Masking ($W=4$) + Rust stdout/AXTree pruning, JSON Ticket Diffs, 4-tier hard budgets + 3-layer loop breakers.
- 80% deterministic kernel floor (shared MCP Hub, shared browser pool, `cgroup.freeze` → `zram` `zstd`, `Semaphore(1)`) + 20% pure-Rust Tiny-ML (`<1.5 MB` weights) running **10 configured agents in `~640 MiB` on an 8 GB laptop**.

### M8: Cross-Platform Packaging & Offline Licensing
- Linux OSS CLI Core (Apache-2.0) + Commercial Native Desktop (`macOS` notarized `.dmg`, `Linux`, `Windows`) sold via **Polar.sh** + **ParityDeals PPP** + **100% Offline Ed25519 License Keys**.

---

## 3. Target Success & Kill Metrics
| Metric | Target |
| :--- | :--- |
| `quel-ui` Low Mode PSS / Idle CPU | **`15–22 MiB` PSS · `0.00%` CPU · `0%` GPU** |
| `queld` Hibernated PSS / Cold Wake | **`0.00 MiB` · `<15 ms`** |
| 10 Configured Agents on 8 GB Laptop | **`<700 MiB` total PSS** |
| `.qlesson` Student Cost vs. Frontier | **`>=20×–50×` cheaper at `>=75–85%` parity** |
| Security Lab Cost (80k LOC / PR Diff) | **`<$0.50` / `<$0.05` · `0%` unverified Confirmed FPs** |
| UI/Backend Rater Cost per Pass | **`<$0.004`** |
| Launch Week 1 Commercial Validation | **`$1,000+` (13–17 sales)** → Path to **`$10K+`** on Show HN / PH |
