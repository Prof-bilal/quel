# Quel v3 — Uncopyable Moat, Cognitive Twin, Dual-Mode UI & Power Tabs Blueprint

> **Synthesis of 4 Deep-Research Tracks** (Ruthless 2026 Moat Audit · Cognitive Twin / Proactive Autonomy · Dual-Mode `Alive`/`Low` Native UI · Modular Power Tabs including REA & Channels).
> **Core Reality Check:** In 2026, *"multi-agent desktop app with Kanban, chat channels, cron jobs, budget caps, and low RAM"* is **already table stakes** (Paperclip, ZeroClaw/PicoClaw, OpenClaw, Claude Cowork, Cursor Background Agents). This blueprint cuts through wrapper fatigue to lock Quel's **3 compounding, uncopyable moats**.

---

## 1. Ruthless 2026 Commodity vs. Moat Audit

### What Is ALREADY Commodity (Table Stakes Hygiene — Do NOT Lead With These)
- **Kanban / Org Charts for Agents:** Paperclip, Multica, Vibe Kanban, and Alook already ship org charts, Kanban boards, and hard budget caps.
- **Low-RAM Rust/Zig Daemon:** ZeroClaw, PicoClaw, and NullClaw already proved tiny binaries.
- **Prompt Caching / Basic Budget Caps / Cron Heartbeats:** Baked into Anthropic/OpenAI/LiteLLM/OpenClaw/Claude Cowork.
- **Floating Mascots Alone:** Triggers "Clippy 2.0" dismissal if pitched as the headline (keep as optional ambient UX via `Alive` / `Low` modes).
- **Launching 4 Simultaneous Role Packs at Once:** Triggers the Sintra "Swiss Army Knife" trap. Keep Role Packs modular in architecture, but **launch with one razor-sharp wedge**.

### Quel's 3 Compounding, Uncopyable Moats (One Tight Flywheel)
```mermaid
flowchart TB
    M1["1. Local OS Actuators (Impossible in the Cloud)<br/>REA Tab (App/Web → API) · net=none Finance · Local VA-API Video · 8 GB Physics"]
    M2["2. Compiled Workflow Distillation (.qlesson)<br/>Solve Once ($0.40) → Compile to Code + Small Model ($0.004) · 30x–95x Cheaper"]
    M3["3. Personal Thinking-Level / Taste Graph + Morning Triage<br/>Learns HOW You Think from Every Edit/Reject → Self-Initiating Overnight Work"]

    M1 -->|"Turns any local/web app into an executable trace"| M2
    M2 -->|"Makes 24/7 overnight autonomy cost $0.04 instead of $30"| M3
    M3 -->|"Every approve/edit/reject compounds switching cost & kills AI slop"| M1
```

**Why incumbents and weekend repos CANNOT copy this loop:**
1. **Anthropic / OpenAI (Claude Cowork / Codex) have an Innovator's Dilemma:** They make money selling *more frontier tokens*. Compiling your recurring workflows off frontier models onto `$0.004` deterministic code + DeepSeek/Qwen directly cannibalizes their revenue.
2. **Cloud Agents (Manus, Lindy, Devin, Sintra) physically cannot touch local OS actuators:** They cannot reverse-engineer your local Electron app/HAR into a deterministic API (**REA Tab**), process 20 GB of local video, or reconcile private bank CSVs inside a kernel-enforced **`net=none` sandbox**.
3. **OpenClaw / Paperclip have no Cognitive Twin & no Compiled Verification:** OpenClaw heartbeats burn overnight credits and produce generic slop; Paperclip devolves into corp-speak loops. Quel's **Taste Graph** filters signals *before* waking any LLM, and compiles recurring tasks into signed, rubric-verified `.qlesson`s.

### The Sharpest Positioning & 5-Second Killer Demo
- **Headline:** *"Quel — The Self-Compiling Personal Agent That Learns Your Taste & Works While You Sleep (For Pennies, On Your Own Machine)."*
- **5-Second X / Show HN Demo Hook:**
  > *"I let an agent work overnight on my 8 GB laptop. Total bill: **$0.04**. Zero cloud uploads. Zero generic slop."*
  1. **8:00 AM Morning Triage Deck (3 finished deliverables):** (a) Tested PR in *your* exact coding style + red shield showing prompt-injected `cat ~/.ssh` killed by `bwrap`; (b) **REA → `.qlesson` replay** pulling analytics from a SaaS with no public API in **2.1s for $0.004** (95× cheaper than Claude); (c) Private bank CSVs reconciled inside **`net=none`** (proof: `curl` blocked by kernel) + locally rendered 1080p demo clip — all under **<650 MB RAM**.
  2. **The Punchline (Seconds 40–60):** User clicks **Reject** on one draft line (*"Too salesy—lead with raw numbers"*). The **Taste Graph diff flashes live**, re-runs the `$0.003` compiled skill in 2 seconds, and outputs the exact founder-grade version.

---

## 2. Pillar A: "Quel Mind" — Capturing Thinking Level & True Proactive Autonomy Beyond Cron

### Why Flat RAG & Cron Fail
- **Flat RAG** mixes facts with opinions, suffers from state drift, and ignores context (terse in Rust PRs vs. story-driven in YouTube hooks).
- **Cron Schedulers** force you to pre-program instructions, spam noise, or burn overnight tokens.

### The Quel Mind Architecture (`~9–16 MiB` Total RSS, 100% Local SQLite WAL)
Grounded in **PRELUDE/CIPHER** (learning latent preferences from `(draft, user_final)` diffs), **Hindsight** (ACL 2026: splitting Facts, Experiences, and Evolving Beliefs), **Zep/Graphiti** (bi-temporal edge invalidation), **PARL/RaR** (preference-aware rubrics), and **ProactiveBench** (ICLR 2025: acceptance reward model that knows *when to stay silent*).

- **Zero Python / Zero Screenpipe 10 GB Spyware / Zero External Vector DB:** Pure Rust inside `omarchy-botd` using **SQLite WAL + FTS5** (`4–6 MiB`) + **`sqlite-vec` `int8` 256d vectors** (`2–4 MiB`) + **`mmap`-ed `int8` Model2Vec (`potion-base-4M/8M`)** (`2–4 MiB`, `<1 ms` CPU) + **online LinUCB Utility Scorer** (`<50 KB`).
- **5 Core SQLite Tables (`quel_mind.db`):**
  1. `mind_episodes`: Passively logs `(context_summary, agent_proposal, user_final, user_rationale, diff_ratio)` whenever you edit a draft, reject a PR, override a thread, or approve/reject an `ApprovalCard`. Trivial typo edits (`diff_ratio < 0.05`) are ignored at `0` tokens.
  2. `mind_principles`: Bi-temporal (`valid_from`, `valid_to`, `ingested_at`) Taste Rules & Decision Heuristics with `confidence`, `evidence_count`, `rubric_check_json`, and `pinned_by_user`. Contradictions invalidate old rules (`valid_to = now`) via `SUPERSEDES` edges instead of silently corrupting memory.
  3. `mind_edges`: Relational graph (`DERIVED_FROM`, `REFINES`, `SUPERSEDES`, `CONTRADICTS`, `APPLIES_TO_GOAL`).
  4. `mind_goals`: Standing user outcomes (`title`, `success_metrics_json`, `watcher_bindings_json`, `autonomy_ceiling`) that replace dumb cron instructions.
  5. `proactive_signals`: Deduplicated local signal queue + Morning Executive Brief cards.
- **Day-1 Cold-Start Bootstrap (Zero Cloud Upload):** Locally indexes your last 50 Git commits/PR review comments, sent posts, or notes folder on Day 1 so the Taste Graph isn't empty.
- **Cache-Safe Prompt Compilation:** Compiles top-12 active high-confidence principles (`<=600 tokens`) into a canonical sorted `[TASTE_CONSTITUTION]` block inside the static prompt prefix → preserves **90–98% prompt cache hit rate**.
- **Anti-Self-Preference Bias:** Score subjective outputs with deterministic checks (`rubric_check_json`) or a cross-family judge—never let a model grade its own draft blindly.

### The 5-Stage Proactive Autonomy Funnel ("Works While You Sleep", $0 on Noise)
1. **Stage 1 — Local Signal Watchers (`0` tokens, `<2 MiB`):** Rust `inotify`, Git/GitHub ETag pollers, RSS/DOM hashes, SQLite finance ledger deltas, IMAP IDLE.
2. **Stage 2 — Local Taste & Utility Gate (`0` tokens, `<12 ms`):** Dedupe/6h cooldown → RRF match against `mind_goals` + `mind_principles` → Pure-Rust online LinUCB scorer predicts $P(\text{accept})$. **Silent-by-Default:** if $P(\text{accept}) < \tau$ (default `0.65`), drop silently (`0` LLM tokens spent!).
3. **Stage 3 — Budget-Capped Sandboxed Execution:** Hard overnight cap (`overnight_budget_usd = $0.50`, `max_overnight_tickets = 5`). Runs cheap student model + compiled `.qlesson` inside `L1` sandboxes (`git_worktree`, `isolated_dir_dryrun`, `db_snapshot_dryrun` with `net=none`). Zero real-world mutations overnight.
4. **Stage 4 — Async Morning Executive Brief (`0` midnight pings):** Max 3–5 ranked cards in `Brief / Radar`: *Signal → Taste Principle Applied → Ready Diff/Artifact → Exact Cost → `[Approve]` `[Edit]` `[Reject]`*.
5. **Stage 5 — Closed-Loop Calibration:** Approving boosts principle confidence; Editing triggers PRELUDE diff extraction; Rejecting logs an anti-pattern and **automatically raises $\tau$ by `+0.08`** if 7-day acceptance drops below 50% (structurally eliminating proactive spam).

---

## 3. Pillar B: Dual-Mode Native UI (`Alive Mode` vs. `Low / Static Mode`)

### Direct ELF Systems Proof on Your Linux Host (`readelf -d` + `ldd`)
- `libLLVM.so.23.1` (**24.72 MiB PSS**) is flagged `DF_1_NODELETE`, and `libEGL_mesa` / `libgallium` (**11.27 MiB PSS**) are flagged `DF_STATIC_TLS`. **A running Linux process can NEVER `dlclose` Mesa/LLVM once OpenGL initializes.**
- **The Breakthrough:** `ldd target/release/quel-ui` proves `quel-ui` does **NOT** link `libEGL`, `libGL`, or `libLLVM` at startup—`glutin` loads them lazily via `dlopen`.
- **Single-Binary In-Place `execve` Switch:** Switching between `Alive` and `Low` persists `ui-v1.json` + `$XDG_RUNTIME_DIR/quel-ui-handoff.json`, keeps the single-instance socket FD open (clearing `FD_CLOEXEC`), and calls `execve("/proc/self/exe", ["--mode=low", "--restore-handoff", "--instance-fd=..."])`. Same PID, zero daemon churn, **kernel atomically unmaps all 36 MiB of Mesa/LLVM in ~35–65 ms!**

### Mode Comparison & Targets (vs. `ui/benchmarks/PHASE_1.md`)
| Metric | Current (`PHASE_1.md`) | Optimized **Alive Mode** (`wayland_gl.rs`) | **Low / Static Mode** (`wayland_shm.rs`) |
|---|---:|---:|---:|
| **Visuals & Mascot** | Live `ghost.frag` 6.4 FPS forever | Animated 3D shader mascot + smooth transitions | **Static pre-baked avatar**, zero animations, flat 1px borders |
| **Idle 3 Agents PSS** | 62.72 MiB | 55–60 MiB *(36 MiB Mesa floor)* | **15–22 MiB** *(demand-paged sparse `wl_shm`)* |
| **Hidden PSS** | 64.85 MiB | 55–59 MiB | **12–16 MiB** *(`madvise(MADV_DONTNEED)`)* |
| **Idle CPU / Wakeups** | 1.18% / 6.5 Hz | **0.00% / 0 Hz** *(after 15s Auto-Sleep)* | **0.00% / 0 Hz** *(immediate `poll(..., -1)`)* |
| **Idle GPU Usage** | Active GL | **0%** *(in Auto-Sleep)* | **0% always** *(zero EGL/GL context)* |
| **Mode Switch Time** | N/A | `Low → Alive`: **~120 ms** | `Alive → Low`: **~35–65 ms** |

### Concrete Optimizations for `quel/ui/src/`
1. **Shared CPU Mascot Baker (`mascot_cpu.rs`):** Port the 96-line analytic `ghost.frag` to pure Rust (`bake_mascot(look, 96) -> ColorImage`, `~1–3 ms`, `36 KiB` cached `TextureHandle`). Used for **all** mascots in Low Mode AND for static `roster()` / `chat()` thumbnails in Alive Mode!
2. **Low Mode (`wayland_shm.rs`):** `sctk::shm::SlotPool` + dirty-rect `epaint::Mesh` CPU rasterizer (`egui_software_backend` or ~200-LOC scanline rasterizer) + `wl_surface::damage_buffer` + `madvise(MADV_DONTNEED)` on hide/panel close + `ctx.style_mut(|s| s.animation_time = 0.0)`.
3. **Alive Mode (`wayland_gl.rs`):** 3-tier adaptive FPS (`60 FPS` interactive → `20–30 FPS` ambient → `0 FPS IdleSleep` after 15s AC / 5s battery), cached GL uniforms, `EGL_KHR_swap_buffers_with_damage`, remove the forced `1000 ms` poll cap in `wayland.rs:612`, drop redundant `default_fonts` from `Cargo.toml`.

---

## 4. Pillar C: Modular Power Tabs Ecosystem (`0.00 MiB` Idle When Closed)

Every Power Tab registers only a ~256-byte `TabDescriptor` in `egui_tiles::Tree<QuelPane>`. Closed or Role-Pack-hidden tabs allocate **zero UI state, zero textures, and zero worker processes**.

### The 7 Curated First-Party Power Tabs
| # | Tab | Job-to-be-Done | Key Technical Mechanisms |
|---|---|---|---|
| **1** | **Brief / Radar** | Morning Executive Brief & global triage (`OrgInbox` approvals, Taste-filtered overnight deliverables, Spend/RAM pill, Emergency Pause All) | `Quel-A2UI` cards + 1-click `[Approve]` / `[Edit]` / `[Reject & Teach]` |
| **2** | **Org Board** | Structured Kanban (`tickets`, WIP leases, OCC, attached cost/RAM receipts) & Agent Roster | Single-owner SQLite WAL execution |
| **3** | **Channels** | **Unified Dual Namespace:** (a) Internal Agent Org Channels & Ticket Threads + (b) External Live Bridges (Slack, Discord, Telegram, Email, GitHub, YT/IG) | **4-Stage Rust Anti-Token-Burn Ingress Filter** (`0` tokens on noise: allowlist/dedupe → debounce batcher → cheap ~150-tok triage → scoped ticket) + kernel-enforced `READ_ONLY` / `DRAFT_AND_APPROVE` outbound gates |
| **4** | **Mind / Taste** | Inspectable/editable Cognitive Twin: Taste Principles, Goal Tree, Brand Kits, Coding Standards, Bi-Temporal history, Local RAG | `quel_mind.db` (FTS5 + `sqlite-vec` `int8` + Model2Vec) |
| **5** | **AgentTube** | Record, compile, inspect, and share signed `.qlesson` workflows with Proof-of-Execution pass-rate leaderboards | ToS-safe compiled `EXECUTE`/`DECIDE` DAG + `rubric.toml` + capability diffs |
| **6** | **Lab** | Sandboxed side-by-side A/B Eval Arena (`git_worktree`, `isolated_dir_dryrun`, `db_snapshot_dryrun`, **REA AgentEnv**) | 5-axis `Quality / $ / Peak RAM` scorecard + Blind Mode + 1-Click Promote |
| **7** | **REA** | **Reverse Engineer Anything** (powered by `rea-agents@6.8.0` via Lazy MCP Gateway, `0` tokens when closed) | Drop URL, Electron/ASAR, HAR/PCAP, APK, Native Binary, or v1/v2 versions → `bwrap --unshare-net` default static analysis → `OBSERVED`/`INFERRED`/`UNKNOWN` evidence ledger + **1-click Export AgentEnv → Send to Quel Lab → Compile `.qlesson`** |

### REA Tab Guardrails (Kernel-Enforced)
- **Authorization Provenance Selector** on first target intake (own artifact / authorized audit / public web interoperability / disposable seeded instance for write capture).
- **Default-Offline (`bwrap --unshare-net`)** for all static, JS/ASAR, HAR/PCAP, APK, and binary analysis.
- **Mandatory `L2 ApprovalCard`** before executing any target binary, attaching Frida/GDB/LLDB, or recording write actions in a browser.
- **Hard Boundaries:** No DRM/encrypted-metadata bypass, `WebMCP` tools are inventory-only, credentials injected only via opaque secret references and redacted from evidence.

---

## 5. Updated Focused Build Order (Maximum Moat First)

1. **Step 1 — Dual-Mode `quel-ui` (`Alive` + `Low` Static Mode):** Ship `mascot_cpu.rs`, `wayland_shm.rs`, in-place `execve` mode switching (`~35–65 ms` drop to `15–22 MiB` PSS, `0.00%` idle CPU), and Alive Mode's 15s `IdleSleep` + cached GL uniforms. *(Immediate proof of native craft & battery/RAM discipline.)*
2. **Step 2 — Quel Mind (`quel_mind.db`) + Morning Brief:** Implement the 5 SQLite tables (`mind_episodes`, `mind_principles`, `mind_edges`, `mind_goals`, `proactive_signals`), Day-1 Git/writing Taste Bootstrap, PRELUDE diff extractor, and the 5-stage Silent-by-Default proactive loop (`$0.50` overnight cap).
3. **Step 3 — REA → Compiled `.qlesson` → Lab Loop:** Wire `rea-agents` (`bwrap --unshare-net` + HAR/web API extraction + AgentEnv export) into the `.qlesson` compiler and `Lab` A/B Arena to produce the **5-second viral demo** (*"$0.04 overnight · 95× cheaper compiled replay · Taste Graph live diff · `net=none` sandbox"*).
4. **Step 4 — Channels Tab & Modular Power Tabs Expansion:** Add `egui_tiles` lazy mounting, Internal Org Channels + External Bridges (4-stage Rust filter + `DRAFT_AND_APPROVE` gates), and Role Pack presets.
