# Implementation Plan: `omarchy_bot`
### *Universal Zero-Idle Local Agent Hypervisor — Activity-Materialized Floating Avatars, Non-JSON PTY Driving (`freebuff`), 4-Tier Wayland PC Control, Autonomous VA-API Video Studio & Official-API Publishing*

**YC Positioning:** *"`systemd` + Tailscale for local AI agents"* — one ultra-light, zero-idle Rust runtime that sandboxes (`bwrap`/Landlock + cgroups v2), budgets, and supervises **any** local CLI or desktop agent (including non-JSON TUI tools like `freebuff`), with ambient floating HITL approvals and built-in flagship skills (Autonomous Video Studio + Official-API Social Publisher). See [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md).  
**Target Hardware Baseline:** 4–8 GB RAM Linux PCs (verified on AMD Ryzen 5 7430U, Vega 7 / VCN 2.2, 7.2 GiB usable RAM, Omarchy / Hyprland / Quickshell, Linux `7.2.15-4-omarchy`).  
**Verified Local PoC Footprint ([BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md)):**
- **Idle (hibernated via socket activation):** **0.00 MB PSS** (cold-wake to NDJSON `pong` in **10.16 ms**).
- **Awake Rust PoC (10 bot actors + UDS) + `bwrap` + `tmux`:** **2.77 MB PSS combined** (vs **47.48 MB** bare Node.js, **213.03 MB** npm `freebuff`, **261.89 MB** 1 blank Chromium tab).
- **Full-System Active Target (10 active bots + SQLite + UI + Lightpanda):** **~90–235 MB RAM** *(plan target; vs 3.3–7.6+ GB for OpenClaw / Postiz / Electron / Docker-per-bot competitors)*.  
**Core Design Law:** Zero Electron, zero web dashboard, zero idle daemon RAM, zero ambient root, zero screenshot-history bloat.

---

## 1. Architecture Overview

```mermaid
flowchart TD
    subgraph UI["Compositor-Agnostic UI Adapters (Adapter #1: Omarchy Quickshell Plugin)"]
        PILL["Zero-Occlusion Bar Pill + Global Hotkey<br/>Lazy socket connect (never blocks 0 MB idle)"]
        AV["Activity-Materialized Floating 96×96 Avatars (opt-in always-on)<br/>zwlr_layer_shell_v1 • click-through Region mask • HITL ApprovalCard"]
        CB["Lazy Loader Chat Bar (destroyed when closed)<br/>WlrKeyboardFocus.OnDemand + HyprlandFocusGrab"]
    end

    subgraph CORE["omarchy-botd (1 Rust/Tokio Daemon • 0 MB idle via systemd.socket • ~15–30 MB active)"]
        SUP["Supervisor / Router + Specialist Bot Actors (500 B–2 KB each)"]
        BB["Single-Writer Blackboard: SQLite WAL + FTS5 + sqlite-vec (~15–30 MB)"]
        SHIELD["Deterministic Control Plane (guards.rs)<br/>Loop Breaker • 3-Tier Atomic Budgets • TTL File Leases • PSI Pause"]
        PTY["Universal PTY Driver (tty_driver.rs)<br/>portable-pty + vt100 + tmux watch • TOML profiles (freebuff, Claude Code, Codex)"]
        MCP["Shared MCP Router (Streamable HTTP + PR_SET_PDEATHSIG stdio + 5–10m reaper)"]
    end

    subgraph SKILLS["OS-Native Actuators & Flagship Skills (Transient cgroup v2 + bwrap scopes)"]
        CTL["4-Tier Wayland PC Control<br/>CLI/D-Bus → .socket2.sock → AT-SPI2 → Cropped grim+VLM"]
        VID["Autonomous Pro Video Studio (~65 MB rec / <1 GB peak sequential export)<br/>gpu-screen-recorder (h264_vaapi) → DRM cursor zoom → auto-editor → whisper.cpp → Typst+FFmpeg"]
        SOC["Official-API Social Publisher (X, Bluesky, Mastodon, LinkedIn, Threads)<br/>systemd.timer jitter + HITL ApprovalCard + opt-in dedicated-profile browser fallback"]
        WEB["Old-PC Web Engine<br/>Lightpanda (~123 MB / 25 tabs) for Bots + Tiered Browser Handoff for Humans"]
    end

    PILL & AV & CB <-->|"1× Compositor-Agnostic Unix Socket (/run/user/$UID/omarchy-bot.sock, NDJSON, lazy)"| CORE
    CORE --> CTL & VID & SOC & WEB
```

---

## 2. Target Repository Layout

```text
omarchy_bot/
├── Cargo.toml
├── daemon/                          # omarchy-botd (Rust + tokio, systemd socket-activated)
│   ├── src/
│   │   ├── main.rs                  # LISTEN_FDS (FD 3) UDS server (0600), idle auto-hibernate, PSI monitor
│   │   ├── actor.rs                 # Bot actor state machine (idle/thinking/tool/waiting/blocked)
│   │   ├── router.rs                # Supervisor/router + A2A handoff protocol
│   │   ├── blackboard.rs            # Single-writer actor over SQLite WAL + FTS5 + sqlite-vec
│   │   ├── guards.rs                # Loop breaker, 3-tier atomic budgets, rate buckets, TTL file leases
│   │   ├── llm.rs                   # Shared HTTP/2 + TLS streaming pool + cheap-model fallback
│   │   ├── tty_driver.rs            # portable-pty + vt100 screen parser + tmux attach + profile runner
│   │   ├── mcp_router.rs            # Shared MCP multiplexer + PR_SET_PDEATHSIG + 5–10m idle reaper
│   │   └── sandbox.rs               # systemd-run --user --scope + bwrap (0.40 MB PSS) + Git worktree undo
│   └── migrations/001_init.sql      # bots, tasks, messages, facts, leases, posts, budget_counters
├── profiles/                        # ~/.config/omarchy-bot/tty-profiles/*.toml
│   └── freebuff.toml                # Direct native binary, ad-row mask, modal WAITING regex, max_concurrency=1
├── shell-plugin/                    # UI Adapter #1: Omarchy Quickshell plugin (zero extra process)
│   ├── manifest.json
│   ├── StatusPill.qml               # Zero-occlusion bar pill (default idle UI)
│   ├── OmarchyBotOverlay.qml        # Activity-materialized 96×96 avatar PanelWindows + Region mask
│   ├── ChatPopup.qml                # Lazy Loader chat bar + HyprlandFocusGrab
│   ├── ApprovalCard.qml             # Inline HITL confirmation overlay on avatar
│   └── BotClient.qml                # Lazy Quickshell.Io Socket + SplitParser NDJSON (no persistent idle hold)
├── actuators/
│   ├── wayland-control/             # 4-tier PC control (hyprctl .socket2, AT-SPI2, wlrctl/wtype, grim)
│   ├── video-studio/                # Autonomous Screen-Studio pipeline (gpu-screen-recorder -> FFmpeg)
│   ├── social/                      # Official-API adapters (X, Bluesky, Mastodon, LinkedIn, Threads) + queue
│   └── web-lightpanda/              # Lightpanda CDP driver + Old-PC human browser router
└── systemd/
    ├── omarchy-botd.socket          # Holds /run/user/$UID/omarchy-bot.sock at 0.00 MB idle
    ├── omarchy-botd.service         # Socket-activated user service (MemoryMax=256M, Nice=5)
    └── omarchy-bot-sched.timer      # Jittered scheduler (OnCalendar + RandomizedDelaySec + Persistent=true)
```

---

## 3. Phased Implementation Plan

### Phase 1: Zero-Idle Single-Daemon Hypervisor (`omarchy-botd`) — *Kill Multi-Bot Hangs & Idle Bloat*
**Goal:** **0.00 MB RAM when idle**; run 10–50 concurrent bots in **< 60 MB** active daemon + DB RAM without ever hanging an 8 GB PC.

1. **Zero-Idle Socket Activation & Compositor-Agnostic IPC (`daemon/src/main.rs`):**
   - Bind strictly via **`systemd --user` socket activation** (`omarchy-botd.socket` passing `LISTEN_FDS` FD 3 on `/run/user/$UID/omarchy-bot.sock`, `chmod 0600`, never `0.0.0.0`).
   - **Auto-hibernate on idle:** When no active tasks, approvals, or open streams remain for **5–10 minutes** (aligned with LLM prompt-cache TTL to avoid cache thrashing), exit cleanly to **0.00 MB RAM**. Cold wake on next hotkey/timer event takes ~2–10 ms (verified: **10.16 ms** wake-to-`pong` in our Rust PoC).
   - Freeze a **compositor-agnostic NDJSON protocol** (`avatar_state`, `chat_delta`, `approval_request`, `bot_metrics`, `tty_waiting`) so Quickshell is Adapter #1, while GNOME/KWin/macOS (`launchd` + Seatbelt + SwiftUI)/Windows adapters can plug into the exact same daemon later.
2. **Actor Model & Shared HTTP/2 Pool (`actor.rs`, `llm.rs`):**
   - Represent each bot as a `tokio` task + config row (system prompt, avatar icon, allowed capabilities, token budget).
   - Model-agnostic provider adapter (Anthropic, OpenAI, Gemini, Grok, DeepSeek, local Ollama/llama.cpp) sharing **one** `reqwest` HTTP/2 client pool, with automatic **cheap-model fallback** when a bot hits its soft budget warning or provider 429.
3. **Single-Writer Blackboard (`blackboard.rs`):**
   - SQLite in `WAL` mode + `FTS5` + `sqlite-vec` (~200 KB extension).
   - Route **all writes** through one dedicated writer task over `tokio::sync::mpsc` to eliminate `SQLITE_BUSY` lock storms.
   - Use Optimistic Concurrency Control (`UPDATE tasks SET ... version = version + 1 WHERE id = ? AND version = ?`) and capped context windows (preventing OpenClaw's unbounded `sessions.json` leak).
4. **Shared MCP Router & Cgroup Tool Queue (`mcp_router.rs`, `sandbox.rs`):**
   - Prefer Streamable HTTP MCPs; multiplex stateless `stdio` MCPs with `PR_SET_PDEATHSIG` + 5–10 min idle reaper (preventing orphaned MCP/Chrome zombie trees).
   - Lazy-load MCP tool schemas per task instead of dumping 30k–140k tokens of `tools/list` JSON into every prompt.
   - Gate all heavy local tools behind a `tokio::sync::Semaphore` (**max 2–3 concurrent**) inside transient cgroup scopes:
     ```bash
     systemd-run --user --scope --quiet \
       -p MemoryHigh=384M -p MemoryMax=512M -p MemorySwapMax=0 \
       -p TasksMax=64 -p CPUQuota=150% -- bwrap \
       --ro-bind / / --tmpfs /home --proc /proc --dev /dev --unshare-net --die-with-parent ...
     ```
     *(Verified on this host: `bwrap` adds only **0.40 MB PSS** and completely hides `~/.ssh`.)*
5. **Deterministic Control-Plane Guards & 3-Tier Usage Limits (`guards.rs`):**
   - **Trajectory Loop Breaker:** Hash `(bot_id, tool, args_hash, error_code)`; pause bot + materialize red avatar badge after 3 repeats or circular `A → B → A` delegation.
   - **3-Tier Atomic SQLite Budgets:**
     1. *LLM Token Caps:* Daily & monthly per-bot caps with 80% soft warning (optional cheap-model fallback) and 100% hard stop.
     2. *Platform Action Rate Buckets:* Token bucket per social/external platform (e.g., max 3–10 posts/day, min 20–90 min spacing; replies/DMs/likes disabled by default).
     3. *Resource & Concurrency Semaphores:* Max 1 browser at a time, per-tool concurrency caps (e.g., `max_concurrency = 1` for free-tier `freebuff`), plus **Linux PSI pause** (`memory PSI full avg10 > 5%`).
   - **TTL Resource Leases & Screenshot Ring-Buffer:** Exclusive write leases on file paths / git repos; drop raw Base64 PNG frames immediately after step verification.

**Kill Numbers (Phase 1):**
- Idle daemon RAM: **0.00 MB PSS** (hibernated) with **< 15 ms** cold-wake to first NDJSON response.
- 10 active bots + blackboard: **< 60 MB RSS**; **0 Hyprland stutters** (`memory PSI full avg10 < 5%`).

---

### Phase 1B: Universal PTY Driver for Non-JSON CLI Agents (`tty_driver.rs` — `freebuff`, Claude Code, Codex)
**Goal:** Supervise and automate interactive TUI/CLI coding agents that emit **zero JSON or machine-readable signals** — in **~1–3 MB overhead per session**.

1. **In-Daemon PTY + VT100 Screen Model (`portable-pty` + `vt100`):**
   - Spawn CLI agents directly inside `omarchy-botd` via `portable-pty` (or optional `tmux` backing for persistence, verified at **1.90 MB PSS**), feeding raw ANSI bytes into the `vt100` crate to maintain a clean virtual screen grid (`120×40`, `TERM=xterm-256color`).
   - Send multi-line prompts safely using bracketed paste (`\e[200~ ... \e[201~`) + `\r` so embedded newlines never submit early.
   - **On-Demand "Watch" Button:** Never keep a terminal window open by default. Clicking "Watch" on an avatar spawns `foot -e tmux attach` (or the user's configured default terminal; *not* `kitty`, which is not installed by default).
2. **Multi-Signal State Machine (`STARTING → IDLE → WORKING → WAITING_FOR_INPUT → DONE`):**
   - **Masked Screen Quiescence:** Hash the `vt100` screen grid after masking known spinner/ad rows (1.5–3s quiet threshold).
   - **Profile Regexes (`~/.config/omarchy-bot/tty-profiles/<tool>.toml`):** Match idle prompts and interactive modals (`(y/n)`, `Allow`, `Enter: take over`).
   - **Kernel Process-Tree Signal:** Inspect `/proc/<pid>/stat` + child PIDs + `tcgetpgrp` (if child commands like `git`/`pytest` are running, state stays `WORKING`).
   - **Outcome Verification:** Confirm task completion via `git status`/`git diff` change or a completion sentinel file.
3. **Verified Live `freebuff` Profile (`profiles/freebuff.toml` — Based on Local Capture):**
   - **Direct Binary Launch:** Invoke `~/.config/manicode/freebuff` directly instead of the npm wrapper — **saves 58.85 MB PSS (-28%)** per session (verified: **154.18 MB** vs **213.03 MB PSS**).
   - **Idle Regex:** `Enter a coding task or / for commands` (detected reliably in ~3s).
   - **Ad-Row Mask:** Ignore box lines matching `Ad \[Report` so rotating ads never break quiescence or trigger false state changes.
   - **Live Quota Scraping:** Parse `(\d+)/(\d+) hours remaining` directly from the TUI header into `guards.rs` so `omarchy-botd` tracks remaining `freebuff` hours automatically.
   - **Session-Conflict Modal (`WAITING_FOR_INPUT`):** Live testing caught free-tier `freebuff` popping `Enter: take over  Esc: back to draft` when another session exists. The driver MUST pause in `WAITING_FOR_INPUT` and surface `ApprovalCard.qml` rather than blindly pressing Enter, and enforce **`max_concurrency = 1`** in `freebuff.toml`.
   - *(Secondary Signal to Check:* `freebuff` also writes `~/.config/manicode/freebuff-live-<pid>.json` while running.)*

**Kill Numbers (Phase 1B):**
- PTY driver overhead (excluding child CLI): **< 3 MB PSS** per supervised session.
- Zero accidental session hijacks or ad-triggered false completions on `freebuff`.

---

### Phase 2: Zero-Dashboard, Activity-Materialized Floating UI (Omarchy Quickshell Adapter #1)
**Goal:** No Electron, no browser dashboard, no Clippy fatigue, and **zero interference with daemon hibernation**.

1. **Default Idle State — Zero-Occlusion Bar Pill (`StatusPill.qml`):**
   - When all bots are idle, show only a compact bar pill (zero floating windows occluding tiled workspaces).
   - **Lazy Socket Connection (`BotClient.qml`):** *Critical fix:* Never hold a persistent `Quickshell.Io.Socket` connection open while idle, or `omarchy-botd` cannot hibernate to 0 MB. Connect lazily on global hotkey press (pre-warming the daemon while the user types) or on scheduled wakeup events.
2. **Activity-Materialized Floating Avatars (`OmarchyBotOverlay.qml`):**
   - Materialize tightly-bounded `96×96` `PanelWindow` avatars (raw `ARGB8888` buffers ~0.72–2.9 MB for 10 avatars; never full-screen transparent windows) **only when a bot is actively working or waiting for HITL approval** (plus an opt-in "Always-On Floating Dock" toggle for users who want persistent avatars).
   - Apply Wayland input mask (`PanelWindow.mask: Region { item: avatarRoot }`) on `WlrLayer.Top`, `exclusiveZone: 0`, `WlrKeyboardFocus.None` so clicks outside avatars pass straight through.
   - Live micro-indicators: pulsing ring (`thinking`), tool badge (`working`), amber badge (`needs approval` / `tty_waiting`), red badge (`loop paused` / `budget hit`).
3. **On-Demand Chat Bar (`ChatPopup.qml`):**
   - Wrap in `Loader { active: chatOpen }` so the chat surface is completely destroyed when closed.
   - Use `WlrKeyboardFocus.OnDemand` + **`HyprlandFocusGrab`** (`onCleared: chatOpen = false`) for instant click-outside dismissal; cap in-memory list to 100 messages (paginate older history from SQLite).

**Kill Numbers (Phase 2):**
- Zero blocked clicks on tiled/floating Hyprland windows; zero daemon wake-locks when idle.
- Incremental Quickshell RAM with active avatars + chat open: **< 25 MB**.

---

### Phase 3: 4-Tier OS-Native Wayland PC Control + Safety Boundaries
**Goal:** Full PC control that is **10× faster** and uses **80–95% fewer vision tokens** than screenshot-only competitors (which collapse to 20.6%–31.4% on long-horizon OSWorld 2.0 tasks).

1. **Tier 0 (Deterministic System APIs — <5 MB, 1–5 ms):** CLI commands, `busctl` (D-Bus), `playerctl` (MPRIS), `systemctl --user`.
2. **Tier 1 (Hyprland Push IPC — <5 MB, <5 ms):**
   - Subscribe to `.socket2.sock` (`activewindowv2>>`, `workspacev2>>`); query `hyprctl activewindow -j` only on change.
   - Support a **Hidden/Dedicated Bot Workspace** so bots automate GUI apps without stealing the user's cursor.
3. **Tier 2 (Pruned AT-SPI2 + Rootless Wayland Input — 15–40 MB, 10–50 ms):**
   - Query AT-SPI2 over D-Bus, pruning to interactive/visible roles (< 1,500 tokens).
   - Prefer semantic `doAction()` directly; when pointer/typing is needed, translate bbox via `hyprctl activewindow -j` and inject via **`wlrctl`** + **`wtype`** (rootless Wayland protocols — no blanket `/dev/uinput`).
4. **Tier 3 (Cropped Vision Fallback — Canvas/Games Only):**
   - Capture only the target window via `grim -g "<x>,<y> <w>x<h>"` and route to a remote VLM. *(Never run local OmniParser V2 on 8 GB hosts.)*
5. **Security & 1-Click Undo:**
   - Wrap file/shell actions in **`bwrap`** (hiding `~/.ssh`, `~/.aws`, `.env`, browser cookies) + Landlock.
   - Route privileged actions through **Polkit** (never passwordless `sudo`).
   - Show inline **`ApprovalCard.qml`** on the bot's avatar for mutating/outbound/destructive actions.
   - Execute code/file edits inside **Git worktrees** (and `trash-cli` instead of `rm`) for 1-click rollback.

**Kill Numbers (Phase 3):**
- ≥ 85% of standard desktop tasks complete in Tier 0–2 without taking a single screenshot.
- Zero ambient access to `~/.ssh` or browser cookies from inside agent sandboxes (verified via `bwrap` PoC).

---

### Phase 4: Autonomous "Record My PC + Pro Video Studio" Skill (Flagship Viral Wedge)
**Goal:** One prompt (*"Record my workflow on workspace 2, zoom on clicks, add captions, and draft my X/LinkedIn launch post"*) executed sequentially at **< 1.0 GB peak RAM** on AMD Ryzen 5 7430U (**VCN 2.2 → `h264_vaapi` ONLY**) — zero manual clicking, zero cloud minute credits, zero Linux/CI gap.

1. **Stage 1 — Hardware Capture + Telemetry (~65 MB RAM, <2% CPU):**
   - Capture via **`gpu-screen-recorder`** using **`h264_vaapi`** (zero-copy VA-API).
   - Simultaneously log window geometry (`.socket2.sock`) + smooth cursor coordinates (rootless DRM cursor plane `/dev/dri/card*`) + click timestamps into `recording.events.jsonl`.
2. **Stage 2 — Silence Removal & Audio Mastering (~300–500 MB RAM):**
   - Run **`auto-editor`** (`nice -n 19 ionice -c 3 --video-codec h264_vaapi`) for frame-accurate silence cuts.
   - Run FFmpeg **`afftdn` BEFORE 2-pass `loudnorm`** (EBU R128 linear mode, <50 MB RAM).
3. **Stage 3 — Fast Local Captions (~250–300 MB RAM):**
   - Transcribe with **`whisper.cpp` `base-q5_0`** (`-t 6` physical cores, optional Vulkan iGPU) → `.srt` / styled `.ass` subtitles (~6–12s per minute of audio).
4. **Stage 4 — Screen-Studio Auto-Zoom, Pro Overlays & Export (~400–800 MB RAM):**
   - Generate smooth spring-eased zoom/pan keyframes around clicks & AT-SPI2 target boxes using **dynamic sub-pixel `scale`+`crop` / minimal Vulkan shader** *(avoiding FFmpeg Bug #4298 `zoompan` integer jitter & 8000px RAM blowup)*.
   - Render crisp intros/lower-thirds via **Typst/SVG → PNG** (~40 MB) and composite via **FFmpeg `filter_complex` (`h264_vaapi`)**.
   - All 4 stages run **strictly sequentially** inside `systemd-run --user --scope` cgroup caps so the desktop stays responsive.

**Kill Numbers (Phase 4):**
- Capture overhead **< 2% CPU / < 70 MB RAM** at 1080p60.
- Full sequential edit+export peak RAM **< 1.0 GB** on 7.2 GiB host, with zero `zoompan` jitter.

---

### Phase 5: Official-API Social Publisher (`actuators/social/`) + Old-PC Web Engine (`actuators/web-lightpanda/`)
**Goal:** Replace 4–8 GB Docker social stacks (Postiz) and SaaS subscriptions safely, while keeping web browsing 9×–16× lighter than Headless Chrome.

1. **Official-API Social Publisher (P0 — ToS-Safe, ~0 MB Idle RAM):**
   - Publish directly through **official APIs first**: X API, LinkedIn Posts API, Bluesky AT Protocol, Mastodon, and Threads/Instagram Graph API.
   - **Scheduling & Queue:** Store drafts in SQLite `posts` table (with content-hash deduplication & idempotency keys); wake `omarchy-botd` via `omarchy-bot-sched.timer` (`OnCalendar` + `RandomizedDelaySec` jitter + `Persistent=true` with stale-post skip policy).
   - **Human-in-the-Loop:** Agents draft copy + attach Video Studio clips; user approves via `ApprovalCard.qml` before publish. Replies, DMs, follows, and likes are **off by default**.
   - **Opt-In Dedicated-Profile Browser Fallback (P1 — Gaps Only, Explicit ToS Disclosure):**
     - *Important constraint:* Chrome 136+ blocks `--remote-debugging-port` on the default profile, and X/LinkedIn ToS prohibit browser automation (LinkedIn is strictest).
     - Only for platforms lacking API access, support an **opt-in** dedicated profile (`~/.local/share/omarchy-bot/profile`, `chmod 700`) via **Firefox WebDriver BiDi** (preferred) or Chromium `--remote-debugging-pipe` — opened only for the post window and closed immediately afterward.
     - Pre-flight check hard-stops and alerts on logged-out, checkpoint, or CAPTCHA pages (**never auto-solve CAPTCHAs**). Max 1 retry to prevent duplicate spam. Document clearly as "user-accepted ToS risk", never "undetectable".
2. **Old-PC Web Engine (`web-lightpanda`):**
   - **Headless Agent Browsing → `Lightpanda` (Zig + V8):** CDP/Playwright-compatible (~123 MB for 25 concurrent tabs) as default bot research engine, falling back to 1 semaphore-gated Chromium instance only for complex visual layout or DRM.
   - **Human Link Handoff → `agent-lean` 4-Tier Web Router:** Docs → Luakit / Chawan; Full SPAs → Diet Firefox+uBO / Brave Shields; 2 GB Ancient PCs → FreeRDP/Moonlight thin client.

---

## 4. Verified Local Benchmark & Competitive Positioning

### A. Real Measurements on This Machine (7.2 GiB RAM, `Linux 7.2.15-4-omarchy`)
Full reproducible data: [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md).

| Component | Measured PSS | Measured RSS | Procs | Notes |
|---|---:|---:|---:|---|
| **`omarchy_botd_poc` (Rust, idle/hibernated)** | **0.00 MB** | **0.00 MB** | 0 | Auto-hibernated; **1.11 ms** ready, **10.16 ms** cold-wake → `pong` |
| **`omarchy_botd_poc` (Rust, awake, 10 actors + UDS)** | **0.47 MB** | **2.27 MB** | 1 | **101× lighter** than bare Node.js, **557× lighter** than 1 blank Chromium tab |
| **`bwrap` sandbox (`~/.ssh` blocked, no-net)** | **0.40 MB** | **4.51 MB** | 2 | Verified `SSH_BLOCKED_OK` |
| **`tmux` server (1 PTY session)** | **1.90 MB** | **6.40 MB** | 2 | PTY persistence + watch/attach layer |
| **Python 3 minimal HTTP server** | **10.89 MB** | **19.70 MB** | 1 | Bare stdlib baseline (Open Interpreter / browser-use) |
| **Node.js minimal HTTP server** | **47.48 MB** | **51.33 MB** | 1 | Bare `node` baseline (OpenClaw) |
| **`freebuff` direct binary** (LIVE idle) | **154.18 MB** | **191.97 MB** | 3 | Skipping npm wrapper saves **~59 MB PSS (-28%)** |
| **`freebuff` via npm wrapper** (LIVE idle) | **213.03 MB** | **256.17 MB** | 4 | Node wrapper alone wastes 59.93 MB PSS |
| **Chromium headless (1 blank tab)** | **261.89 MB** | **1,238.39 MB** | 13 | Floor for Electron dashboards & browser-use |

### B. Competitive Landscape Summary ([competitors_full_landscape.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/competitors_full_landscape.md))

| Dimension | OpenClaw / Postiz | ZeroClaw / PicoClaw / NullClaw | Agent of Empires / Claude Squad | Cluely / Screenpipe / Pieces | `omarchy_bot` |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Idle RAM** | 400 MB–8 GB (leaks / 9 Docker containers) | ~1–10 MB (always-on) | ~5–20 MB (tmux TUI) | 500 MB–10+ GB (Electron leaks) | **0.00 MB (socket-activated)** |
| **Desktop UX** | Web dashboard / CLI | CLI / TOML / localhost web | Terminal TUI only | Heavy Electron overlay | **Activity-materialized floating avatars** |
| **Non-JSON PTY Driving** | None | None | Coding/worktrees only | None | **Universal PTY + VT100 + TOML profiles (`freebuff`)** |
| **Security & Budgets** | Exposed ports / `CVE-2026-25253` | Basic / no enterprise plane | No `bwrap` secret-hiding | Coarse OS perms | **`0600` UDS + `bwrap`/Landlock + 3-tier SQLite budgets** |
| **Built-In Creator Power** | Postiz only (no video) | None | None | None | **VA-API Video Studio (<1 GB) + Official-API Publisher** |

---

## 5. Related Research & Strategy Docs
- [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md) — Master YC strategy, #1 USP (`9.2/10`), tarpits to avoid, & 2-week validation plan
- [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md) — Local PSS/RSS benchmarks & live `freebuff` PTY probe
- [research/](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/) — Full 6-category competitor scan, failure-mode audit, YC stress-test, market sizing, and claim verification
