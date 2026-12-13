# Quel Frontend Phases Plan (`FRONTEND_PHASES.md`) — Mock-First Complete Native UI

> **Core Strategy:** Build and polish **100% of the Quel native UI, all 7 Power Tabs, Alive/Low Dual-Mode, Settings, Onboarding, and every interactive user flow** against a deterministic `MockBackend` trait **BEFORE writing backend daemon logic**.
> **Why Mock-First Wins:**
> 1. Locks the exact `Backend` trait + event stream contract before `queld` is built (zero frontend/backend rework).
> 2. Lets us run our own **UI Rater & visual/RAM benchmarks** on every single screen in both `Alive` and `Low` modes while iterating in seconds.
> 3. Produces a clickable, demo-ready prototype for early user feedback immediately.
>
> **Design & Crate Reference:** Every color, font, spacing token, and crate version follows [DESIGN.md](file:///home/abullah/Documents/agent-lean/quel/docs/DESIGN.md).

---

## 0. Architecture: Clean `Backend` Trait Boundary (`ui/src/backend/`)

All UI code talks strictly to `trait QuelBackend` (never hardcoded dummy data inside widgets). In the Frontend Phases, `MockBackend` simulates realistic streaming tokens, cgroup RAM telemetry, `bwrap` security blocks, Taste Graph diffs, Rater cycles, and REA evidence ledgers. When backend phases begin, we simply swap `MockBackend` for `UdsDaemonBackend` with **zero UI rewrites**.

```text
ui/src/
├── main.rs                  # CLI flags (--mode=low|alive, --windowed), single-instance FD, execve respawn
├── design/                  # DESIGN.md tokens, theme.toml loader + notify hot-reload, reusable widgets
│   ├── theme.rs             # Graphite Dark & Stone Light Color32 palettes + egui::Visuals mapper
│   ├── widgets.rs           # PanelCard, MetricPill, ApprovalCard, ScorecardView, EpistemicChip, CodeDiff
│   └── a2ui.rs              # Quel-A2UI declarative JSON-to-native egui renderer
├── renderer/                # Dual-Mode presentation layer
│   ├── mascot_gl.rs         # Alive Mode: ghost.frag + cached GL uniforms + 3-tier adaptive FPS
│   ├── mascot_cpu.rs        # Shared: pure-Rust 90-LOC analytic baker (36 KiB cached TextureHandle)
│   ├── wayland_gl.rs        # Alive Mode: EGL + swap_buffers_with_damage + 15s IdleSleep
│   └── wayland_shm.rs       # Low Mode: sctk SlotPool + ~250-LOC epaint::Mesh CPU rasterizer + MADV_DONTNEED
├── backend/
│   ├── mod.rs               # Frozen trait QuelBackend + Request/Event/Domain structs
│   └── mock.rs              # Rich deterministic MockBackend (streaming replies, timers, realistic fixtures)
├── shell/
│   ├── mod.rs               # App shell: 48px Rail, 38px TopBar (Spend/Cache/RAM pill + Kill Switch)
│   ├── workspace.rs         # egui_tiles::Tree<QuelPane> + layout.json persistence + Role Pack presets
│   ├── command_palette.rs   # Ctrl+K modal (/pin, /mode, /ticket, tab jump, agent summon)
│   └── onboarding.rs        # First-run wizard (Role Pack pick, Day-1 Taste Bootstrap mock, Mode pick)
└── tabs/                    # 7 Lazy-Mounted Power Tabs (0.00 MiB when closed)
    ├── brief.rs             # Tab 1: Brief / Radar (Morning Executive Brief + OrgInbox + Telemetry)
    ├── org_board.rs         # Tab 2: Org Board (Kanban + egui_dnd + Ticket Contract + Agent Roster)
    ├── channels.rs          # Tab 3: Channels (Internal Org + External Bridges + Inline ApprovalCards)
    ├── mind_vault.rs        # Tab 4: Mind / Taste + Stack & Docs Vault + Research Ledger
    ├── agent_tube.rs        # Tab 5: AgentTube (.qlesson browser, DAG viewer, PoE leaderboard, capability diff)
    ├── lab.rs               # Tab 6: Lab (A/B Model Arena + UI/Backend Rater + 3-POV Security Lab)
    └── rea.rs               # Tab 7: REA (Dropzone, Evidence Ledger, Code/API Inspector, Diff, AgentEnv)
```

---

## Phase F1: Design System Foundation & Dual-Mode Engine (`Alive` + `Low / Static`)
**Goal:** Upgrade existing `quel/ui` to the Graphite Grey design system, wire verified crates, and prove the `Alive` vs. `Low` in-place `execve` switch on Linux Wayland + `--windowed` cross-platform mode.

- **Crates Added:** `egui_tiles = "0.13"`, `egui_table = "0.4"`, `egui_plot = "0.33"`, `egui_commonmark = "0.21"` (no `syntect`), `egui-phosphor = "0.10"` (`regular`), `egui_dnd = "0.13"`, `rfd = "0.15"` (`xdg-portal`), `notify = "8"`. Drop `eframe`'s `default_fonts`.
- **Deliverables:**
  1. `design/theme.rs`: Graphite Grey Dark + Stone Grey Light tokens (`DESIGN.md`), `Inter` + `JetBrains Mono` font loading, `theme.toml` live hot-reload via `notify`.
  2. `renderer/mascot_cpu.rs`: Pure-Rust port of `ghost.frag` baking `96×96` static sprites (`~36 KiB` each), reused for static roster/chat thumbnails in Alive Mode and all avatars in Low Mode.
  3. `renderer/wayland_shm.rs` + `main.rs` `execve` switch: Single-binary `Alive ↔ Low` toggle preserving PID, single-instance FD, and active pane via `$XDG_RUNTIME_DIR/quel-ui-handoff.json`.
  4. Alive Mode fixes: 3-tier adaptive FPS (`60` active → `25` ambient → `0 FPS IdleSleep` after 15s), cached GL uniforms, `swap_buffers_with_damage`, remove `1000 ms` poll cap.
- **Mock-First Exit Gate:**
  - `Alive → Low` switch completes in **`< 70 ms`** and drops PSS from `~60 MiB` to **`< 25 MiB`** with **`0.00%` idle CPU** and **`0%` GPU**.
  - All WCAG 2.2 AA contrast ratios verified across Graphite Dark and Stone Light.

---

## Phase F2: App Shell, `egui_tiles` Workspace, Command Palette & `MockBackend` Contract
**Goal:** Build the persistent shell chrome, lazy tab mounting (`0.00 MiB` closed), Role Pack workspace presets, and the complete frozen `QuelBackend` trait + `MockBackend`.

- **Deliverables:**
  1. **Left Icon Rail (48 px / 200 px expandable):** Phosphor icons for the 7 Power Tabs (filtered by active Role Pack + `+ Add Tab`), Agent Dock shortcut, Mode toggle (`Alive`/`Low`), and Settings/License gear.
  2. **Top Status Bar (38 px):** Global Search / `Ctrl+K` trigger, **Live Telemetry Pill** (`Today: $0.42 / $5.00 · Cache: 88% · RAM: 21 MiB`), Role Pack switcher (`Engineering` / `YouTube` / `Instagram` / `Finance` / `Founder`), and clickable **Emergency Pause All** red kill switch.
  3. **`egui_tiles` Workspace (`workspace.rs`):** Drag-to-split/tab/grid panes, `layout.json` save/restore, and `Quel-A2UI` declarative JSON-to-native widget renderer (`a2ui.rs`).
  4. **Command Palette (`Ctrl+K`):** Instant fuzzy jump to any tab, `/pin <url>`, `/mode low|alive`, `/ticket`, `/lab`, or `@agent` quick chat.
  5. **`MockBackend` (`backend/mock.rs`):** Realistic stateful mock engine with simulated streaming text deltas, clickable approvals that mutate mock state, mock cost/cache counters, and simulated background overnight brief generation.
- **Mock-First Exit Gate:** Switching Role Packs rearranges `egui_tiles` cleanly; closing a tab drops its `Box<dyn PowerTabState>` immediately (`0` leaked state); `Ctrl+K` navigates every flow keyboard-only.

---

## Phase F3: Core Daily Driver Tabs — `Brief / Radar` & `Org Board`
**Goal:** Make the "Works While You Sleep" Morning Executive Brief and Agent-Native Kanban fully interactive with mock data.

- **Tab 1 — `Brief / Radar` (`tabs/brief.rs`):**
  - Top KPI strip (`Overnight Spend: $0.04` · `Tasks Ready: 3` · `Attacks Blocked: 1` · `Cache Saved: $2.18`) with `egui_plot` spend/cache sparkline.
  - **Morning Executive Brief Deck:** 3–5 ranked `ApprovalCard`s (1 Engineering PR + blocked `cat ~/.ssh` red shield, 1 REA-compiled `$0.004` analytics run, 1 `net=none` Finance P&L PDF).
  - Interactive buttons: `[Approve]` (animates/moves to Done), `[Edit]` (opens inline diff editor → triggers mock Taste Graph extraction toast!), `[Reject & Teach Taste]` (opens 1-line rationale input → updates mock `Mind` principles!).
- **Tab 2 — `Org Board` (`tabs/org_board.rs`):**
  - Drag-and-drop Kanban (`egui_dnd`: `Backlog` → `Ready` → `In Progress` → `In Review` → `Done`) with visible WIP limit badges (`1/1`) and TTL lease indicators.
  - Ticket Detail Drawer: Structured `contract_json` (objective, acceptance criteria, artifact links), attached **Execution Receipt** (tokens, `$`, peak cgroup RAM, git branch), `[Replay in Lab]` button, and Agent Roster / Create Agent modal (with Alive/Low avatar customizer).
- **Mock-First Exit Gate:** Full click-through of the 60-second Morning Brief → Reject & Teach Taste → Re-run loop works end-to-end on mock data.

---

## Phase F4: Collaboration & Memory Tabs — `Channels`, `Mind / Taste`, & `Docs Vault`
**Goal:** Build the dual-namespace Channels workspace and the inspectable Cognitive Twin + Stack/Docs Vault UI.

- **Tab 3 — `Channels` (`tabs/channels.rs`):**
  - Dual-section left rail: **Internal Org Channels** (`#engineering`, `#youtube-studio`, `#finance-ops`, `ticket:#142`) vs. **External Bridges** (Slack, Discord, Telegram, Email, GitHub, YT/IG) with live per-bridge **Filter & Token Meter** (`142 filtered / 3 triaged · $0.002`) + Pause toggle.
  - Center virtualized stream with collapsed noise indicator, inline editable outbound **`ApprovalCard` drafts** (`[Approve & Send]` / `[Discard]`), and composer supporting `@agent`, `/ticket`, `/override`.
  - Collapsible Right Filter Drawer showing `READ_ONLY` / `DRAFT_AND_APPROVE` / `SCOPED_AUTO` policy selector and daily `$` cap slider.
- **Tab 4 — Mind & Taste** (`ui/src/taste.rs` and `ui/src/vault.rs`)
  - **Taste rules** supports search, confidence bars, evidence counts, active and superseded history, and locking pinned rules.
  - **Goal tree** has its own tab with a completion meter, open-only filter, collapsible branches and a goal editor. The editor stores success measures, source and agent permissions locally.
  - **Stack & Docs** is the third tab. See [the workflow and research](STACK_AND_DOCS.md). Add links or named instructions, set project scope, category, policy and version, then preview and copy task context. Dashboard Docs Vault opens the same library.
- **Frontend checks** — Rejecting a brief adds a Taste rule. A saved source can appear in matching local chat requests and ticket previews. External bridges receive no stack context. Links remain unverified.
- **Backend follow-up** — Document retrieval, the research ledger, verified provenance and measured savings belong to B2.

---

## Phase F5: Power & Lab Tabs — `AgentTube`, `Lab` (Eval + Rater + Security), & `REA`
**Goal:** Complete the 3 high-moat engineering & workflow tabs so every single v2/v3/v4 differentiator is visually tangible and interactive.

- **Tab 5 — `AgentTube` (`tabs/agent_tube.rs`):**
  - Browseable `.qlesson` grid with thumbnail previews, **Proof-of-Execution Leaderboard badges** (`DeepSeek-V3: 89% · $0.004` vs `Claude: 94% · $0.38`), interactive `EXECUTE` / `DECIDE` / `GENERATE` DAG inspector, `rubric.toml` viewer, and Capability-Escalation Diff modal (`Ed25519 Verified`).
- **Tab 6 — `Lab` (`tabs/lab.rs`) — 3 Sub-Modes in One Clean Tab:**
  1. **A/B Model Arena:** Side-by-side 2–4 Variant columns (`Frontier` vs `DeepSeek + .qlesson` vs `Local Qwen`), live 5-axis telemetry (`Quality / $ / Cache % / Time / Peak RAM`), Blind Mode toggle, and **`[★ Promote to Production]`** config diff modal.
  2. **UI & Backend Rater View:** Reusable `ScorecardView` showing Stage 1 (`$0` axe/overflow/SQL/fuzz checks) + Stage 2 multi-lens breakdown bars + Desktop/Mobile preview toggle + `[Auto-Fix 1x ($0.002)]` + `[Override & Teach Taste]`.
  3. **Adversarial Security Lab:** Attack-Surface Compression banner (`80k LOC → 1,640 tok ASM · 98.6% compressed · $0.00`), 3-POV filter chips (`Hacker` / `Clumsy User` / `Abusive User`), `CONFIRMED (PoC Verified)` list with side-by-side **`FAIL_BEFORE → PASS_AFTER`** PoC output + minimal diff + `[Apply Patch + Save Test]`.
- **Tab 7 — `REA` (`tabs/rea.rs`):**
  - 3-Pane `egui_tiles` layout: Left Dropzone (`+ Drop File / HAR / Electron / URL` via `rfd` + Provenance Gate modal + Evidence Ledger `ev_*` & Unknowns checklist), Center Tabbed Inspector (`Overview Graph` / `Artifacts & Code` via `egui_table` / `Version Diff` / `AgentEnv Studio`), Right REA Chat with clickable **`[OBSERVED]` / `[INFERRED]` / `[UNKNOWN]`** and `[ev_123]` chips.
  - 1-click `[Export AgentEnv → Open in Lab]` handoff flow wired to Tab 6!

---

## Phase F6: Onboarding, Settings, Providers, Offline License UI & Visual QA Polish
**Goal:** Finish all secondary modals, first-run experience, and run a full visual + RAM audit across both modes before backend work begins.

- **Deliverables:**
  1. **First-Run Onboarding Wizard (`shell/onboarding.rs`):** 3-step flow (<60s): Pick Role Pack → Pick Visual Mode (`Alive` vs `Low/Static`) → Optional Day-1 Taste Bootstrap (pick local Git repo/notes) + Connect Provider (BYOK OpenAI/Anthropic/DeepSeek/Ollama).
  2. **Settings & Providers Modal:** Provider/Quota table + OAuth/API key vault UI, `Alive`/`Low` performance settings (Auto-Sleep timer, cgroup RAM ceiling slider, overnight `$` cap), Theme picker (`Graphite Dark` / `Stone Light` / `Edit theme.toml`), Keymap editor, and **Offline License Activation** (paste Ed25519 key → instant `Personal / Pro / Lifetime` badge + `Updates until YYYY-MM-DD`).
  3. **UI Verification & Benchmark Pass:** Measure real Linux PSS/CPU in both `Alive` and `Low` modes across all 7 tabs, verify `0.00 MiB` tab unload on close, and run a Playwright/manual visual contrast & readability audit against `DESIGN.md`.

---

## Summary Timeline (Mock-First Frontend)
| Phase | Focus | Target Deliverable |
| :--- | :--- | :--- |
| **F1** | Design System + `Alive`/`Low` Dual-Mode | Graphite Grey theme + `execve` switch `<25 MiB` Low Mode |
| **F2** | Shell + `egui_tiles` + `Ctrl+K` + `MockBackend` | Frozen `QuelBackend` trait + Role Pack workspaces |
| **F3** | `Brief / Radar` + `Org Board` | Clickable Morning Brief + Taste feedback + Kanban |
| **F4** | `Channels` + `Mind / Taste` + `Docs Vault` | Dual-namespace Channels + `/pin` Vault + Research Ledger |
| **F5** | `AgentTube` + `Lab` (Eval/Rater/Sec) + `REA` | All 3 high-moat tabs wired together end-to-end |
| **F6** | Onboarding + Settings + License UI + QA | Complete clickable native app ready for `UdsDaemonBackend` swap |
