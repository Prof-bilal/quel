# Quel v2 — Differentiation Strategy & Master Architecture Blueprint

> **Synthesis of 5 Parallel Deep-Research Tracks** grounded against Quel's existing Rust daemon (`omarchy-botd`), `egui` Wayland UI (`ui/`), and local 7.15 GiB RAM benchmarks (`bench/`).
> **Core Shift:** *"Lightweight" is NOT the USP — it is the enabling physics.* Quel's real USP is **The Local-First AI Department OS: Teach Once, Run Cheaply Forever, Customize Everything, Own Your Data.**

---

## 1. The New Positioning & Why Competitors Can't Copy It

### Why "Lightweight" Alone Loses
NullClaw, ZeroClaw, and PicoClaw already fight on "small binary / low RAM." Users do not pay for megabytes saved—they pay for **completed work, 10× lower AI bills, local data privacy, and zero babysitting.**

### Where 2025–2026 Competitors Break
| Category | Key Players | Verified Failure Modes |
|---|---|---|
| **Dev "AI Companies" & Kanban** | Paperclip, OpenClaw + Mission Control, Vibe Kanban, Devin, MetaGPT | **Paperclip:** Node+Postgres+Docker bloat + "corp-speak" loops (CEO agents inventing fake HR tasks and ignoring human comments). **OpenClaw:** V8 memory leaks (500–750 MB/day), *ClawHavoc* (>1,100 malicious skills), DIY Jira/Slack glue tax. **Vibe Kanban:** Dev-only & `--dangerously-skip-permissions`. **Devin/Cognition:** Cloud-only SWE; Cognition's own essay proved naive parallel-writer multi-agents fail via "Game of Telephone." |
| **SMB "AI Employees"** | Sintra AI, Lindy AI, Motion AI | **Sintra:** Isolated chat boxes that can't talk to each other or touch local files/video. **Lindy:** `$29.99/seat` + 250–1,000 credit burn per deep task. **Motion:** Proprietary walled garden; unusable for local dev CLIs, 20 GB YouTube footage, or private finance ledgers. |
| **Enterprise Agent Platforms** | CrewAI, Relevance AI, Cassidy, Beam AI, n8n/LangGraph | Cloud-only, `$79+/mo` seat/credit traps, SQLite write locks under concurrency, opaque non-deterministic debugging for non-devs. |

### Quel's Uncopyable 5-Pillar Moat
```mermaid
flowchart TB
    P1["1. Agent-Native Org Kernel + Role Packs<br/>(Jira + Slack for Agents across Dev, YT, IG, Finance)"]
    P2["2. AgentTube ('YouTube for Agents')<br/>(Record Once → Compile .qlesson → 10x–50x Cheaper Small Models)"]
    P3["3. Anti-Token-Burn (75–92%) + Experimental Lab<br/>(Cache-Safe, Lazy MCP, Circuit Breakers, Sandboxed A/B Arena)"]
    P4["4. Hybrid Kernel + Tiny-ML RAM Optimizer<br/>(10 Agents in ~650–690 MiB on 8 GB RAM)"]
    P5["5. Hyper-Customizable Native UI (<30–40 MiB)<br/>(egui_tiles + Quel-A2UI Agent-Built Dashboards + .quel-pack)"]

    P1 <--> P2
    P2 <--> P3
    P1 <--> P3
    P3 --> P4
    P1 --> P5
    P3 --> P5
    P4 --> P5
```

Every pillar reinforces the others:
- **Org Kernel** gives agents structured work (Tickets + Scoped Threads) instead of chaotic chat.
- **AgentTube** turns expensive frontier/human runs into compiled `.qlesson` bundles that run on **DeepSeek / Qwen / Local 7B–14B** at **70–85%+ frontier parity and 10×–50× lower cost**.
- **Anti-Token-Burn + Experimental Lab** lets users prove *"DeepSeek + Lesson = 92% of Claude at 11% of the cost"* in a safe local sandbox and promote the winner in 1 click.
- **Hybrid Kernel + Tiny-ML RAM Optimizer** makes running **10+ agents simultaneously on an 8 GB laptop** effortless (`~650–690 MiB` total).
- **Hyper-Customizable Native UI** lets Developers, YouTube Managers, Instagram Creators, and Finance Directors reshape every pane, theme, and widget (or ask an agent to build a native dashboard live) at **<30–40 MiB PSS**.

---

## 2. Pillar 1: Agent-Native Org Kernel + Cross-Role Packs (Jira & Slack for Agents)

To serve **Developers, YouTube Managers, Instagram Creators, and Finance Directors** deeply without falling into the "Swiss Army Knife" tarpit, Quel ships **one thin, deterministic Org Kernel** in `omarchy-botd` (SQLite WAL, `0.00 MB` idle) and pushes all domain workflows into **signed, installable Role Packs**.

### The 4 Kernel Primitives (Solving Cognition's Multi-Agent Critique)
1. **Agent-Native Tickets & Kanban (`tickets` + `ticket_deps`):**
   - Strict contract before an agent can claim: `board_slug`, `owner_bot` (single named owner—never parallel writers), `reviewer`, `version` (OCC), `contract_json` (`objective`, `constraints[]`, `acceptance_criteria[]`, `artifact_refs[]`), and auto-attached `receipt_json` (tokens, USD, peak cgroup RAM, git diff/artifact hash).
   - **Deterministic WIP + Leases:** Moving a ticket to `IN_PROGRESS` atomically acquires its TTL `resource_lease` (`guards.rs`); `IN_PROGRESS <= 1` for heavy local tools (coding PTY / VA-API Video Studio).
   - **No Corp-Speak Loops:** Coordinators can decompose a parent ticket into at most `6` children (`max_depth <= 2`) and cannot invent new roles.
2. **Scoped Channels & Ticket-Bound Threads (`channels` + `thread_messages`):**
   - **Role Channels** (`#engineering`, `#youtube-studio`, `#instagram-growth`, `#finance-ops`) carry low-noise digests and milestone broadcasts—agents do *not* subscribe to raw firehoses.
   - **Ticket Threads (`ticket:<id>`):** Every ticket has one scoped thread. Handoffs between agents pass **only** `contract_json` + `artifact_refs` + a compacted `≤1,500-token` summary (never raw multi-agent transcripts).
   - **Human Override:** A human comment in a ticket thread injects an immediate high-priority override event into the active agent (fixing Paperclip's "agents ignoring human comments").
3. **3-Level Deterministic Escalation Ladder (`escalations` + `org_policies`):**
   - **L0 Auto:** Read-only ops, local drafts, formatting within sandbox & budget.
   - **L1 Peer/Automated Review (`IN_REVIEW`):** `cargo test`, brand-voice lint, CSV ledger reconciliation.
   - **L2 Human Escalation (`ApprovalCard` + Unified `OrgInbox`):** Kernel-enforced gate (non-LLM-bypassable) for `git.push/merge`, outbound social publish, cloud video spend `>$0.50`, financial anomalies, or outbound invoices.
4. **Signed Declarative Role Packs (`~/.config/quel/role-packs/<pack>.toml`):**
   Each pack bundles `agents/*.toml`, `board.toml`, `channels.toml`, `policies.toml`, and sandboxed tools (`0.00 MB` idle):

| Role Pack | Specialist Agents | Kanban Pipeline | Native Local / API Actuators | Mandatory HITL Gates |
|---|---|---|---|---|
| **Engineering** | `architect-triage`, `coder-pty` (`freebuff`/Claude/Codex), `pr-reviewer` | `Backlog → Spec → Worktree Dev → Tests/Review → Merge Ready → Done` | `tty_driver.rs`, Git worktrees, `bwrap` (`net=none`, `~/.ssh` blocked), `cargo`/`pytest` | `git.merge`, `git.push`, `tty.takeover`, new deps |
| **YouTube Manager** | `yt-strategist`, `yt-producer`, `yt-publisher` | `Idea → Script & Hook → Capture/Edit → Thumbnail & SEO → Scheduled → Published` | VA-API `gpu-screen-recorder`, `whisper.cpp`, Typst Thumbnails, `official.api.youtube` | Cloud cinema `>$0.50`, final thumbnail/title, `videos.insert` |
| **Instagram Creator** | `ig-brand-director`, `ig-visual-designer`, `ig-scheduler` | `Concept → Copy & Brand Check → Visuals/Reel → Batch Review → Jitter Queue → Posted` | `brand_kits` (FTS5/vec), Typst 4:5 Carousels, `official.api.instagram` (4/day, 90m spacing) | `hitl_always` before publish; auto-DMs/likes disabled |
| **Finance Director** | `bookkeeper-ingest`, `expense-auditor`, `cfo-reporter` | `Ingest → Categorize → Reconcile → Anomaly Review → Closed` | **Strictly local `bwrap` (`net=none` default!)**, SQLite ledger + CSV/PDF OCR, Typst P&L PDFs | Any anomaly `> threshold`, any outbound invoice/payment, read-only bank feeds |

---

## 3. Pillar 2: "AgentTube" (YouTube for Agents) — 70–85% Frontier Parity on Small Models

### What 2025–2026 Research Actually Proves
- **Agent Workflow Memory (AWM, ICML 2025):** Parameterized procedural runbooks gave **+51.1% relative** lift on WebArena and cut steps from 7.9 → 5.9.
- **SkillWeaver (Apr 2025):** Transferring frontier-synthesized executable APIs to weaker models (e.g., GPT-4o-mini) boosted WebArena success by **+54.3%**.
- **SkillsBench (Early 2026):** Curated, concise (2–3 module) procedural skills delivered **+16.2 to +51.9 pp** gains—whereas *unverified self-generated agent skills scored `0` to `-1.3 pp`*. **Verification & curation are mandatory.**
- **TraceCompiler & Stagehand Auto-Cache (2025–2026):** Compiling recurring traces into deterministic `EXECUTE` nodes + small-model `DECIDE` nodes cuts cost **50×–100×** and latency **10×** (25–45s → 2–6s).

### Critical Legal / ToS Reality Check (Non-Negotiable)
OpenAI, Anthropic, and Google strictly forbid using their outputs/hidden Chain-of-Thought (`<thinking>`) to train or fine-tune competing models.
- **FORBIDDEN in AgentTube:** Never fine-tune/LoRA/SFT weights on proprietary frontier outputs, and **strip all raw `<thinking>` / CoT blocks** before saving any Lesson.
- **100% ToS-SAFE (What AgentTube Actually Stores):** User-owned **compiled deterministic code/scripts** (WASM / declarative HTTP / CLI / Playwright selectors), **environment action traces** (DOM diffs, exit codes, HTTP statuses), **deterministic verification rubrics (`rubric.toml`)**, and **human-edited or open-teacher-authored** (DeepSeek-R1 / Qwen / Llama) concise edge-case playbooks (`<1,500 tokens`).

### Anatomy of an AgentTube Lesson (`.qlesson` — Signed Zstd Archive)
```text
lesson.qlesson (zstd + Ed25519 signature)
├── lesson.toml          # Author key, domain/CLI target, strict capability manifest
├── workflow.graph.json  # Typed DAG: EXECUTE (deterministic code) + DECIDE (small model) + GENERATE
├── scripts/             # Compiled Tier 2 (HTTP TOML) or Tier 3 (WASI WASM) executors
├── selectors.json       # Multi-anchor ARIA/text/CSS locators (not brittle XPath)
├── rubric.toml          # Deterministic postconditions (exit code, JSON schema, DOM, regex)
├── playbook.md          # Concise (<1,500 tokens) edge-case recovery hints (NO raw CoT)
└── replay_preview.webp  # Redacted visual thumbnail for browsing ("YouTube thumbnail")
```

### Why Small Models Hit 70–85%+ Frontier Quality
Small models collapse on 15-step tasks due to compounding error ($0.90^{15} = 20.6\%$). By compiling 11 of 15 steps into deterministic `EXECUTE` nodes, **DeepSeek-V3 / Qwen-14B / Local 7B** only makes **4 bounded `DECIDE` calls** ($0.92^4 = 71.6\%$), and with `rubric.toml` verification + 1 bounded retry (cascading to frontier or floating HITL only on failure), effective completion reaches **80–90%+** at **$0.002–$0.008/run** vs. **$0.25–$0.45/run** (**30×–100× cheaper**).

### Structurally Preventing OpenClaw's *ClawHavoc*
1. **Capability Separation:** `playbook.md` is untrusted text; `bwrap` + Landlock enforces `lesson.toml`'s exact paths and domain allowlist (`~/.ssh`, `~/.aws`, cookies never mounted).
2. **PII Scrubber + Opaque Secret Broker:** Strips secrets/emails on record; injects tokens only into allowlisted HTTP headers on replay.
3. **Ed25519 Pinning + Capability-Escalation Diffing:** Any update adding a domain or binary halts and pops Quel's HITL diff card.
4. **Proof-of-Execution Leaderboards:** No fake star-gaming—rankings weight signed execution receipts per student model (e.g., *"DeepSeek-V3: 89% (412 runs) · Qwen-14B: 81% (198 runs) · Avg: $0.004"*).

---

## 4. Pillar 3: Anti-Token-Burn Stack (75–92% Cut) & Quel Experimental Lab

### A. The 5-Layer Anti-Token-Burn Stack (Inside `omarchy-botd`)
| Layer | Technique | Standalone Cut | How Quel Implements It |
|---|---|---|---|
| **1. Cache-Safe Prompt Compiler** | Static-first prefix (`[System] → [Lesson] → [Repo Map] → [Breakpoint] → [Dynamic]`), zero timestamps in header, canonical sorted tools | **41–80%** API cost (90–98% cached read) | Deterministic Rust prompt builder + Anthropic 5-min TTL batching + DeepSeek disk-cache alignment |
| **2. 3-Stage Lazy MCP Gateway** | Replace 30k–140k `tools/list` dump with 3 meta-tools (~450 tokens): `search_tools`, `describe_tool`, `execute_tool` | **85%+** tool overhead | Local SQLite FTS5 + BM25 index; append-only active tool list preserves prefix cache |
| **3. Observation Masking + Pruning** | Mask tool outputs older than $W=4$ turns (pointer to `quel.get_obs(id)`); Rust stdout compressor (`cargo test`/`git`); Browser AXTree pruning | **50–90%** context/tool tokens | <25 ms Rust stdout filter; AXTree strips 90–99% HTML noise; LLM summarizer only above 70% budget |
| **4. Structured Ticket Diff Handoffs** | Pass typed JSON ticket diffs + artifact paths between agents instead of chat history | **60–85%** inter-agent context | SQLite blackboard enforces schema; kills $O(N^2)$ transcript replay |
| **5. Hard Budgets + 3-Layer Circuit Breakers** | 4-scope caps (Turn / Ticket / Agent Daily / Workspace Monthly) + soft-cap auto-fallback to DeepSeek | **100%** runaway tail spend | **L1** Call-graph hash ($3\times$ repeat) · **L2** Zero git/ticket state-delta ($3$ turns) · **L3** Local embedding cosine $>0.92$ across 3 turns → freeze to HITL |

**UI Integration:** Always-visible top-bar telemetry pill (`Today: $0.42 / $5.00 | Cache: 81% | Saved: $2.18` + 1-click **Emergency Pause All**), plus Savings Waterfall & Tripped Circuit Breakers feed in `Providers & Quota`.

### B. Quel Experimental Lab (Local-First A/B Eval Arena)
A first-class `Lab` view (`0 MB` when closed) where any user (Dev, Creator, Finance) benchmarks **2–4 Variant Tuples** (`model` + `AgentTube lessons` + `prompt` + `budget`) side-by-side on the same task:
- **3-Tier Local Sandboxing:**
  - *Developer (`git_worktree`):* Ephemeral `git worktree` + `bwrap` (`0.40 MiB` PSS) + automated `cargo test`/`pytest`.
  - *Creator (`isolated_dir_dryrun`):* Temp dir + **Dry-Run MCP Interceptor** (outbound `youtube.upload` / `x.post` render as Preview Cards, never live-posted).
  - *Finance (`db_snapshot_dryrun`):* Copy-on-write clone of SQLite/CSV + **Dry-Run API Interceptor** (captures JSON intent diffs + deterministic math/reconciliation assertions).
- **Live 5-Axis Scorecard:** Token Economy (`Cost $` + `Cache %`) · Speed (`TTFT` + `Wall Time`) · **Peak RAM (MB)** from cgroup v2 `memory.peak` · Objective Quality (tests / rubric / math checks) · Optional **Blind Arena Vote** + `Quality / $` badge.
- **1-Click Promote & Replay Loop:** `[★ Promote Variant B → Production]` previews the 3-line `<slug>.toml` diff, saves a rollback snapshot, and hot-reloads `omarchy-botd` in ~10 ms. Any failing production ticket has `[ Replay in Lab ]`.

---

## 5. Pillar 4: Hybrid Kernel + Tiny-ML RAM Optimizer (10 Agents in 8 GB RAM)

### Grounded Reality Check on Your 7.15 GiB Machine (`bench/`)
On your AMD Ryzen 5 7430U (**7.15 GiB usable**, ~4.5 GiB used by OS + Hyprland + browser/IDE, leaving **~2.54 GiB free**), Quel's Rust daemon (`0.47 MiB` awake) and UI (`~60 MiB`) are NOT the bottleneck—**external workers are** (1× `freebuff` = 154 MiB, 1× Node MCP = 47–150 MiB, 1× Chromium = 262 MiB PSS).

### Engineering Verdict: 80% Deterministic Kernel Floor + 20% Tiny Pure-Rust ML (<1.5 MB)
- **Rule #1 (Never Put ML in the Safety Path):** Hard ceilings (`memory.max`), zombie killing (`cgroup.kill`), emergency OOM shedding (`systemd-oomd` + PSI watchdog), heavy-burst mutual exclusion (`Semaphore(1)` for `ffmpeg`/`whisper`/local LLM), and `0.00 MiB` idle socket activation **MUST remain 100% deterministic kernel controls**.
- **Rule #2 (No Python/PyTorch/ONNX Runtime):** Shipping Python would burn 150–400 MiB RAM. The ML policy engine runs in **pure Rust inside `omarchy-botd`**: **<1.5 MB total weights, <0.2 ms inference, <2 MiB RSS**.
- **Where Tiny ML Genuinely Beats Static Heuristics:**
  1. **`AgentRanker` (Tiny GBDT, ~300 KB — Chrome `TabRanker` pattern):** Scores idle workers by revisit probability, **remaining 5-min LLM prompt-cache TTL**, active Hyprland window/repo, and MCP cold-start cost to pick the optimal worker to `cgroup.freeze` → `memory.reclaim` (zram) vs. evict to SQLite.
  2. **`SpikePredictor` (Tiny GBDT regressor, ~300 KB):** Trained on local `smaps_rollup` peak PSS per `(skill_id, repo_size, command_class)`. Predicts `P95 peak PSS` *before* spawn so Quel proactively freezes & compresses lower-ranked workers *ahead* of a spike instead of stuttering mid-task.
  3. **`TTL/Reclaim Bandit` (Online LinUCB, <50 KB in SQLite):** Continuously adapts per-agent freeze/evict TTLs (60s–15 min) and Meta Senpai-style `memory.reclaim` step sizes to each user's personal workflow, balancing RAM headroom vs. cold-start latency and prompt-cache misses.
  4. **`PreWarm` Predictor (Tiny Markov/GBDT, <100 KB):** Unfreezes (`cgroup.freeze=0`, `<50 ms` thaw from zram) the likely next agent/MCP when the user switches Hyprland window or hits the global hotkey—hiding startup behind typing latency.

### Concrete RAM Budget: 10 Configured Agents on 7.15 GiB Usable RAM
| Subsystem | Strategy | Measured / Target PSS |
|---|---|---:|
| Host OS + Hyprland + Browser + IDE | User desktop baseline | ~4,500 MiB |
| `quel-ui` (Optimized Rust/egui) | CPU/SHM or Vulkan + baked mascot sprites | **~30–40 MiB** *(down from 65 MiB)* |
| `omarchy-botd` + SQLite + Tiny-ML Engine | 10 agent state machines + <1.5 MB models | **~20 MiB** |
| Native Core OS Tools (fs, git, IPC, AT-SPI2) | Built into Rust daemon | **0 MiB** |
| **3 Hot Active Agents** | 1× `freebuff` PTY (`157 MiB`) + 1× Shared Lightpanda Pool (`125 MiB`) + 1× Shared MCP Hub (`160 MiB`, replaces 20 duplicate MCPs!) | **~442 MiB** |
| **4 Warm/Paused Agents** | `cgroup.freeze=1` + `memory.reclaim` → **`zram` (`zstd`, ~35% ratio, `<50 ms` thaw)** | **~140 MiB** |
| **3 Cold Agents** | SQLite WAL snapshot + `cgroup.kill` | **0 MiB** |
| **Total Quel Footprint (10 Agents Ready)** | | **~632–642 MiB (<9% of 7.15 GiB)** |
| **Remaining Free Headroom** | Room for 1× heavy burst (`whisper` + `ffmpeg` VA-API) | **~2,000 MiB** |

---

## 6. Pillar 5: Hyper-Customizable Native UI (<30–40 MiB, Zero Electron)

### Immediate Discovery from `ui/benchmarks/PHASE_1.md`
Your existing `egui` Rust UI is already blazing fast (`0.119 s` startup) and only uses **~23.5 MiB** of actual app memory! The reason PSS measured `57.7–64.9 MiB` is **`libLLVM.so.23.1` (24.7 MiB) + `libgallium` (11.3 MiB) = 35.99 MiB (57% of total PSS)** pulled in by Mesa OpenGL for `glow` + live `ghost.frag`.
- **Quick Win (Cuts UI RAM in Half):** Keep `egui`, drop Mesa GL on the idle overlay for **`tiny-skia` + `wl_shm`** (or Vulkan `wgpu`), and **pre-bake mascot sprites** into a cached RGBA atlas instead of raymarching every frame. Steady-state PSS drops to **~26–38 MiB**.

### The 5-Layer "Customize Everything" Stack
1. **Layer 1 — Serializable Pane Layouts (`egui_tiles`):** Replace fixed panels with `egui_tiles::Tree<QuelPane>` (horizontal/vertical/grid/tab splits + floating mascots) stored in `~/.config/quel/workspaces/<name>/layout.json`. Both users (drag-and-drop) and agents (`workspace.apply_layout_patch` with 1-click Undo) can rearrange the workspace.
2. **Layer 2 — Hot-Reloadable Tokens (`theme.toml` + `keymap.toml`):** Semantic colors, fonts, radii, opacity (Omarchy/Zed/pywal compatible) + chorded keybindings mapped to typed `Action`s, hot-reloaded in `<1 ms`.
3. **Layer 3 — Agent-Driven Native UI (`Quel-A2UI`):** Inspired by Google's declarative A2UI protocol (NOT heavy iframe/WebView MCP Apps). Because `egui` is immediate-mode, agents stream JSON layout/data patches over UDS and `quel-ui` renders a whitelisted **native widget catalog** (`MetricCard`, `egui_table` for 100k+ finance rows, `egui_plot` retention charts, `KanbanBoard`, `ApprovalCard`, `ThumbnailGrid`) with **0 DOM overhead and <100 KB state**. A user can literally say *"Add a YouTube retention + script tracker pane on the right"* and get a native 60 FPS widget in milliseconds.
4. **Layer 4 — Sandboxed Custom Widgets (`wasmi`):** Power users can install capability-gated WASM widgets (Zellij pattern) that emit `Quel-A2UI` trees (~1–3 MiB only when active).
5. **Layer 5 — Shareable `.quel-pack` Role Workspaces:** Plain Git repos / tarballs bundling `layout.json` + `theme.toml` + `keymap.toml` + `agents/*.toml` + `views/*.a2ui.json` (e.g., *Dev Studio*, *YouTube Studio*, *IG Creator*, *Finance Ops*).

---

## 7. Phased Execution Roadmap (Zero Bloat, Maximum Signal)

| Phase | Scope | Concrete Measurable Deliverable |
|---|---|---|
| **Phase 1 — Token & RAM Foundation** | Cache-Safe Prompt Compiler + Observation Masking ($W=4$) + Rust CLI pruner + 4-Tier Hard Budgets + L1/L2 Loop Breakers; Deterministic cgroup v2 + PSI + `cgroup.freeze`/zram + Shared MCP Hub + SQLite telemetry logger; Drop Mesa GL (`tiny-skia`/SHM + baked mascot). | `quel-ui` **<38 MiB PSS**; 10 agents **<700 MiB** on 7.15 GiB host; **≥75% token reduction** benchmark vs. naive OpenClaw/Paperclip. |
| **Phase 2 — Agent-Native Org + Custom UI** | SQLite `tickets` (Kanban + WIP + OCC) + Scoped Ticket Threads + `OrgInbox` + `egui_tiles` + `theme.toml` + `Quel-A2UI` native widget renderer + first 3 Role Packs (*Engineering*, *Creator/YT/IG*, *Finance `net=none`*). | Live cross-role demo: 1 prompt executes across Dev + YouTube/IG + Finance inside 1 native customizable workspace. |
| **Phase 3 — AgentTube + Experimental Lab** | `.qlesson` Trace Recorder/Compiler (ToS-safe, no CoT) + `rubric.toml` Verifier + DeepSeek/Qwen student runner + Sandboxed Lab (`git_worktree` + Dry-Run MCP) + Side-by-side `Quality / $ / Peak RAM` Arena + 1-Click Promote. | Viral benchmark artifact: *"Task X: Claude 94% @ $0.38 vs. DeepSeek + Quel Lesson 86% @ $0.005 (76× cheaper)."* |
| **Phase 4 — Tiny-ML RAM Optimizer + Community Hub** | Pure-Rust online LinUCB TTL Bandit (`<50 KB`) + `AgentRanker` & `SpikePredictor` GBDTs (`<1 MB`) trained on Phase 1–3 telemetry; Public Ed25519-signed AgentTube Hub with Proof-of-Execution pass-rate leaderboards. | Adaptive zero-stutter 8 GB multi-agent scheduling + network-effect community moat. |
