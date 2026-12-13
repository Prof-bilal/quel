# Competitor Feature Parity & Ultra-Light Workflow Engine (`workflow.rs`)

**Status:** Engineering Specification v1.0  
**Scope:** Full feature inspection of 8 major competitors (**n8n**, **Higgsfield AI**, **OpenClaw**, **Anthropic Computer Use / OpenAI Operator (CUA)**, **Postiz / Buffer**, **Raycast**, **Screen Studio**, **Claude Squad**), a complete **Feature Parity + Exclusive Innovations Matrix**, and the architecture of `omarchy_bot`'s **n8n-inspired ultra-light workflow engine (`daemon/src/workflow.rs`)**.  
**Related Docs:** [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) · [PRD.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PRD.md) · [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md)

> **Verification Policy:** Local `omarchy_bot` memory/latency figures come directly from [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md) (measured on AMD Ryzen 5 7430U, 7.2 GiB RAM, `Linux 7.2.15-4-omarchy`). Competitor features are sourced from official documentation and web research conducted in this audit. Any competitor metric not directly measured on this host (such as third-party idle RAM or unpublished internal limits) is explicitly tagged **`[Unverified / Estimated]`** or **`[Self-Reported]`**.

---

## 1. Competitor Feature Audits

### 1.1 n8n (Workflow Automation & AI Agent Platform)
n8n is a source-available visual workflow automation platform built on Node.js (typically deployed with PostgreSQL/SQLite and optional Redis queue workers) [n8n Docs].
- **Trigger Nodes:** Entry-point nodes marked with a bolt icon — Webhook (GET/POST HTTP listener), Schedule (Cron), Manual Trigger, App-specific event triggers (email, Slack, GitHub), **Execute Workflow Trigger** (*"When Executed by Another Workflow"* for callable sub-workflows), and **Error Trigger** [n8n Docs].
- **Action / App Nodes:** Hundreds of third-party SaaS integrations (Slack, Jira, Google Sheets, GitHub, Postgres, etc.) performing read/write actions [n8n Docs].
- **Core Flow & Logic Nodes:**
  - `IF` and `Switch` (boolean and multi-way conditional routing)
  - `Filter` (pass/drop items by predicate)
  - `Merge` (append, combine by index/key, or wait for multiple branches)
  - `Loop Over Items` (`SplitInBatches` — chunk large arrays to avoid timeouts/rate limits)
  - `Set` (*Edit Fields* — add/modify/strip item properties)
  - `Wait` (pause execution for a duration, until a timestamp, or until a resume webhook)
  - `Code` (inline JavaScript or Python execution)
  - `HTTP Request` (universal REST adapter for any API)
  - `Webhook` + `Respond to Webhook` (synchronous HTTP request/response endpoints)
  - `Execute Command` (host shell execution; restricted/disabled in cloud) [n8n Docs].
- **AI Agent / Cluster Nodes (LangChain-based):** Root `AI Agent` node wired to companion sub-nodes: **Chat Models** (OpenAI, Anthropic, Gemini, Ollama), **Memory** (Window Buffer / Simple Memory), and **Tools** (custom scripts, SQL, HTTP, or **Call n8n Workflow Tool** to invoke sub-workflows) [n8n Docs].
- **Sub-Workflows:** Modular reusable flows invoked via `Execute Sub-workflow` or `Call n8n Workflow Tool`, requiring explicit input schemas on the `Execute Workflow Trigger` [n8n Docs].
- **Error Workflows:** Dedicated workflow starting with an `Error Trigger` that receives failed node names, error payloads, and execution IDs. *(Note: AI Agent tool errors often return into the LLM loop rather than hard-failing the workflow unless explicitly validated [n8n Community/Docs].)*
- **Credentials Vault:** Encrypted at rest in n8n's database using a unique instance encryption key, scoped strictly to compatible node types [n8n Docs].
- **Footprint & Limitations:** Always-on Node.js server + web UI + database (**~300 MB–1.5 GB+ idle RAM** `[Unverified / Estimated]` depending on Postgres/Redis/queue mode; bare Node.js alone measured **47.48 MB PSS** on our host). No native desktop/Wayland control, no non-JSON PTY/TUI agent driving, and no local hardware-accelerated screen-recording pipeline.

### 1.2 Higgsfield AI (Director-Focused AI Video & Image Studio)
Higgsfield AI is a cloud-hosted, credit-based generative video/image platform and multi-model aggregator (integrating Sora, Veo, Kling, Seedance, WAN, Flux alongside proprietary models) [Higgsfield AI; ArtificialStudio].
- **Cinema Studio & DoP (Director of Photography) Camera Controls:** Physics-aware camera engine mimicking real camera bodies, lenses, and focal lengths; dozens of cinematic presets including crash zooms, crane shots, FPV drone moves, Snorricams, whip pans, tilts, dolly shots, and bullet time; genre/lighting/color-grading presets (Action, Horror, Comedy, Western, Suspense) [Higgsfield AI; XVoxLabs].
- **Character Consistency (`Soul` / `Soul 2.0` / Soul ID):** Hyper-realistic fashion/human model preserving character identity (face, wardrobe) across multiple cuts, paired with actor direction (expressions, emotions, gestures) [Higgsfield AI].
- **Image-to-Video & Motion Control (`Genjutsu`):** Animates static photos/product shots with camera moves; separates camera motion from subject motion or transfers choreography/timing from a reference video onto a new character [Higgsfield AI; Pict.ai].
- **Lip-Sync (`Speak` / `Intone`):** Maps uploaded or generated voice audio onto portraits/characters with synchronized lip motion and facial expressions [Higgsfield AI].
- **Canvas, VFX & Storyboarding:** Multi-shot grid storyboarding (`2×2`, `3×3`, `4×4`), connected timelines (1–12s per shot), Start & End Frame transition controls, and stylized VFX presets [Higgsfield AI].
- **Pricing & Constraints:** Credit-based cloud subscriptions (`Free` $0 trial, `Starter` ~$19/mo for 270 credits, `Plus` ~$59/mo for 1,200 credits, `Ultra` ~$129+/mo, `Team` ~$79/seat, `Scale` ~$215/seat; credits generally do not roll over) [Higgsfield AI; ArtificialStudio]. Purely cloud SaaS — cannot record your real desktop/app demos, cannot run offline, and requires recurring monthly credits.

### 1.3 OpenClaw (Local-First Personal AI Agent Framework)
OpenClaw is an open-source, local-first personal AI assistant bridging messaging channels to local shell/file/browser tools [OpenClaw Docs; Milvus; Dev.to].
- **Architecture:** Persistent local gateway daemon connecting WhatsApp, Telegram, Slack, Discord, Signal, and iMessage to LLMs (Claude, GPT, Gemini, Ollama) [OpenClaw Docs; Medium].
- **Markdown-as-Config:** Declarative workspace files — `SOUL.md` (identity/role), `AGENTS.md` (boot sequence), `USER.md` (operator context), `TOOLS.md` (model/tool permissions) [Dev.to].
- **3-Tier Transparent Memory:** Daily logs (`memory/YYYY-MM-DD.md`), curated long-term vault (`MEMORY.md`), and semantic/hybrid vector search (SQLite/LanceDB), plus off-path background "dreaming" and memory flushing [OpenClaw Docs; LearnOpenClaw].
- **Proactive Automation & Skills:** Portable modular skills, heartbeat/cron schedulers, and standing intents [OpenClaw Docs; Milvus].
- **Footprint & Risks:** Always-on Node.js gateway (**400 MB–1+ GB RAM**, with reported 500–750 MB/day V8 memory leaks and continuous heartbeat token burn `[Unverified / Reported in PRD]`), historical exposed-port risks (`CVE-2026-25253`) and unsigned skill supply-chain incidents (*ClawHavoc*). No zero-idle hibernation, no native Wayland floating HUD, and no `bwrap`/cgroup isolation by default.

### 1.4 Anthropic Computer Use & OpenAI Operator (CUA)
Vision-driven GUI automation frameworks operating on a continuous `screenshot → multimodal reason → mouse/keyboard action → verify` loop [Anthropic; OpenAI; MavikLabs].
- **Anthropic Computer Use:** OS/desktop-centric toolset (`screenshot`, `left_click`, `right_click`, `double_click`, `type`, `keyboard_shortcuts`) with multi-step batching inside Docker/VMs via Python/TypeScript SDKs (API, Bedrock, Vertex) [Anthropic Docs].
- **OpenAI Operator / CUA:** Browser-first Computer-Using Agent optimized for multi-step web workflows, exposed via ChatGPT Pro and developer CUA API, with built-in prompt-injection moderation and HITL confirmation for sensitive steps [OpenAI; WorkOS].
- **Limitations:** Heavy vision-token tax (1,500–4,800 tokens/frame, 40×–45× higher than semantic APIs), slow round-trip latency, full Docker/VM overhead (2–4+ GB RAM `[Unverified / Estimated]`), and accuracy degradation on long-horizon desktop tasks (20.6%–31.4% on OSWorld 2.0 `[Cited in PRD]`).

### 1.5 Postiz & Buffer (Social Media Scheduling & Publishing)
- **Postiz (Open-Source AGPL-3.0):** Self-hosted or cloud alternative to Buffer supporting 20+ networks (X, LinkedIn, Instagram, TikTok, YouTube, Bluesky, Mastodon, Threads, Reddit, Pinterest, etc.), drag-and-drop visual calendar, AI copywriter (OpenAI/Claude), Canva-like embedded media editor, team RBAC, cross-platform analytics, public REST API, MCP support, and native n8n/Zapier/Make nodes [Postiz; GitHub `gitroomhq/postiz-app`].
- **Buffer (Commercial SaaS):** Per-channel monthly pricing; cloud-hosted tokens, queues, and analytics [Leinss.xyz].
- **Footprint & Limitations:** Self-hosted Postiz requires Docker Compose + PostgreSQL + Temporal/workers (**4–8 GB idle RAM** across 6–9 containers `[Cited in PRD]`). Neither tool records/edits your local product demos natively on Linux.

### 1.6 Raycast (Keyboard-First Launcher & Command Center)
Extensible productivity launcher for **macOS and Windows** (no native Linux version) [Raycast].
- **Core Features:** Instant app/file search, **Clipboard History** (text/links/images/colors with pinning & plain-text paste), **Snippets** (keyword expansion + dynamic placeholders), **Window Management** (keyboard tiling/snapping), **Script Commands** (Bash/Python/Node scripts with native UI output), **Extensions Store** (GitHub, Linear, Jira, Slack, Notion, Spotify), **Raycast AI** (multi-model, Screen Awareness, Dictate to AI, browser integration), **Raycast MCP** (letting external agents control Raycast), and **Focus/Notes/Pomodoro** [Raycast; DevelopersDigest; 9to5Mac].
- **Limitations:** Closed-source core, macOS/Windows only, no Linux/Wayland support, no autonomous multi-agent workflow DAGs, and no kernel-enforced `bwrap`/cgroup sandboxing.

### 1.7 Screen Studio (Automated Product Demo Recorder)
Premium **macOS-only** screen recorder and automated video editor for software demos [Screen Studio].
- **Core Features:** Click-triggered **Auto-Zoom** with smart framing (avoids covering cursor with webcam), **Cursor Smoothing** & click ripples/shortcut overlays, adjustable **Motion Blur** (independently tunable for cursor, zoom, pan), **Dynamic Webcam Layouts** (fullscreen, split, overlay, cutout) with local background removal, face tracking, and silence hiding, local **Auto-Captions**, channel-ready 4K/16:9/9:16/1:1 MP4 exports, plus Raycast extension and MCP AI-director integration [Screen Studio].
- **Limitations:** Strictly macOS-only, paid subscription/license, manual GUI workflow (not an autonomous Linux agent skill), and does not publish to social APIs natively.

### 1.8 Claude Squad (`cs`) (Multi-Agent Terminal Orchestrator)
Open-source `tmux`-based TUI orchestrator for running multiple CLI coding agents concurrently on macOS, Linux, and SSH [GitHub `smtg-ai/claude-squad`; Dev.to].
- **Core Features:** Isolates each CLI agent (Claude Code, Codex, Gemini CLI, Aider) in its own **Git worktree** and branch to prevent file conflicts; manages `tmux` sessions, diffs, and `--autoyes` auto-accept from one keyboard-driven TUI [Dev.to; OpenSourceAlternatives].
- **Limitations:** Coding-worktree TUI only — no `bwrap`/Landlock secret-hiding (`~/.ssh` remains exposed), no 3-tier token/quota budgets, no custom TOML profiles for ad-bearing/modal-heavy CLIs like `freebuff`, no floating desktop HITL approvals, no OS control, and no workflow DAGs.

---

## 2. Complete Feature Parity + Exclusive Innovations Matrix

| Capability / Dimension | n8n | Higgsfield AI | OpenClaw | Anthropic CU / OpenAI CUA | Postiz / Buffer | Raycast | Screen Studio | Claude Squad | `omarchy_bot` (Target) |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Idle RAM Footprint** | 300 MB–1.5 GB+ *(est.)* | Cloud SaaS | 400 MB–1+ GB *(leaks)* | 2–4+ GB VM *(est.)* | 4–8 GB Docker (Postiz) | 150–400 MB *(est.)* | 200–500 MB *(est.)* | 5–20 MB (`tmux`) | **0.00 MB PSS** (`systemd.socket` auto-hibernate; 10.16 ms wake) |
| **Active Orchestration RAM** | 500 MB–2+ GB *(est.)* | Cloud GPU | 500 MB–2 GB | 2–4+ GB | 4–8 GB | 200–600 MB | 1–3+ GB | 10–30 MB + CLIs | **< 10 MB `workflow.rs` + < 60 MB 10-bot daemon** (2.77 MB PoC) |
| **Linux / Wayland Native** | Web/Docker | Web only | CLI/Web | Docker/X11 | Web/Docker | **No** (macOS/Win) | **No** (macOS only) | Yes (`tmux`) | **Yes** (Hyprland/Quickshell Adapter #1 + compositor-agnostic UDS) |
| **Declarative DAG Workflows** | Yes (JSON/UI) | Storyboard only | Cron/Intents | No | No (uses n8n) | Script chains | No | No | **Yes (`workflow.rs` TOML/DAG + lazy inspector)** |
| **Flow Control (IF/Switch/Merge/Loop/Wait)** | **Full** | No | Basic | No | No | No | No | No | **Full parity + Hibernatable 0 MB `wait` nodes** |
| **Error Workflows & Sub-Workflows** | **Full** | No | Basic | No | No | No | No | No | **Full parity + Dead-Letter SQLite + Recursion Guard** |
| **Credentials Vault** | Encrypted DB | Cloud | `.env`/files | Env vars | Postgres/Cloud | Keychain | N/A | Host env | **OS Keyring (`secret-service`) / `age` vault, node-scoped, scrubbed** |
| **AI Agent + Memory + MCP** | LangChain + Tools | No | 3-tier MD + Vec | CUA loop | AI Copy + MCP | AI + MCP | MCP director | No | **SQLite WAL + FTS5 + `sqlite-vec` + Lazy MCP Router + 3-Tier Budgets** |
| **Markdown Identity & Readable Memory** | No | No | **Yes (`SOUL.md`)** | No | No | Notes | No | No | **Yes** (TOML/MD bot export + inspectable SQLite/MD memory) |
| **Multi-Agent Git Worktrees** | No | No | No | No | No | No | No | **Yes (`tmux`)** | **Yes** (`sandbox.rs` Git worktrees + 1-click rollback + `trash-cli`) |
| **Non-JSON PTY/TUI Driving (`freebuff`, etc.)** | No | No | No | Vision only | No | Launcher only | No | Basic `tmux` | **Exclusive:** `portable-pty` + `vt100` + TOML profiles + ad-mask + quota scrape |
| **Desktop / OS Control** | `Execute Cmd` | No | Shell/Browser | **Pixel Vision** | No | Window mgmt | No | No | **4-Tier Semantic-First** (CLI/D-Bus → `.socket2` → AT-SPI2 → Cropped VLM) |
| **Screen-Studio Demo Recording** | No | No | No | No | No | Triggers SS | **Best-in-Class** | No | **Native Linux Parity (<1 GB peak):** `gpu-screen-recorder` VA-API + DRM zoom + `auto-editor` + `whisper.cpp` + Typst/FFmpeg |
| **Generative Cinema / Lip-Sync / VFX** | Via HTTP | **Best-in-Class** | No | No | AI Images | No | No | No | **Hybrid:** Local FFmpeg/Typst VFX + **BYOK Media Node** calling Higgsfield/Kling/Veo/Sora APIs |
| **Multi-Platform Social Scheduling** | Via Nodes | No | Messaging only | Browser (risky) | **20+ Networks** | No | No | No | **Official APIs** (X, Bluesky, Mastodon, LinkedIn, Threads) + `systemd.timer` jitter + HITL |
| **Keyboard Launcher / Hotkey Bar** | No | No | No | No | No | **Best-in-Class** | No | TUI | **Hotkey `ChatPopup.qml`** (`Loader` lazy-destroyed) + Script/Workflow triggers + Clipboard/Quick actions |
| **Ambient Floating HITL Approvals** | Web/Slack | No | Chat msg | Browser prompt | Web UI | No | No | TUI | **Exclusive:** Activity-materialized 96×96 click-through avatars + `ApprovalCard.qml` |
| **Kernel Sandboxing & Secret Hiding** | None (host) | Cloud | None (host) | Heavy VM | Docker | OS sandbox | N/A | None (`~/.ssh` exposed) | **Exclusive:** `bwrap` (0.40 MB PSS) + Landlock + cgroup v2 (`MemoryMax`, `CPUQuota`) + PSI Pause |
| **Cost / Licensing** | Source-avail / SaaS | $19–$215/mo | Open-source | API tokens | AGPL / SaaS | Freemium/Pro | Paid macOS | Open-source | **Local-first open-source core** (zero subscription tax; BYOK APIs) |

### 2.1 Exclusive `omarchy_bot` Innovations (No Competitor Combines These)
1. **True `0.00 MB PSS` Idle Footprint Across Workflows & Agents:** Even long-running `wait` nodes (e.g., *"wait 4 hours, then publish"*) serialize state to SQLite WAL, arm `systemd --user` timers, and exit the daemon to **0.00 MB RAM**, waking in **10.16 ms**.
2. **Universal Non-JSON PTY/TUI Hypervisor (`tty_driver.rs`):** Supervises interactive CLI agents (`freebuff`, Claude Code, Codex, Aider) in **< 3 MB PSS** using `vt100` screen parsing, ad-row masking, live quota scraping, and modal-conflict pausing (`ApprovalCard.qml`) — solving the exact blind spot of n8n, OpenClaw, and Claude Squad.
3. **4-Tier Semantic-First Wayland Control + Hidden Bot Workspace:** Completes ≥85% of desktop actions in 1–50 ms via D-Bus/Hyprland/AT-SPI2 without taking screenshots, eliminating the 40×–45× vision-token tax of Anthropic Computer Use / OpenAI CUA.
4. **Zero-Dashboard Activity-Materialized Floating HUD:** Zero Electron, zero permanent browser tab, zero Clippy fatigue — compact bar pill when idle, 96×96 click-through avatars materialized only during active work or HITL approvals.
5. **Sub-1 GB Autonomous Linux Video Studio:** Brings Screen Studio's click-zoom + silence-cut + local-caption magic natively to 4–8 GB Linux laptops via sequential VA-API (`h264_vaapi`) cgroup-capped stages.
6. **Deterministic Control-Plane Safety (`guards.rs`):** Hardware-aware **Linux PSI pause** (`memory PSI full avg10 > 5%`), 3-tier atomic SQLite budgets (tokens + platform rate buckets + concurrency semaphores), trajectory loop breakers, and `0.40 MB` `bwrap` sandboxes that unmount `~/.ssh`, `~/.aws`, `.env`, and browser cookies by default.

### 2.2 Honest Non-Goals & Smart Integration Boundaries
- **Cloud Generative Diffusion Models (Higgsfield AI / Sora / Veo / Kling):** An 8 GB RAM laptop cannot run 40 GB cinematic video diffusion weights locally. Rather than bloating `omarchy_bot`, the **`media.generate` workflow node** acts as a unified BYOK adapter to Higgsfield/Kling/Veo/Sora APIs (supporting storyboard JSON, camera presets, and character IDs), while local screen demos, zoom/pan, captions, and Typst overlays run 100% locally at zero credit cost.
- **400+ Legacy Enterprise SaaS Connectors (n8n):** Instead of shipping 400 bundled Node.js packages, `omarchy_bot` achieves practical parity via `http.request` + OAuth2 Credentials Vault + **Lazy MCP Servers** + **Signed Community Plugins** (`PLUGIN_MARKETPLACE.md`).

---

## 3. n8n-Inspired Ultra-Light Workflow Engine (`daemon/src/workflow.rs`)

`workflow.rs` brings n8n's proven DAG workflow ergonomics directly into `omarchy-botd` — executing declarative TOML graphs in **< 10 MB active Rust RAM** (and **0.00 MB idle**) instead of n8n's Node.js + PostgreSQL + Redis stack.

### 3.1 Engine Architecture

```mermaid
flowchart TD
    subgraph TRIGGERS["Zero-Idle Triggers (0.00 MB until fired)"]
        T1["systemd.timer (Cron / Jitter / Wait Resume)"]
        T2["inotify / Path Watcher"]
        T3["Hyprland .socket2 Push Events"]
        T4["UDS / Opt-in Localhost Webhook"]
        T5["Hotkey / Manual / Sub-Workflow / Error Trigger"]
    end

    subgraph ENGINE["daemon/src/workflow.rs (< 10 MB active inside omarchy-botd)"]
        PARSER["TOML DAG Loader & Cycle Validator"]
        SCHED["Tokio DAG Executor (Bounded Concurrency + PSI Gate)"]
        STATE["SQLite WAL Checkpointer (workflow_runs, node_states)"]
        VAULT["Scoped Credentials Vault (secret-service / age)"]
        ERR["Error & Retry Router (Backoff + Error Workflow)"]
    end

    subgraph NODES["First-Class Node Primitives"]
        N_FLOW["Flow: if / switch / merge / loop / filter / set / wait"]
        N_HTTP["Net: http.request / webhook.respond"]
        N_CODE["Code: bwrap + cgroup v2 (sh / py / js / wasm)"]
        N_AI["AI Agent: LLM + Blackboard Memory + Lazy MCP"]
        N_PTY["PTY-CLI: tty_driver (freebuff / Claude Code / Codex)"]
        N_MED["Media: Local VA-API Studio + BYOK Higgsfield/Veo"]
        N_SOC["Social: Official APIs + ApprovalCard HITL"]
    end

    subgraph UI["Optional Lazy Inspector (0.00 MB when closed)"]
        INS["Quickshell Loader DAG Viewer/Editor OR TUI Inspector"]
    end

    T1 & T2 & T3 & T4 & T5 -->|"Wakes omarchy-botd (10 ms)"| PARSER
    PARSER --> SCHED
    SCHED <--> STATE
    SCHED --> VAULT
    SCHED --> N_FLOW & N_HTTP & N_CODE & N_AI & N_PTY & N_MED & N_SOC
    N_FLOW & N_HTTP & N_CODE & N_AI & N_PTY & N_MED & N_SOC -.->|"Failure"| ERR
    ERR -.->|"Triggers"| T5
    INS <-->|"Lazy UDS NDJSON"| SCHED
```

### 3.2 Complete n8n-to-`omarchy_bot` Node Primitive Mapping

| Category | n8n Equivalent | `omarchy_bot` `workflow.rs` Node Type | Execution & Memory Advantage |
| :--- | :--- | :--- | :--- |
| **1. Triggers** | Webhook, Schedule, Manual, Execute Workflow, Error Trigger | `trigger.cron` (`systemd.timer`), `trigger.fs` (`inotify`), `trigger.hyprland` (`.socket2`), `trigger.webhook` (UDS or opt-in `127.0.0.1` listener), `trigger.manual`, `trigger.subworkflow`, `trigger.error` | `cron` & `fs` hold **0.00 MB** via `systemd` units; daemon wakes only when triggered. |
| **2. Flow Control** | IF, Switch, Merge, Loop Over Items (`SplitInBatches`), Filter, Set, Wait | `flow.if`, `flow.switch`, `flow.merge` (`append`/`combine`/`wait_all`), `flow.loop` (`batch_size`, `max_iters`), `flow.filter`, `flow.set` (JSONPath/template), `flow.wait` | Pure in-memory Rust (`serde_json::Value` + `Arc`). **`flow.wait` (> 60s)** checkpoints to SQLite, arms a `systemd-run --user --on-active=...` timer, and lets the daemon hibernate to **0.00 MB**. |
| **3. HTTP & Webhook** | HTTP Request, Respond to Webhook | `http.request` (GET/POST/PUT/PATCH/DELETE, retries, pagination), `http.respond` | Reuses `omarchy-botd`'s single shared `reqwest` HTTP/2 + TLS pool (~0 KB incremental). |
| **4. Code / Sandbox** | Code (JS/Python), Execute Command | `code.exec` (Bash, Python, Bun/Node, or Wasm) | Always wrapped in `systemd-run --user --scope` + `bwrap` (**0.40 MB PSS**), hiding `~/.ssh`, `~/.aws`, `.env`, and blocking network unless `capabilities = ["net.egress"]` is declared. |
| **5. AI Agent** | AI Agent + Chat Model + Memory + Tools | `agent.run` (binds `bot_id`, `model`, `fallback_model`, `memory_scope`, `mcp_tools`, `subworkflow_tools`, `max_tokens`) | Shares SQLite WAL + FTS5 + `sqlite-vec` blackboard; lazy-loads MCP schemas; guarded by `guards.rs` loop breaker & 3-tier atomic budgets. |
| **6. PTY-CLI** | *(Not available in n8n)* | `pty.run` (`profile = "freebuff" \| "claude-code" \| "codex"`, `worktree = true`, `prompt`, `verify_cmd`) | Drives non-JSON interactive TUI coding agents via `tty_driver.rs` (`portable-pty` + `vt100`) in isolated Git worktrees with HITL modal escalation. |
| **7. Media / Video** | *(External HTTP only)* | `media.record`, `media.edit` (VA-API auto-zoom/silence/whisper/Typst), `media.generate` (BYOK Higgsfield/Kling/Veo/Sora storyboard adapter) | Local demos run sequentially under **< 1.0 GB peak RAM** (`h264_vaapi`); generative B-roll/cinema shots invoke cloud APIs with zero local GPU bloat. |
| **8. Social Publish** | Community nodes (Postiz/X/LinkedIn) | `social.publish` (official X, Bluesky, Mastodon, LinkedIn, Threads APIs; `require_hitl = true`, `idempotency_key`, `jitter_sec`) | Native `ApprovalCard.qml` preview on floating avatar; atomic platform rate-bucket enforcement; zero 4–8 GB Docker stack. |
| **9. Error / Retry** | Node Retry + Error Workflow | Per-node `retry = { max = 3, backoff_ms = 1000, jitter = true }`, `on_error = "halt" \| "continue_error_port" \| "error_workflow"`, `error_workflow = "ops/alert.toml"` | Every failed node writes structured `error_payload` to SQLite `workflow_runs` and routes deterministically — including validating AI tool failures. |
| **10. Credentials Vault** | Encrypted DB Credentials | `vault://` references backed by OS keyring (`secret-service` / `libsecret`) or `age`-encrypted `~/.local/share/omarchy-bot/vault.age` (`0600`) | Node-type scoped (e.g., `vault://x_oauth2` only readable by `social.publish` or allowlisted `http.request` domains); values are injected at execution boundary and auto-redacted from logs, SQLite, and LLM prompts. |

### 3.3 Declarative TOML / DAG Schema Example

Workflows live as version-controllable plain-text files in `~/.config/omarchy-bot/workflows/*.toml` (importable/exportable as JSON for the optional visual inspector):

```toml
[workflow]
id = "ship-feature-demo"
name = "Autonomous Feature Demo -> Edit -> Social Publish"
version = 1
error_workflow = "ops/notify-failure.toml"
max_concurrency = 2           # Capped for 4-8 GB laptops
max_run_budget_usd = 0.25     # Hard cap via guards.rs

[trigger]
type = "trigger.manual"       # Also supports trigger.cron, trigger.fs, trigger.hyprland, trigger.webhook
hotkey = "Super+Shift+D"

# 1. Run coding agent in an isolated Git worktree to polish release notes & demo script
[[nodes]]
id = "prep_demo"
type = "pty.run"
profile = "freebuff"
worktree = true
prompt = "Inspect the last 5 commits and write a 30-second product demo checklist to /tmp/demo_plan.md."
retry = { max = 1, backoff_ms = 2000 }

# 2. Record workspace 2 with hardware VA-API + DRM cursor telemetry (<70 MB RAM)
[[nodes]]
id = "record_clip"
type = "media.record"
depends_on = ["prep_demo"]
workspace = 2
codec = "h264_vaapi"
capture_cursor_drm = true

# 3. Sequential Screen-Studio edit (<1 GB peak RAM): silence-cut -> whisper.cpp -> click-zoom -> Typst intro
[[nodes]]
id = "edit_video"
type = "media.edit"
depends_on = ["record_clip"]
input = "{{ nodes.record_clip.output.video_path }}"
events = "{{ nodes.record_clip.output.events_jsonl }}"
auto_zoom = "spring_click"
captions = "whisper-base-q5_0"
intro_title = "{{ inputs.release_title }}"

# 4. Branch: optionally generate a 4s cinema B-roll intro via BYOK Higgsfield/Veo API
[[nodes]]
id = "want_cinema_broll"
type = "flow.if"
depends_on = ["edit_video"]
condition = "inputs.include_cinema_broll == true"

[[nodes]]
id = "cinema_broll"
type = "media.generate"
depends_on = ["want_cinema_broll:true"]
provider = "higgsfield"
credential = "vault://higgsfield_api_key"
camera_preset = "dolly_in_slow"
prompt = "Minimalist dark-mode developer desk, soft studio rim lighting"
on_error = "continue_error_port"   # Fallback gracefully if cloud API fails

# 5. Merge branches & draft platform-tailored copy via AI Agent
[[nodes]]
id = "merge_media"
type = "flow.merge"
mode = "wait_any"
depends_on = ["want_cinema_broll:false", "cinema_broll"]

[[nodes]]
id = "draft_posts"
type = "agent.run"
depends_on = ["merge_media"]
bot_id = "copywriter"
model = "claude-3-5-haiku"
memory_scope = "brand_voice"
prompt = "Draft concise launch posts for X and Bluesky using {{ nodes.prep_demo.output.summary }}."

# 6. Hibernatable Wait: daemon exits to 0.00 MB RAM until optimal publish window
[[nodes]]
id = "wait_window"
type = "flow.wait"
depends_on = ["draft_posts"]
duration = "2h"
hibernate_daemon = true

# 7. Publish via Official APIs with mandatory floating ApprovalCard.qml HITL gate
[[nodes]]
id = "publish_social"
type = "social.publish"
depends_on = ["wait_window"]
platforms = ["x", "bluesky"]
credentials = ["vault://x_oauth2", "vault://bluesky_app_pw"]
require_hitl = true
jitter_sec = 300
idempotency_key = "{{ workflow.run_id }}-launch"
```

### 3.4 Rust Engine Internals (`daemon/src/workflow.rs`)
1. **Static Validation at Load Time:** Parses TOML into a strongly typed `WorkflowGraph`, performs Kahn's topological sort to reject cycles (except explicitly bounded `flow.loop` nodes with `max_iters`), verifies all `depends_on` ports (`node:true`, `node:false`, `node:error`, `node:case_N`), and validates that every `vault://` credential is permitted for its target node type.
2. **Crash-Resilient & Hibernation-Safe State Machine:** Each node transition (`PENDING → RUNNING → SUCCEEDED | FAILED | WAITING_HITL | SLEEPING`) is checkpointed to SQLite WAL (`workflow_runs` & `workflow_node_states` tables) via the single-writer actor (`blackboard.rs`). If `flow.wait` exceeds 60 seconds, `workflow.rs` persists the resume timestamp, schedules a transient `systemd-run --user --on-active=<sec> omarchy-bot-ctl resume <run_id>` timer, and releases its wake-lock so `omarchy-botd` drops to **0.00 MB PSS**.
3. **Sub-Workflow Execution:** `flow.subworkflow` invokes another `.toml` graph with an explicit JSON input schema and a hard recursion depth limit (`MAX_SUBWORKFLOW_DEPTH = 8`) plus circular-call detection (`A → B → A`).
4. **PSI & Cgroup Backpressure:** Before launching any heavy node (`code.exec`, `pty.run`, `media.edit`), `workflow.rs` checks `guards.rs` for Linux Memory PSI (`full avg10 < 5%`) and acquires the global heavy-tool semaphore (max 2–3 concurrent scopes).
5. **Secret Scrubbing Boundary:** `vault.rs` resolves `vault://` references strictly inside the node executor immediately before an HTTP call or sandboxed child launch, injects them via memory-only `Authorization` headers or `memfd`/env inside `bwrap`, and runs an Aho-Corasick redactor over all node stdout/stderr/outputs before writing to SQLite or passing to downstream `agent.run` nodes.

### 3.5 Optional Lazy-Loaded Node Inspector / Editor (Zero Idle Cost)
Users who love n8n's visual graph should be able to inspect live runs and edit wiring without paying an always-on Electron or browser-tab tax:
- **Default Mode (0 MB):** Workflows run headlessly; active node progress surfaces as micro-badges on the floating 96×96 avatar (`[3/7 edit_video]`) and HITL approvals pop up via `ApprovalCard.qml`.
- **On-Demand Visual DAG Inspector (`WorkflowInspector.qml`):** Wrapped in a Quickshell `Loader { active: inspectorOpen }` — completely unallocated until the user clicks *"Inspect Graph"* on an avatar or runs `omarchy-bot workflow edit <id>`.
  - Renders nodes as lightweight QML `Rectangle` cards connected by `Shape`/`ShapePath` Bézier edges, streaming live node states (`running`, `succeeded`, `error`, `waiting_hitl`) and JSON output previews over the existing UDS NDJSON socket.
  - Supports toggling nodes, editing parameters, re-running from a failed node (*n8n-style partial re-execution* using SQLite checkpoints), and saving straight back to `.toml`.
  - Destroys all QML surfaces and textures immediately on close, returning incremental UI RAM to **0 MB**.
- **Terminal Fallback (`omarchy-bot workflow top`):** For headless SSH or non-Quickshell Linux setups, a lightweight Rust TUI lists DAG runs, node timings, and checkpointed JSON outputs.

### 3.6 Resource Footprint Comparison: `workflow.rs` vs n8n

| Metric | Self-Hosted n8n (Node.js + Postgres + Redis) | `omarchy_bot` `workflow.rs` (Rust + SQLite WAL) |
| :--- | :--- | :--- |
| **Idle RAM (Waiting for Cron / Wait Node)** | ~300 MB–1.5 GB+ `[Unverified / Estimated]` | **0.00 MB PSS** (`systemd.socket` + `systemd.timer`) |
| **Active Engine Overhead (10-node DAG)** | ~400 MB–2.0 GB+ `[Unverified / Estimated]` | **< 10 MB PSS** inside `omarchy-botd` (PoC base: 0.47 MB PSS) |
| **Cold Start / Wake Latency** | 3–15 seconds (Node + DB boot) `[Estimated]` | **10.16 ms** (measured Rust UDS cold-wake) |
| **Code Execution Isolation** | Host process (unless separate runner container) | **0.40 MB PSS `bwrap` + cgroup v2** (hides `~/.ssh` & `.env`) |
| **Visual Editor Idle Tax** | Persistent web server + browser tab (260+ MB) | **0.00 MB** (lazy `Loader` QML inspector destroyed on close) |

---

## 4. Sources & Verification Ledger

### 4.1 Cited Web Sources
1. **n8n:** Official n8n Documentation (Node Categories, Trigger/Core/Cluster AI Nodes, Sub-workflows, Error Workflows, Credentials Encryption) — `n8n.io`, `github.com/n8n-io/n8n`.
2. **Higgsfield AI:** Official Higgsfield AI platform & documentation (Cinema Studio, DoP Camera Presets, Soul/Soul 2.0 Character Consistency, Speak/Intone Lip-Sync, Genjutsu Motion Transfer, Canvas/VFX, Credit Pricing) — `higgsfield.ai`, `artificialstudio.ai`, `pict.ai`, `xvoxlabs.com`.
3. **OpenClaw:** Official OpenClaw documentation & community architecture guides (Gateway Daemon, `SOUL.md`/`AGENTS.md`/`USER.md`/`TOOLS.md`, 3-Tier Memory & Background Dreaming, Heartbeat/Cron, Skills) — `openclaw.ai`, `learnopenclaw.ai`, `dev.to`, `milvus.io`.
4. **Anthropic Computer Use & OpenAI Operator (CUA):** Official documentation & developer guides (`computer_toolset`, perception-action loop, Docker/VM sandboxing, browser-first CUA API & guardrails) — `anthropic.com`, `claude.com`, `openai.com`, `workos.com`.
5. **Postiz & Buffer:** Official Postiz repository & docs (AGPL-3.0, 20+ networks, REST API, MCP, n8n nodes, Docker/Postgres stack, Buffer pricing comparison) — `github.com/gitroomhq/postiz-app`, `postiz.com`, `opensourcealternatives.to`.
6. **Raycast:** Official Raycast documentation (Clipboard History, Snippets, Window Management, Script Commands, Extensions Store, Raycast AI Screen Awareness, Raycast MCP, macOS/Windows availability) — `raycast.com`, `9to5mac.com`.
7. **Screen Studio:** Official Screen Studio documentation (Auto-Zoom, Cursor Smoothing, Motion Blur, Dynamic Webcam Layouts/Background Removal, Local Auto-Captions, Export Presets, Raycast & MCP integration) — `screen.studio`, `raycast.com`.
8. **Claude Squad:** Official GitHub repository & reviews (`tmux` TUI, Git worktree isolation, Claude Code/Codex/Gemini CLI/Aider support, `--autoyes`) — `github.com/smtg-ai/claude-squad`, `dev.to`, `opensourcealternatives.to`.

### 4.2 Unverified / Estimated Details Ledger
- **Competitor Idle/Active RAM Ranges** (n8n 300 MB–1.5 GB+, Raycast 150–400 MB, Screen Studio 200–500 MB, Anthropic/OpenAI VM 2–4+ GB): Estimated from architecture/community reports; not directly benchmarked on this Linux host (Raycast and Screen Studio do not run natively on Linux).
- **Higgsfield AI Exact Credit Burn Rates & Promotional Unlimited Windows:** Subject to frequent pricing/tier changes on `higgsfield.ai`; monthly figures (~$19 / ~$59 / ~$129 / ~$79 Team / ~$215 Scale) reflect published tier snapshots and may vary with annual billing discounts.
- **OpenClaw Memory Leak Figures (500–750 MB/day) & Postiz Docker Footprint (4–8 GB):** Inherited from prior project research ([PRD.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PRD.md)); not independently re-profiled in this run.
- **Verified Local Measurements:** `omarchy_botd_poc` idle **0.00 MB PSS** / awake **0.47 MB PSS** (10.16 ms wake), `bwrap` **0.40 MB PSS**, `tmux` **1.90 MB PSS**, bare Node.js **47.48 MB PSS**, `freebuff` direct **154.18 MB PSS** vs npm **213.03 MB PSS**, headless Chromium 1 blank tab **261.89 MB PSS** — all directly measured in [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md).
