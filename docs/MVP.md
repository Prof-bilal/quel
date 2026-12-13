# Quel — Actionable MVP & Commercial Launch Roadmap (`MVP.md` v2.0)

> **Build Order:** **Mock-First Complete UI** ([FRONTEND_PHASES.md](file:///home/abullah/Documents/agent-lean/quel/docs/FRONTEND_PHASES.md)) → **Rust Backend & Moats** ([BACKEND_PHASE_PLAN.md](file:///home/abullah/Documents/agent-lean/quel/docs/BACKEND_PHASE_PLAN.md)) → **Notarized macOS + Linux Launch** ([QUEL_COMMERCIALIZATION_AND_BASE_REPO.md](file:///home/abullah/Documents/agent-lean/quel/docs/QUEL_COMMERCIALIZATION_AND_BASE_REPO.md)).
> **Why This Order:** Every screen, interaction, and IPC contract is visually polished and verified at `<25 MiB` Low Mode RAM *before* writing backend orchestration—eliminating rework and producing a clickable demo immediately.

---

## 1. MVP v1.0 Scope — Strict IN vs. OUT

Optimized for **one scroll-stopping 60-second 1-take launch demo** (*"$0.04 overnight on an 8 GB laptop · 95× cheaper REA-compiled `.qlesson` · Live Taste Graph diff · `bwrap` `net=none` security proof"*):

| Track | ✅ **IN for Commercial v1.0** | ❌ **OUT for v1.0 (Deferred to v1.1+)** |
| :--- | :--- | :--- |
| **Native UI (`quel/ui`)** | Complete Graphite Grey `egui 0.32.3` app (`DESIGN.md`), **Alive + Low/Static** `execve` dual-mode (`<25 MiB` Low Mode), `egui_tiles` layouts, `Ctrl+K`, all 7 lazy Power Tabs wired to `QuelBackend` | WASM `wasmi` user plugin SDK; custom visual shader editor; mobile companion app |
| **Daemon Core (`queld`)** | Vendored `zeroclaw` (`Apache-2.0`) + UDS NDJSON + `0.00 MiB` socket activation + 4-tier budgets + L1/L2 loop breakers + 3-Stage Lazy MCP Gateway + `bwrap`/Seatbelt + `git_worktree` | Pure-Rust Tiny-ML RAM GBDTs (deterministic cgroup v2 + `zram` + PSI covers 80%+ of 8 GB win in v1.0; ML lands in B7) |
| **Cognitive Twin & Vault** | `quel_mind.db` (PRELUDE edit extraction, bi-temporal principles, Day-1 Git bootstrap, 5-stage Silent-by-Default Morning Brief) + `quel_vault.db` (`/pin <url>` `/llms.txt` + auto Research Ledger + No-Guessing Gate) | Multi-user team memory sync |
| **Compiled Skills & REA** | `.qlesson` Trace Recorder/Compiler (ToS-safe, no CoT) + `rubric.toml` Verifier + DeepSeek/Qwen/Ollama runner + REA Tab (`rea-agents` in `bwrap --unshare-net` + AgentEnv → Lab) | Public hosted community AgentTube marketplace (start with local + Git-shared `.qlesson` packs) |
| **Engineering Labs** | Lab A/B Model Arena + 2-Stage **UI & Backend Rater** (`$0` deterministic + `$0.002` cross-family judge) + **Low-Token 3-POV Security Lab** (`tree-sitter` ASG + `bwrap` `FAIL_BEFORE/PASS_AFTER` PoC) | Cloud-hosted CI runner fleet |
| **Channels & Role Packs** | Internal Org Channels + Ticket Threads + 2–3 key External Bridges (GitHub, Slack/Telegram) behind 4-stage `$0`-noise filter; **Founder/Builder** flagship pack (Dev + REA + Demo Video + `net=none` Finance) | Launching 4 separate marketing pitches simultaneously (keep Creator/Finance packs installable, lead with 1 wedge) |
| **Commercialization** | **Polar.sh** (`$29/$59` Early Bird → `$49/$89/$199` + ParityDeals PPP) + **100% Offline Ed25519 License Keys** + **Notarized macOS `.dmg` + Linux binary** | Enterprise SSO/SCIM Control Plane SaaS (add after 10+ Team 5-seat packs sell) |

---

## 2. Master Execution Sequence (Frontend-First → Backend → Launch)

```mermaid
flowchart LR
    F1["F1–F2<br/>Graphite Theme<br/>Alive/Low Mode<br/>Shell + Mock"] --> F2["F3–F4<br/>Brief, Org Board<br/>Channels, Mind<br/>& Docs Vault UI"]
    F2 --> F3["F5–F6<br/>AgentTube, Lab<br/>REA, Onboarding<br/>& UI QA"]
    F3 --> B1["B1–B2<br/>queld + zeroclaw<br/>Quel Mind<br/>& Docs Vault"]
    B1 --> B2["B3–B4<br/>.qlesson + REA<br/>UI/BE Rater<br/>& Security Lab"]
    B2 --> B3["B5–B6<br/>Channels, PTY<br/>Ed25519 License<br/>& macOS .dmg"]
    B3 --> L["Launch<br/>60s Demo · Polar<br/>Show HN / X"]
```

### Stage 1 — Mock-First Complete Frontend ([FRONTEND_PHASES.md](file:///home/abullah/Documents/agent-lean/quel/docs/FRONTEND_PHASES.md))
- **F1:** Graphite Grey Dark/Light theme (`DESIGN.md`) + `mascot_cpu.rs` + `wayland_shm.rs` + `execve` `Alive ↔ Low` switch (`<25 MiB` PSS, `0%` idle CPU/GPU).
- **F2:** Shell Rail, Top Telemetry Bar, `egui_tiles` workspace, `Ctrl+K` Command Palette, frozen `QuelBackend` trait + `MockBackend`.
- **F3:** `Brief / Radar` (Morning Executive Brief + Taste feedback loop) & `Org Board` (Kanban + Receipts).
- **F4:** `Channels` (Internal + External Bridges) & `Mind / Taste` + `Stack & Docs Vault` (`/pin <url>` + Research Ledger).
- **F5:** `AgentTube`, `Lab` (A/B Arena + UI/Backend Rater + 3-POV Security Lab), and `REA` Tab (with AgentEnv → Lab flow).
- **F6:** Onboarding Wizard, Settings/Providers, Offline License Activation UI, and full visual + PSS/CPU verification pass.

### Stage 2 — Rust Backend & Proprietary Moats ([BACKEND_PHASE_PLAN.md](file:///home/abullah/Documents/agent-lean/quel/docs/BACKEND_PHASE_PLAN.md))
- **B1:** `queld` (`zeroclaw` Apache-2.0) + `UdsDaemonBackend` drop-in swap + `bwrap`/cgroups/`zram` + Anti-Token-Burn router + Lazy MCP Gateway.
- **B2:** `quel-mind` (`quel_mind.db` + 5-stage Silent-by-Default proactive loop) + `quel-vault` (`quel_vault.db` + No-Guessing Gate).
- **B3:** `quel-qlesson` compiler + `quel-rea` (`rea-agents` + AgentEnv) + Lab A/B Arena.
- **B4:** `quel-rater` (UI + Backend) + `quel-seclab` (`tree-sitter` ASG + 3-POV Swarm + `bwrap` PoC Verifier).
- **B5:** Channels external bridges (4-stage `$0`-noise filter) + Universal PTY (`freebuff`/Claude/Codex) + local VA-API Video & `net=none` Finance.

### Stage 3 — Commercial Packaging & Launch
- **B6:** `quel-license` (`ed25519-dalek` offline keys) + Polar.sh + ParityDeals PPP + **macOS notarized `.dmg`** (and Windows fast follow).
- **Launch Assets:** 60-second split-screen shock demo + reproducible benchmark scripts + 200-seat Early Bird (`$29` / `$59` / `$149`) across X, `r/macapps`, `r/LocalLLaMA`, Show HN, and Product Hunt.

---

## 3. Go / No-Go Commercial Kill Numbers (First 30 Days Post-Launch)
| Metric | Go Target | Action If Missed |
| :--- | :--- | :--- |
| **Launch Week 1 Revenue** | **`>= $1,000`** (13–17 paid licenses) | Re-cut the 60s hero demo around the single highest-pull feature (e.g., REA→`.qlesson` or Low-Token Security Lab) |
| **30-Day Revenue** | **`>= $5,000–$10,000`** (80–160 licenses) | Double down on highest-converting channel (Show HN vs. YouTube affiliates vs. `r/macapps`) |
| **Refund Rate** | **`< 5%`** (14-day no-questions refund) | Audit onboarding friction & macOS TCC permissions |
| **Technical Proof** | **`< 25 MiB` Low Mode · `>= 30×` `.qlesson` savings · `< $0.50` Security Scan** | Fix before scaling marketing—benchmarks ARE the distribution engine |
