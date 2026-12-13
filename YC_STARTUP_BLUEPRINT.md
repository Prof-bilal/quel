# `omarchy_bot` — YC Startup Blueprint & Competitive Edge

> **Master Synthesis** of 8 deep-research reports in [research/](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/).  
> **Core Question:** *Where do all existing AI agents fail, how do we make "zero-dashboard, floating desktop, ~0 MB idle + built-in power" technically real, and what is the single strongest YC-fundable USP?*

---

## 1. Where Every Competitor Fails (Full 6-Category Scan)

Full details & sources: [competitors_full_landscape.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/competitors_full_landscape.md), [failure_modes_and_architecture.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/failure_modes_and_architecture.md), [verification.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/verification.md).

| Category | Key Players | Architecture / UI | Verified Failure Modes |
|---|---|---|---|
| **1. Agent Daemons & OpenClaw Clones** | OpenClaw, ZeroClaw, PicoClaw, NullClaw, NanoClaw, IronClaw, OpenFang, Goose | Node/TS or Rust/Go/Zig; CLI or localhost web dashboard | **OpenClaw:** leaks 500–750 MB/day into V8 OOM crashes (GitHub #45064, #51097); 30-min heartbeat token burn; exposed port `18789` + `CVE-2026-25253` ("ClawBleed" RCE) + *ClawHavoc* (>1,000 malicious skills). **Rust/Go/Zig clones (NullClaw/ZeroClaw/PicoClaw):** slash RAM, *but* trade away desktop UX for raw CLI/TOML/web dashboards, suffer sparse bridges/impostor repos, and OpenFang triggers overnight autonomous token burn. **Goose:** heavy Electron desktop + context doom spirals. |
| **2. Computer-Use & OS-Control Agents** | Anthropic CU, OpenAI Operator/CUA, ByteBot, Cua/Lume, Simular/Agent S, MS UFO, UI-TARS, Ace, Open Interpreter, Screenpipe | Cloud VM, Docker container, or Rust+Electron | **Cloud VLMs:** 40×–45× token tax vs. APIs (1.5k–4.8k tokens/screenshot), glacial latency, and **long-horizon collapse** (OSWorld 2.0 strict completion drops to **20.6%–31.4%**). **Local tools:** ByteBot needs 1–2 GB idle / 4–6 GB active; UI-TARS needs 16–24 GB VRAM; **Screenpipe** spikes from 1–4 GB to 10 GB+ RAM / >100% CPU while reporting "healthy". |
| **3. Floating Desktop Overlays** | Cluely, Highlight AI, Raycast AI, Glass, Pieces OS, Limitless | Electron overlays or macOS-only native | **Electron overlays (Cluely, Glass, Highlight):** burn 500 MB–2 GB+ idle RAM, drain battery, lag 3–5s. **Pieces OS:** leaks up to 75% system RAM (users restart every 30–40 min). **Raycast / Limitless:** no native Linux client. |
| **4. Browser & Workflow Automation** | browser-use, Skyvern, Browserbase, Stagehand, n8n, Lindy, Gumloop | Python+Chromium, Docker+Postgres, or Cloud SaaS | 200–500 MB+ per browser agent; orphaned headless Chrome trees (reports of 31 GB RAM / 70+ zombie Chrome processes); DOM hallucinations & anti-bot walls; n8n JSON-blob workflows break Git; Lindy/Gumloop unpredictable cloud credit burn. |
| **5. Creator / Video & Social Tools** | Postiz, Buffer, Publer, OpusClip, Descript, Screen Studio | 6–9 Docker containers, Electron, or macOS-only | **Postiz** (OSS Buffer): 6–9 Docker containers + 32 idle Temporal workers (GitHub #1570) = **4–8 GB idle RAM**. **Descript:** Electron (16–32 GB RAM rec.). **Screen Studio:** macOS-only, manual clicking, no Linux/CI. **Buffer/Publer:** $4–6/mo per channel (so "cheaper Buffer" is a weak wedge) + silent OAuth expiry. |
| **6. Multi-Agent CLI Orchestrators** | Agent of Empires (`aoe`), Claude Squad, Vibe Kanban, Crystal, Conductor, Superset | Rust/Go tmux TUI or Electron GUI | TUI tools (`aoe`, Claude Squad) are coding/worktree-only with no OS secret-hiding (`bwrap`/Landlock), no cross-agent token/PSI throttling, no desktop approval HUD, and suffer orphaned PTYs / `.git/index.lock` collisions. GUI wrappers add Electron bloat and UI-vs-process state drift. |

**Cross-cutting failure across ALL categories:**
- **MCP context bloat:** 4–8 MCP servers dump 30k–140k tokens of `tools/list` JSON before the user's first prompt.
- **No unified local OS supervision:** Network proxies (Formal $35M Series A, LiteLLM) only see HTTP traffic — they cannot sandbox `~/.ssh`, throttle RAM via PSI/cgroups, or drive non-JSON PTY CLIs like `freebuff`.

---

## 2. Engineering Reality Check: "Zero-Dashboard + Floating + ~0 MB Idle"

Full analysis: [failure_modes_and_architecture.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/failure_modes_and_architecture.md).

1. **A permanently visible floating avatar cannot be literally 0 MB.** Raw `ARGB8888` double-buffered pixel memory for 10× `96×96` avatars is ~0.72 MB (1×) to ~2.9 MB (2× HiDPI), plus runtime RSS (~5–15 MB pure Rust `sctk`, ~15–35 MB GTK4-layer-shell, ~10–25 MB incremental inside an already-running Quickshell).
2. **How to achieve TRUE ~0 MB idle (and beat Clippy 2.0 fatigue):**
   - **`systemd --user` socket activation** for `omarchy-botd` (`LISTEN_FDS` FD 3 handoff): **0 MB RAM when idle**, ~2–5 ms Rust cold start on wake.
   - **Fix a critical bug in [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md):** Do **not** let `BotClient.qml` hold a persistent socket open at login, or `omarchy-botd` will never idle out. Connect lazily on hotkey/event.
   - **Activity-Materialized Floating Avatars:** Default to a zero-occlusion status pill + hotkey command bar. Floating avatars **materialize only when an agent is actively working or blocked on a 1-click HITL approval** (with opt-in always-on floating mode). This gives ~0 MB idle *and* eliminates Clippy fatigue.
   - **Prompt-cache-aligned hibernation:** Set idle reaper timeout to 5–10 min (matching LLM prompt cache TTL) and pre-warm on hotkey press while the user types.
   - **Heavy workers in transient cgroups (`systemd-run --user --scope`):** MCP servers, Lightpanda, and the VA-API Video Studio spawn on demand and die cleanly on exit (zero zombie Chrome/MCP trees).
3. **Avoid the Linux-Only TAM Trap:** GNOME/Mutter refuses `zwlr_layer_shell_v1`, and Omarchy/Hyprland is <0.2% desktop share. Keep `omarchy-botd`'s Unix socket NDJSON protocol **compositor-agnostic** so Quickshell is Adapter #1, with Linux/macOS/Windows UI adapters cleanly pluggable.

---

## 3. The Best YC-Fundable USP (Ranked After Partner Stress-Testing)

Full 7-angle stress test: [yc_usp_brainstorm.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/yc_usp_brainstorm.md).

### 🏆 #1 Recommended YC USP (9.2 / 10): **Universal Local Agent Hypervisor + Open-Core Endpoint Governance**
* **1-Sentence Pitch:** *"`systemd` + Tailscale for local AI agents — one 20 MB zero-idle Rust runtime that sandboxes, budgets, and supervises any CLI or desktop agent (including non-JSON PTY tools like `freebuff`), with ambient floating approvals and built-in power skills."*
* **Why YC Funds This:**
  - Direct hit on YC Summer 2026 RFS: **"Software for Agents"** (permissions, rate limiting, execution tracking).
  - Infrastructure picks-and-shovels (like Browserbase at $300M valuation / Formal at $35M Series A) — avoids the general-desktop-assistant tarpit (Pig.dev W25).
  - **Differentiation vs. everyone:** ZeroClaw/NanoClaw force you to *replace* your agent; Formal/LiteLLM only see *HTTP proxies*; Agent of Empires/Claude Squad are *tmux coding launchers*. You wrap **any** local agent (Claude Code, Codex, `freebuff` via PTY, MCPs, browser, video) with kernel sandboxing (`bwrap`/Landlock/cgroups), hard budgets, trajectory loop-breaking, and 1-click git-worktree rollback.
  - **How your core strengths fit:** Zero-dashboard floating avatars = signature ambient HITL approval HUD; **Autonomous VA-API Video Studio + Official-API Publisher** = flagship first-party sandboxed skills that create massive viral demos.
  - **Business model:** Open-source core (bottom-up dev adoption) → paid Team/Enterprise Control Plane ($15–$30/seat/mo for fleet policy, secret redaction, audit logs, kill switches).
  - **Cross-platform path:** Launch Linux-first to prove 10× lighter footprint; 90-day macOS port (`launchd` + Seatbelt + SwiftUI HUD).

### 🥈 #2 Runner-Up / Pivot Trigger (8.7 / 10): **Automated PR-to-Video & Visual QA Pipeline**
* **1-Sentence Pitch:** *"GitHub Actions for product demos — an agent that drives your app on every PR, records a locally hardware-accelerated zoomed & captioned launch video in <1 GB RAM, and drafts official-API launch posts."*
* **Why It's Strong:** Zero direct competitor (Screen Studio / Clueso / Trupeer still require manual clicking), **turns Linux-native architecture into a superpower** (runs inside Linux CI runners while serving macOS/Windows teams via PR comments), and bypasses the 99.9% reliability trap because humans review demos before posting.

### ❌ What NOT to Pitch Standalone to YC
* **"Floating desktop assistant / avatars" (4.5/10):** Direct hit on YC's #1 AI tarpit ("Clippy / general desktop assistant") and fights Apple/Microsoft on 3 compositors. *Keep as signature UX, not the headline.*
* **"Cheaper Buffer / browser-automated social poster":** Publer is $4–5/mo, and X/LinkedIn prohibit browser automation. *Always use official APIs + human draft approval.*
* **"Replace 5 SaaS tabs" (4.0/10):** Triggers YC's "Swiss Army knife" rejection.
* **"Emerging-market 4–8 GB laptop workstation" (5.0/10):** Amazing GitHub-star & distribution engine, weak standalone willingness-to-pay (and requires Windows).

---

## 4. 2-Week Pre-Development Validation Roadmap (Before Full Build)

**Week 1 — Proof & Viral Artifacts:**
1. **Reproducible Benchmark:** Measure real idle + 5-agent RAM/PSI on your 7.2 GiB Ryzen machine vs. OpenClaw, ZeroClaw, and Postiz/browser-use. Publish the scripts and raw numbers.
2. **Minimal 1-Binary Vertical Slice:**
   - PTY driver (`portable-pty` + `vt100`) supervising `freebuff` (already installed at `/home/abullah/.config/nvm/versions/node/v24.22.1/bin/freebuff`) + Claude Code.
   - `bwrap` sandbox blocking `~/.ssh` + hard token/loop breaker + `systemd --user` socket activation proving 0 MB idle.
   - Minimal activity-materialized floating badge for 1-click HITL approval.
   - Sequential VA-API video recording + `whisper.cpp` caption pipeline staying <1 GB peak RAM.
3. **Two 60-Second 1-Take Demos + Split Landing Pages:**
   - `/runtime` (Hypervisor demo: 5 agents including `freebuff` in <60 MB daemon RAM; prompt-injection `cat ~/.ssh` blocked + floating red badge + 1-click rollback).
   - `/demo-studio` (1-prompt local app drive → zoomed/captioned 1080p60 launch video + official-API X/LinkedIn draft card).

**Week 2 — Distribution & Kill Numbers:**
- Launch benchmark + demos on Show HN, `r/openclaw`, `r/omarchy`, `r/LocalLLaMA`, and X `#buildinpublic`.
- Concierge-onboard 5–10 developers/founders.
- **14-Day Go/Pivot Kill Numbers:** ≥250 GitHub stars, ≥150 waitlist signups, ≥15 active installs, ≥3 paid pilot/LOI commitments. Let the higher-converting landing page (`/runtime` vs `/demo-studio`) lock your lead YC application headline.

---

## 5. Index of Research Reports
- [competitors_full_landscape.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/competitors_full_landscape.md) — 6-category direct & indirect competitor map + failure modes
- [failure_modes_and_architecture.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/failure_modes_and_architecture.md) — Daily-use failure modes + zero-idle floating architecture reality check
- [yc_usp_brainstorm.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/yc_usp_brainstorm.md) — 7 YC angles stress-tested, ranked, + 2-week validation plan
- [verification.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/verification.md) — Fact-check of 15 core claims
- [market.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/market.md) · [yc_funding.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/yc_funding.md) · [competition_whitespace.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/competition_whitespace.md) · [demand_wedge.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/demand_wedge.md)
