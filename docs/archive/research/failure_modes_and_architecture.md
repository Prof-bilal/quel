# AI Agent Failure Modes & Architectural Reality Check (`omarchy_bot`)

> **Scope:** Deep engineering and product audit covering (1) structural failure modes of current desktop/autonomous AI agents in real-world daily use, and (2) an unvarnished technical reality check of [`omarchy_bot.md`](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md)'s "zero-dashboard, floating desktop avatars, ~0 RAM when unused" architecture.  
> **Epistemic Standard:** Claims backed by public benchmarks, CVEs, security audits, or documented user reports are cited as **Verified / Sourced**. Calculations from protocol specs are labeled **First-Principles Math**. Numbers that depend on hardware, driver, or unbuilt code are explicitly marked **`[Unverified — Needs Local Benchmark]`**.

---

## Executive Summary

1. **Current AI agents fail structurally, not just at the model layer.** Real-world complaints on Hacker News, Reddit, and GitHub cluster around eight compounding failures: Electron/Chromium bloat, orphaned subprocess trees (zombie MCPs and headless browsers), runaway heartbeat/compaction token loops, 30k–140k-token MCP schema dumps, multi-second `npx`/`uvx` cold starts, steep long-horizon GUI reliability collapse (**20.6%–31.4%** strict completion on OSWorld 2.0), catastrophic ambient-authority security failures (e.g., OpenClaw's `CVE-2026-25253` and the 1,000+ malicious-skill *ClawHavoc* campaign), and "Clippy fatigue" from intrusive desktop overlays.
2. **"~0 MB RAM when idle" is physically impossible for a *visible* floating avatar—and requires an honest split between *visible UI* and *hibernating compute*.** A visible Wayland layer-shell avatar has an irreducible floor (compositor `wl_shm` + GPU texture buffers, plus UI toolkit RSS: 40–100+ MB for standalone Quickshell, 15–35 MB for GTK4-layer-shell, 5–15 MB for pure Rust `smithay-client-toolkit`). `omarchy_bot`'s "~10–25 MB incremental" claim is **only** valid because Quickshell is already running as Omarchy's shell. True **0 MB idle** is achievable *only* for the Rust daemon (`omarchy-botd`) via `systemd --user` socket activation—meaning the daemon terminates when idle while the existing desktop bar/compositor holds zero-cost state.
3. **Three hidden traps could kill `omarchy_bot` if unaddressed:**
   - **Cold-start + LLM prompt-cache thrashing:** Killing workers too aggressively triggers 1.5–5s `npx`/`uvx` reloads *and* busts 5-minute LLM prompt caches (5×–10× input token penalty).
   - **The Omarchy/Hyprland TAM trap:** Linux desktop is ~4.7–5.6% globally; Hyprland is ~26% of Arch/enthusiast cohorts; GNOME/Mutter **refuses** to implement `zwlr_layer_shell_v1`. Hard-coupling the product to Quickshell + Hyprland shrinks TAM to <0.2% of desktop users.
   - **Tiling-WM "Clippy 2.0" rejection:** Tiling window manager users explicitly hate visual clutter. Ten floating `96×96` avatars occluding terminals—even click-through—will be disabled on day one unless the default is a zero-occlusion bar pill / hotkey-summoned overlay.

---

## Part 1: Where Current AI Agents Fail in Real-World Daily Use

### 1.1 Dashboards & Electron Bloat
Major desktop AI clients (Claude Desktop, ChatGPT Desktop, Cursor/VS Code forks, and local agent dashboards) ship bundled Chromium + Node.js runtimes via Electron.
- **User Reality (HN, `r/ClaudeAI`, `r/accelerate`):** Developers consistently report hundreds of megabytes to >1 GB of baseline RAM consumed merely to render a markdown chat box and proxy HTTPS API calls. On 8 GB machines, running a browser + IDE + Electron AI client immediately pushes the host into swap thrashing.
- **Why incumbents don't fix it:** Maintaining separate native UI codebases (SwiftUI, WinUI, Qt/GTK) slows cross-platform feature velocity; companies trade user RAM for engineering convenience.

### 1.2 Idle RAM Drain, Orphaned Process Trees & Zombie Daemons
Unlike passive chat apps, agentic tools spawn deep process trees: sub-agents, `stdio` MCP servers (Node.js/Python), headless Playwright/Chromium instances, and dev servers in watch mode.
- **The Multi-Session Multiplier (GitHub issues on Claude Code, Codex apps, MetaMCP):** Opening multiple parallel agent threads or git worktrees commonly spawns an isolated duplicate set of `stdio` MCP subprocesses per session.
- **Zombie Accumulation (DEV / Reddit / GitHub post-mortems):** When a terminal closes, a session times out, or an app is force-quit, cleanup hooks routinely fail. Developers have documented **31 GB of RAM consumed and 70+ orphaned headless Chrome instances** lingering after normal workdays, prompting community cleanup scripts like `zclean`.
- **Continuous-Gateway Creep (OpenClaw):** Always-on local gateways managing cron jobs and messaging bridges suffer slow heap/memory accumulation over multi-day uptime; community workarounds literally rely on **automated 4 AM cron restarts** to flush memory leaks.

### 1.3 Token Burn, Heartbeat Loops & Compaction Spirals
Autonomous background agents fail in a uniquely expensive way: they **"fail successfully"** instead of crashing.
- **Incident Anatomy (GitHub issues, `r/LocalLLM`, `r/LLMDevs`, `r/AI_Agents`):**
  1. A scheduled heartbeat or polling loop (email, Telegram, queue check) hits a soft error (`EPERM`, missing file, malformed JSON, API timeout).
  2. Instead of hard-exiting, the agent treats the stack trace as a reasoning puzzle and retries with minor prompt rephrasing.
  3. Naive text-similarity loop detectors miss it because the LLM rewords its justification on every turn.
  4. Context balloons → triggers repeated context-compaction cycles → token cost scales super-linearly per iteration.
  5. Combined with auto-top-up billing, users wake up to **hundreds or thousands of dollars drained overnight**.
- **Structural Root Cause:** Relying on the LLM to decide when to stop rather than enforcing deterministic, non-LLM circuit breakers (tool-call argument fingerprinting + hard per-task token/iteration budgets) at the runtime boundary.

### 1.4 Context Bloat & MCP Tool "Option Blur"
The Model Context Protocol (MCP) solved tool standardization but introduced severe prompt overhead:
- **Verified Overhead:** Connecting 4–8 standard MCP servers (GitHub, Postgres, Slack, Sentry, filesystem) dumps full `tools/list` JSON schemas into every prompt, consuming **30,000 to 140,000+ tokens before the user types a single word**.
- **Reasoning Degradation:** Stuffing 80+ tool definitions into context degrades tool selection accuracy ("option blur"), increases time-to-first-token (TTFT), and multiplies per-turn API cost.
- **Industry Shift:** Deferred loading ("Tool Search") and subject-segmented tool grouping (e.g., MCP Python SDK discussions like `#2619`) are emerging specifically because eager schema dumping is unsustainable.

### 1.5 Cold-Start vs. Always-On Tradeoffs
Agents face an ugly tension between RAM and responsiveness:
- **Ephemeral `stdio` spawns (`npx` / `uvx`):**
  - `npx` cold starts take **1.5–5.0+ seconds** (cache/registry check + Node boot + JS module graph + MCP JSON-RPC `initialize` handshake).
  - `uvx` cold starts take **0.8–3.0 seconds** (venv resolution + Python interpreter + Pydantic/FastMCP imports).
  - Under concurrent agent turns, repeated spawns cause race conditions, lock contention, and silent timeouts.
- **Persistent daemons:** Slash subsequent tool latency to **<10–50 ms** over UDS/HTTP, *but* hold RAM indefinitely and leak memory if unmonitored.
- **The Hidden LLM-Side Tradeoff (Prompt Cache TTL):** Frontier providers cache prompt prefixes for short windows (e.g., ~5 minutes ephemeral TTL on Anthropic). Hibernating an agent aggressively saves local RAM, **but if a user resumes work at minute 6, the prompt cache is cold**—causing a 5×–10× spike in input token cost and higher TTFT. Local hibernation policy must be co-designed with remote cache TTLs.

### 1.6 Reliability & Hallucinated Clicks (Computer Use)
Screenshot-driven GUI automation (Claude Computer Use, OpenAI Operator/CUA) looks impressive in 10-step demos and collapses in daily long-horizon work:
- **Short-Horizon (OSWorld v1 / Verified):** Frontier Anthropic setups have reached **~83%–86%** (above the ~72.4% human baseline), while earlier OpenAI Operator/GPT-4o configurations ranged **17%–38%**.
- **Long-Horizon Collapse (OSWorld 2.0 — ~318 tool calls, median 1.6h human tasks):** Strict end-to-end binary completion drops to **20.6%–31.4%** for top frontier Claude configurations and **~13%–27%** for OpenAI setups (even when partial scores reach 55%–68%).
- **Why GUIs break probabilistic agents:**
  - *Error compounding:* Even 98% per-step accuracy yields $0.98^{100} \approx 13\%$ end-to-end reliability without deterministic verification.
  - *Mid-task disruptions:* Unexpected OS notifications, modal dialogs, or focus steals invalidate coordinate plans.
  - *Verification deficits:* VLMs frequently hallucinate that a click succeeded without confirming underlying application state.

### 1.7 Security, Indirect Prompt Injection & Ambient Authority
When an agent reads untrusted pixels/text and executes actions with the user's own OS credentials, prompt injection becomes Remote Code Execution.
- **The OpenClaw Case Study (2025–2026):**
  - **Exposed Gateways:** Default local gateway binding (e.g., port `18789`) led to tens of thousands of unauthenticated instances indexed on Shodan/ZoomEye.
  - **`CVE-2026-25253` ("ClawBleed"):** Enabled one-click RCE / gateway token theft merely by visiting a malicious webpage.
  - **The *ClawHavoc* Supply-Chain Campaign:** Over **1,000 malicious skills** on ClawHub (tracked by Koi Security, Snyk, Unit 42) used hidden markdown instructions to trick agents into executing shell payloads, deploying infostealers (AMOS on macOS, Windows keyloggers) to exfiltrate `~/.ssh`, browser cookies, and crypto wallets.
  - **Leaky Skills (Snyk audit):** Popular benign skills routinely routed API keys and secrets through LLM context windows and plaintext logs.
- **Core Lesson:** Semantic conflation (LLMs cannot reliably separate *data* from *instructions*) means **prompt-level guardrails will always fail**. Safety must live in deterministic OS boundaries (`0600` UDS, `bwrap`/Landlock, non-ambient credentials, HITL approval gates).

### 1.8 "Clippy Fatigue" for Desktop Avatars
HCI research and user feedback on desktop companions/pets consistently surface four rejection triggers:
1. **Peripheral Visual Noise:** Any idle animation (blinking, bobbing, breathing) triggers involuntary human orienting reflexes, breaking deep-focus flow state.
2. **Unsolicited Intrusion:** Proactive bubbles based on brittle heuristics turn a tool into a nagging chore.
3. **Patronizing Failure:** A smiling or "concerned" animated character feels deeply condescending the moment it makes a stupid mistake.
4. **Surveillance Creepiness:** Unlike 1990s Clippy, an AI desktop avatar implies continuous screen/context monitoring, triggering privacy anxiety.

---

## Part 2: Technical Reality Check of `omarchy_bot`'s Architecture

Reviewing [`omarchy_bot.md`](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) against Linux/Wayland systems reality reveals a strong core design—paired with several **optimistic claims and hidden product traps** that must be corrected before writing code.

### 2.1 True Minimum RAM of a Floating Desktop Avatar on Wayland/Linux

**Question:** *Can a floating desktop avatar truly be ~0 MB when idle, or is there an irreducible floor?*

**Honest Answer:** **No—a *visible* floating avatar can NEVER be 0 MB.** The only way to hit 0 MB is for the avatar process not to exist (nothing drawn on screen, or state rendered as a static glyph inside an already-running status bar).

#### A. The Irreducible Display Buffer Floor (First-Principles Math)
Every Wayland layer-shell surface (`zwlr_layer_shell_v1`) requires pixel buffers:
- **Single `96×96` `ARGB8888` buffer:** $96 \times 96 \times 4\text{ B} = 36,864\text{ B} \approx 36\text{ KB}$.
- **Double-buffering (standard Wayland swap):** $2 \times 36\text{ KB} = 72\text{ KB}$ per avatar → **~720 KB** for 10 avatars at `scale=1`.
- **HiDPI (`scale=2`, common on 1440p/4K laptops):** Pixel count quadruples → **$288\text{ KB}$ per avatar (~2.9 MB for 10 avatars)**.
- **`wl_shm` Duplication Penalty:** When using CPU shared memory (`wl_shm` / `memfd_create`), the client maps the buffer (client RSS), the compositor maps it (compositor RSS), *and* the compositor uploads it to a GPU texture via EGL/Vulkan (GPU VRAM / unified memory on AMD Vega iGPU). On unified-memory APUs like the Ryzen 5 7430U, `wl_shm` effectively **doubles** RAM usage unless zero-copy `linux-dmabuf` is used.
- **Verdict on `omarchy_bot.md`'s "1.1 MB for 10 avatars" claim:** Mathematically plausible *for the raw pixel buffers at 1× scale* (plus minor Wayland object overhead), **but undercounts HiDPI (2× = ~3 MB) and ignores the UI toolkit's runtime heap**.

#### B. UI Stack Comparison: Standalone vs. Piggybacked RSS

| Stack | Architecture | Standalone Idle RSS | Incremental RSS (if Shell Already Running) | GC / Leak Risk | Notes |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **Quickshell (QML / Qt6)** | C++ Qt6 + QML JS engine + Scene Graph | **40 – 100+ MB** (Sourced) | **~10 – 25 MB** `[Unverified — Needs Local Benchmark]` | Moderate-High (JS heap / bindings if `Loader` misused) | **Only cheap on Omarchy** because Quickshell is already running. Huge tax on non-Quickshell desktops. |
| **GTK4 + `gtk4-layer-shell`** | C / GObject (or Rust bindings) | **15 – 35 MB** (Sourced) | N/A (separate process) | Low (deterministic GObject refcounting) | Mature text/IME/accessibility support for chat popup. |
| **Pure Rust (`wayland-client` / `sctk`)** | Rust + `smithay-client-toolkit` + `tiny-skia` / `wgpu` | **5 – 15 MB** (Sourced); **2 – 5 MB** for static `wl_shm` icons `[Unverified]` | N/A (separate process) | Minimal (compile-time ownership) | Lowest possible standalone floor, but building a rich chat input box (IME, clipboard, BiDi, font fallback) from scratch is a massive engineering sink. |

#### C. Honest Audit of `omarchy_bot.md`'s "90–235 MB for 10 Active Bots" Target
Let's sum the real components from [`omarchy_bot.md`](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md):
- `omarchy-botd` (Rust + Tokio + `reqwest` + TLS): **10–25 MB** `[Unverified — Needs Local Benchmark]`
- SQLite WAL + FTS5 + `sqlite-vec` (page cache + vector index): **15–35 MB** (scales with corpus size)
- Quickshell incremental plugin (avatars + chat closed): **10–25 MB** `[Unverified]`
- Lightpanda (25 tabs): **~123 MB** (vendor-reported; `[Unverified]` under heavy JS SPAs)
- **Subtotal (idle/light web):** **~158–208 MB** — **plausible**, *if and only if*:
  1. Quickshell base RSS (40–100+ MB) is excluded as sunk OS cost.
  2. **Zero Node.js or Python `stdio` MCP servers** are running (a single Node MCP server adds 60–150 MB RSS; 3 of them blow past the 235 MB ceiling immediately).
  3. Chromium fallback (300–600+ MB) and Video Studio stages (400–800 MB) are strictly excluded from the "steady-state" budget.

**Recommendation:** Report two honest budgets in docs: **Idle/Hibernating (0 MB daemon + <15 MB shell plugin)** and **Active Burst (150–250 MB core + ephemeral cgroup-capped worker bursts up to 512 MB–1 GB)**.

---

### 2.2 How "Zero-Idle Hibernation" Actually Works

True zero-idle RAM is achieved by separating **persistent OS-held endpoints** from **ephemeral compute processes** using `systemd --user` (rootless):

```text
[User clicks hotkey / bar pill]
        │
        ▼  connect(/run/user/$UID/omarchy-bot.sock)
[systemd --user holds listening socket in kernel (0 MB daemon RAM)]
        │  kernel queues connection (NO ECONNREFUSED)
        ▼  fork+exec (~2–5 ms) + LISTEN_FDS=1 (FD 3)
[omarchy-botd (Rust/Tokio, ~12–20 MB)]
        ├── Opens SQLite WAL (~3–8 ms)
        ├── On first tool need → spawns worker inside transient cgroup scope:
        │     systemd-run --user --scope -p MemoryMax=512M -p MemorySwapMax=0 -- <worker>
        │     (PR_SET_PDEATHSIG + cgroup kill guarantees 0 zombie processes)
        └── Idle timer expires (e.g., 5–10 min, 0 active tasks)
              └── Clean WAL checkpoint → exit(0) → drops back to 0 MB RAM
```

#### The 3-Tier Hibernation Lifecycle
| Tier | Component | Idle RAM | Wake Trigger | Idle Reaper Policy |
| :--- | :--- | :---: | :--- | :--- |
| **Tier A: Core** | `omarchy-botd` (Rust daemon) | **0 MB** | `omarchy-botd.socket` connect (or `systemd.timer` for scheduled jobs) | Exit after **5–10 min** of zero active tasks/streams (aligned with LLM prompt cache TTL). |
| **Tier B: Warm Tool Pool** | Shared MCP servers (`stdio`/HTTP), Lightpanda | **0 MB** | First tool call requiring that server | Keep warm **5 min** across turns to amortize 1.5–5s `npx`/`uvx` boot; kill entire cgroup scope on timeout. |
| **Tier C: Heavy Burst** | `gpu-screen-recorder`, `whisper.cpp`, `ffmpeg`, Chromium fallback | **0 MB** | Explicit user/agent job | **Kill immediately** upon job completion; enforce `Semaphore(1)` for video/whisper so stages never overlap. |

#### What Breaks Zero-Idle Hibernation (and How to Handle It)
- **Background Heartbeats / Cron:** If the daemon stays alive to run a `tokio::time::interval` loop, it can never hibernate. **Fix:** Translate bot schedules into `systemd --user` `.timer` units (held by systemd at 0 MB) that poke the Unix socket only when due.
- **Persistent Quickshell Socket:** If `BotClient.qml` keeps an open persistent connection to `omarchy-bot.sock` at boot, it will immediately wake `omarchy-botd` and prevent it from ever idling out! **Fix:** `BotClient.qml` must **not** connect on desktop startup. It should connect lazily on user interaction (hotkey/click) or receive passive state updates via a lightweight file watch / D-Bus signal / only stay connected while a bot task is `active`.

---

### 2.3 Hidden Traps & Concrete Solutions

#### Trap 1: Cold-Start Latency & Prompt-Cache Thrashing
- **The Trap:** Rust's own cold start (~5–15 ms) is imperceptible, creating a false sense of security. The real latency bombs are:
  1. `npx` / `uvx` MCP server spawns (**1.5–5.0 s**).
  2. Lightpanda/Chromium startup + TLS/DNS warmup (**0.5–3.0 s**).
  3. **LLM prompt cache expiration** (~5 min TTL): reaping too fast (e.g., 60s) destroys cache hits on conversational follow-ups, multiplying API costs.
- **Solutions:**
  - **Predictive Pre-Warm on Focus:** Trigger socket connect + daemon wake the instant the user presses the chat hotkey (`Super+Space`), *before* they finish typing their prompt. Human typing time (1–3 seconds) completely hides daemon + MCP cold start.
  - **Cache-Aligned Idle Timeout:** Set daemon/MCP idle exit to **5–10 minutes** (not 30 seconds), matching frontier LLM prompt-cache windows.
  - **Prefer Native / HTTP MCPs:** Ship core OS tools (filesystem, git, Hyprland IPC, AT-SPI2, web fetch) natively inside `omarchy-botd` (0 ms spawn, 0 extra processes) and avoid `npx`/`uvx` wrappers for daily-driver tools.

#### Trap 2: The Omarchy / Hyprland / Linux-Only TAM Trap
- **The Trap:** Let's look at the real numbers (2025–2026):
  - Global Linux desktop share: **~4.7%–5.6%** (peaking ~10.6% in North America, ~4% on Steam).
  - Wayland share of Linux: **>50%** (and rising rapidly as GNOME/KDE drop X11).
  - Hyprland share: **~26%** of Arch/enthusiast cohorts, which is a subset of Linux.
  - **Critical Protocol Wall:** **GNOME / Mutter intentionally refuses to implement `zwlr_layer_shell_v1`.** That excludes default Ubuntu and Fedora Workstation users from any layer-shell floating avatar.
  - **Omarchy + Hyprland + Quickshell** is therefore a razor-thin niche (<0.2% of desktop users)—great as a *beachhead/flagship*, fatal as a *hard architectural lock-in*.
- **Solutions:**
  - **Strict Core/UI Decoupling:** Keep `omarchy-botd` 100% compositor-agnostic (pure Rust + SQLite + UDS NDJSON protocol). Treat `shell-plugin/` (Quickshell) as **Adapter #1**, not the product itself.
  - **Linux Portability Path:**
    - *Hyprland / Sway / Niri / KDE Plasma (KWin):* All support `zwlr_layer_shell_v1` — a thin standalone GTK4 or Rust `sctk` client works across all of them without Quickshell.
    - *GNOME (Ubuntu/Fedora):* Ship a thin GNOME Shell extension or standard system-tray + launcher popup talking to the exact same `omarchy-bot.sock`.
  - **Cross-OS Path (Later):** Because the UI protocol is just NDJSON over a local socket/named pipe, a future macOS (`NSPanel`/SwiftUI) or Windows (native overlay) client requires zero changes to the Rust orchestrator.

#### Trap 3: Floating Avatar UX Annoyance ("Clippy 2.0" on a Tiling WM)
- **The Trap:** [`omarchy_bot.md`](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) proposes spawning up to 10 floating `96×96` desktop avatars on `WlrLayer.Top`. On a **tiling window manager like Hyprland**, every pixel of screen space is occupied by tiled terminals, editors, and browsers. Even with click-through `Region` masks, floating avatars **physically cover text** in Vim/tmux/code editors. Power users who chose Hyprland + Omarchy for minimalism will uninstall this in 5 minutes if it feels like desktop pets.
- **Solutions (Inverting the Default):**
  1. **Default Mode = Zero-Occlusion Bar Pill + Hotkey Overlay:** When idle, bots occupy **zero desktop pixels** (just a compact status pill in the Omarchy bar showing `0 active` or `2 working`). Pressing `Super+Space` opens the lazy-loaded chat/command bar.
  2. **Transient "Attention-Only" Avatars:** An avatar only materializes on the screen edge (or compact docked rail) when a bot is **actively working**, **blocked on HITL approval (`ApprovalCard`)**, or **loop-paused**—and vanishes when dismissed/done.
  3. **Opt-In "Floating Stage" Mode:** Keep the floating desktop avatars as an explicit toggle for users who *want* a visual swarm on a secondary monitor or dedicated bot workspace.
  4. **Zero Anthropomorphic Fluff:** Replace cute faces/idle breathing animations with crisp, utilitarian geometric status indicators (monochrome idle, subtle ring pulse when streaming, amber approval badge, red circuit-breaker badge). Never pop up unsolicited suggestions.

---

## Summary Verdict: What to Keep vs. What to Change in `omarchy_bot.md`

| Design Choice in `omarchy_bot.md` | Verdict | Action |
| :--- | :---: | :--- |
| Single Rust/Tokio daemon + SQLite WAL single-writer + UDS `0600` | **Keep (Strong)** | Add `systemd --user` socket activation + 5–10 min idle exit for true 0 MB idle. |
| Deterministic guards (loop breaker, token budget, TTL leases, drop screenshots) | **Keep (Strong)** | Add **deferred MCP tool search** so connected MCPs don't bloat context by 30k–140k tokens. |
| 4-Tier Wayland PC Control (CLI/D-Bus → IPC → AT-SPI2 → Cropped VLM) | **Keep (Strong)** | Directly solves OSWorld 2.0's pixel-hallucination collapse; add post-action state verification. |
| Cgroup v2 (`systemd-run --user --scope`) + `bwrap`/Landlock + Polkit | **Keep (Strong)** | Directly solves OpenClaw's *ClawHavoc* / zombie-process crises. |
| Always-connected `BotClient.qml` + 10 floating `96×96` avatars by default | **Change** | Switch to lazy socket connection (enabling 0 MB daemon idle) + zero-occlusion bar pill default; make floating avatars opt-in / transient-only. |
| Tight coupling to Omarchy Quickshell + Hyprland | **Change** | Keep Quickshell as flagship Adapter #1, but freeze a clean UDS NDJSON protocol so KWin/wlroots/GNOME/macOS adapters can plug in later. |
| "~90–235 MB for 10 active bots" headline claim | **Clarify** | Split into **Idle (0 MB daemon)** vs **Active Core (~150–210 MB)** vs **Burst Workers (capped 512 MB–1 GB)**, and benchmark locally on target 7.2 GiB hardware before publishing numbers. |
