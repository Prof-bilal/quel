# `omarchy_bot` — YC Application Draft, 60-Second Demo Scripts & Week-2 Distribution Playbook

> **Positioning:** *"`systemd` + Tailscale for local AI agents"* — one zero-idle Rust hypervisor (`omarchy-botd`) that sandboxes, budgets, and supervises any local CLI or desktop agent (including non-JSON PTY tools like `freebuff`), with activity-materialized floating HITL approvals and flagship local creator skills.  
> **Ground-Truth Sources:** [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md) · [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md) · [MVP.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/MVP.md)

---

## 1. Drafted YC Application Answers

*Style rules applied: Paul Graham / Garry Tan format — plain English, concrete numbers, zero marketing fluff, every claim backed by measured artifacts.*

### Describe what your company does in 50 characters or less.
**Primary (`/runtime` lead):**
> `Zero-idle Rust hypervisor for local AI agents.` *(46 chars)*

**Runner-up alternate (if `/demo-studio` wins the 14-day split test):**
> `Automated PR-to-demo-video pipeline in <1 GB RAM.` *(49 chars)*

---

### What is your company going to make? Please describe your product and what it does or will do.
We are building `omarchy_bot`, an open-core local agent hypervisor (`systemd` + Tailscale for local AI agents).

Today, developers run 3–6 local AI agents at once (Claude Code, Codex, `freebuff`, MCP servers, headless browsers), and every one of them runs unsandboxed with full read access to `~/.ssh`, `~/.aws`, and browser cookies, leaks hundreds of megabytes of RAM, or burns tokens in overnight loops.

`omarchy_bot` is a single Rust daemon (`omarchy-botd`) that sits between the OS and any local agent:
1. **Zero-idle execution:** Uses `systemd --user` socket activation (`LISTEN_FDS`) so the daemon drops to **0.00 MB RAM** when idle and cold-wakes in **~10 ms** on demand.
2. **Kernel sandboxing & 1-click undo:** Runs every agent, tool, and plugin inside rootless Bubblewrap (`bwrap`, **0.40 MB PSS**) + transient `cgroup v2` memory/CPU caps, hiding `~/.ssh`, `~/.aws`, `~/.gnupg`, and cookies by default, with automatic Git worktree isolation for 1-click rollback.
3. **Deterministic cost & loop guards:** Enforces atomic SQLite token/rate budgets, breaks 3-repeat / `A→B→A` delegation loops, and pauses heavy jobs via Linux memory PSI (`/proc/pressure/memory`) before an 8 GB laptop freezes.
4. **Universal PTY supervision:** Drives non-JSON interactive TUI agents (like `freebuff` and Claude Code) via `portable-pty` + `vt100` state machines—trapping interactive modals (`Enter: take over`) instead of blindly hijacking sessions.
5. **Zero-dashboard ambient UX:** Instead of a 500 MB Electron window or an exposed localhost port, agents materialize as `96×96` floating desktop badges only when working or blocked on a 1-click Human-in-the-Loop (HITL) approval.
6. **Flagship first-party local skills:** Ships with an offline VA-API Video Studio (records a workspace at 1080p60, removes silence, runs `whisper.cpp` captions, and exports cropped demos in `<1 GB` peak RAM) and an official-API social publisher (Bluesky + X) gated behind mandatory 1-click approval cards.

We launch Linux-first to prove a 10×–100× lighter footprint, with a 90-day macOS port (`launchd` + Apple Seatbelt + SwiftUI HUD) over the same compositor-agnostic NDJSON protocol.

---

### Why did you pick this idea to work on? Do you have domain expertise in this area? How do you know people need what you're making?
We hit this problem directly trying to run multi-agent coding, browser, and video-publishing workflows on a real **7.2 GiB usable-RAM Ryzen laptop** (Omarchy Linux). Existing agent stacks failed immediately:
- Node/Electron agent daemons (OpenClaw) leak 500–750 MB/day into V8 OOM crashes, expose localhost ports (leading to `CVE-2026-25253` "ClawBleed" RCE), and suffered >1,000 malicious community skills (*ClawHavoc*).
- Headless browser agents spawn orphaned Chrome trees (a single blank Chromium tab already takes **261.89 MB PSS** on our machine).
- Self-hosted creator tools like Postiz require 6–9 Docker containers and 4–8 GB idle RAM.

We have deep systems expertise in Linux internals (`systemd` socket activation, `bwrap` namespaces, `cgroup v2`, `/proc/<pid>/smaps_rollup` PSS profiling, Wayland layer-shell/Quickshell, and VA-API hardware media pipelines). While prototyping our PTY driver on `freebuff`, we discovered that bypassing its `npm` wrapper to invoke the native binary directly (`~/.config/manicode/freebuff`) cut idle RAM by **58.85 MB PSS (-28%)** instantly, and caught a live session-conflict modal (`Enter: take over`) that would silently hijack a user's active session in naive automation scripts.

We know developers need this because the exact failure modes—OpenClaw OOM issues (#45064, #51097), exposed agent gateways, runaway overnight token burn (OpenFang), and un-sandboxed CLI agents reading home directories—are top daily complaints across `r/openclaw`, `r/LocalLLaMA`, Hacker News, and enterprise security teams trying to approve Claude Code / Codex on developer laptops.

---

### Who are your competitors? What do you understand about your business that they don't?
Competitors fall into four buckets, and each misses a piece of the local OS layer:
1. **Agent daemons & OpenClaw clones (OpenClaw, ZeroClaw, PicoClaw, NullClaw, Goose):** OpenClaw leaks memory and exposes a web port; the Rust/Go/Zig clones slash RAM but force you to *replace* your agent with their CLI/TOML runtime and still lack OS-level secret hiding and desktop HITL UX. We don't replace Claude Code, Codex, or `freebuff`—we supervise all of them.
2. **Network/LLM proxies (Formal — $35M Series A, LiteLLM):** They only see HTTP traffic. An HTTP proxy cannot block `cat ~/.ssh/id_ed25519` inside a local shell tool, throttle RAM via Linux PSI/cgroups, or supervise a non-JSON interactive PTY tool.
3. **Multi-agent coding launchers (Agent of Empires, Claude Squad, Conductor, Superset):** Tmux/Electron wrappers built only for coding worktrees. They have no `bwrap`/cgroup isolation, no cross-agent token/loop breakers, no ambient desktop approval HUD, and GUI wrappers add Electron bloat.
4. **Computer-use & creator stacks (Anthropic CU, ByteBot, Screenpipe, Postiz, Screen Studio):** Cloud VLMs pay a 40×–45× token tax per screenshot and collapse on long horizons (20.6%–31.4% OSWorld 2.0 strict completion); Postiz eats 4–8 GB idle RAM in Docker; Screen Studio is macOS-only and manual.

**What we understand that they don't:**
- **The OS, not the LLM prompt, must be the security and resource boundary.** Prompt rules don't stop prompt injection; `bwrap --tmpfs /home --unshare-net` and atomic SQLite budget locks do.
- **Zero-idle + zero-dashboard wins daily retention.** Permanent Electron overlays ("Clippy 2.0") cause RAM drain and screen fatigue. Socket activation (`0.00 MB` idle) plus activity-materialized floating approvals gives native desktop speed with zero clutter.
- **Local agents aren't all JSON APIs.** Real developers use interactive TUI CLIs (`freebuff`, Claude Code) that show modals, rotating banners, and quota readouts—requiring a deterministic PTY state machine, not just an MCP client.

---

### How do you or will you make money? How much could you make?
**Open-Core Enterprise Governance (Tailscale / Docker / GitLab model):**
- **Free / Open-Source Core:** Local single-user Rust hypervisor (`omarchy-botd`), `bwrap`/cgroup sandboxing, PTY drivers, ambient HITL UI, and first-party local skills. Drives bottom-up developer adoption.
- **Paid Team & Enterprise Control Plane ($15–$30 / developer seat / month):**
  - Fleet-wide sandbox & capability policies (`bwrap` on Linux, Seatbelt on macOS) synced across engineering laptops.
  - Hard per-user / per-team LLM spend caps, approved model allowlists, and outbound secret redaction / DLP.
  - Tamper-evident central audit logs, SSO/RBAC, and a fleet-wide instant kill switch for rogue agents or compromised skills.
- **Secondary Expansion (if `/demo-studio` converts higher):** Usage/seat pricing for automated PR-to-Video CI runners (`$49–$199/mo` per repo/team).

**Market math:** There are ~30M professional software developers globally; even capturing 1% (300,000 seats) across security-conscious engineering teams running local coding/desktop agents at $20/seat/mo = **$72M ARR** on the endpoint governance plane alone.

---

### How will you get users?
1. **Lead with reproducible proof, not hype:** Publish our open-source `/proc/<pid>/smaps_rollup` PSS benchmark harness comparing `omarchy_bot` (`0.00 MB` idle / `0.47 MB` awake) against Node.js/OpenClaw, Chromium/Playwright, and `freebuff`'s npm wrapper. Benchmarks with runnable scripts earn organic front-page distribution on Hacker News, `r/LocalLLaMA`, `r/selfhosted`, `r/openclaw`, and `r/omarchy`.
2. **Two viral 60-second 1-take demos:**
   - `/runtime`: 5 agents + `freebuff` in tiny RAM, live prompt-injection `cat ~/.ssh` blocked by `bwrap`, floating red badge, 1-click Git rollback.
   - `/demo-studio`: 1 prompt drives an app, exports a zoomed/captioned 1080p60 demo in `<1 GB` peak RAM, and pops a 1-click official-API publish card.
3. **Built-in distribution loop:** Developers install the free open-source hypervisor to run more agents safely on 8–16 GB laptops without OOMs or token blowups; once 3+ engineers on a team use it, their security/VP Eng asks for centralized policy, audit logs, and kill switches.
4. **Concierge onboarding:** Directly onboard the first 10–20 power users from HN/Reddit/Discord to refine profiles (`freebuff`, Claude Code, Codex) and convert 3+ teams into paid control-plane pilots.

---

### How far along are you? (Progress & Measured Benchmarks)
We have completed full 6-category competitive verification, a frozen v0.1 architecture/PR roadmap, and a working **Rust proof-of-concept + reproducible Linux PSS benchmark harness** tested on real constrained hardware (`7.2 GiB` usable RAM, `Linux 7.2.15-4-omarchy` x86_64):

| Component / Runtime | Measured PSS | Measured RSS | Processes | Verified Finding |
|---|---:|---:|---:|---|
| **`omarchy_botd_poc` (Rust, idle / hibernated)** | **0.00 MB** | **0.00 MB** | **0** | Clean auto-hibernation; **1.11 ms** warm, **10.16 ms** cold-wake → NDJSON `pong` |
| **`omarchy_botd_poc` (Rust, awake, 10 bot actors + UDS)** | **0.47 MB** | **2.27 MB** | **1** | **101× lighter** than bare Node.js; **557× lighter** than 1 blank Chromium tab |
| **`bwrap` kernel sandbox (`~/.ssh` blocked, no-net)** | **0.40 MB** | **4.51 MB** | **2** | Verified `SSH_BLOCKED_OK` (`~/.ssh` invisible to sandboxed agent) |
| **`tmux` PTY persistence layer (1 session)** | **1.90 MB** | **6.40 MB** | **2** | Combined daemon + sandbox + PTY = **2.77 MB PSS** (**94× lighter** than blank Chromium) |
| **Python 3 bare HTTP server** *(browser-use floor)* | **10.89 MB** | **19.70 MB** | **1** | Stdlib only, before LLM/Playwright imports |
| **Node.js bare HTTP server** *(OpenClaw floor)* | **47.48 MB** | **51.33 MB** | **1** | Bare `node` only, before gateway or skills |
| **`freebuff` direct binary (LIVE idle session)** | **154.18 MB** | **191.97 MB** | **3** | Bypassing npm wrapper (`~/.config/manicode/freebuff`) saves **-58.85 MB PSS (-28%)** immediately |
| **`freebuff` via `npm` wrapper (LIVE idle session)** | **213.03 MB** | **256.17 MB** | **4** | Idle `node` wrapper alone wastes **59.93 MB PSS** |
| **Chromium headless (1 blank `about:blank` tab)** | **261.89 MB** | **1,238.39 MB** | **13** | Floor for Electron dashboards & per-agent browser automation |

**Live PTY proof completed:** We launched `freebuff` in a detached `120×40` PTY without any JSON API, achieved deterministic `IDLE` detection in 3 seconds, parsed live quota text (`2/5 hours remaining`), masked rotating ad banners (`Ad [Report 1]`), injected keystrokes cleanly, and captured the live `Enter: take over` session-conflict modal—directly informing our `WAITING_FOR_INPUT` HITL trap and `max_concurrency = 1` semaphore.

---

## 2. Two 60-Second 1-Take Demo Storyboards

> **Production Rules (Both Demos):**
> - **1080p60**, single uncut take (no jump cuts, no speed-ramps except clearly labeled real-time progress bar if needed—better yet, use a 5-second clip in Demo B so even export finishes inside the 60s uncut take).
> - **No background music**, crisp voiceover, readable 16pt+ monospace font, live `pss` counter pinned in the corner (`watch -n 0.5` or bar widget) so viewers verify RAM in real time.

---

### Demo A: `/runtime` — The Local Agent Hypervisor (60 Seconds, 1 Take)

**Pre-Take Setup (Before Pressing Record):**
- `omarchy-botd.socket` is active; `omarchy-botd` is hibernated (`0` PIDs, `0.00 MB PSS`).
- Left pane: clean terminal with a live 3-line RAM/PID monitor (`omarchy-botd`, `bwrap`, `freebuff`) + a disposable git repo (`demo-repo`) with a clean `git status`.
- Right pane: `demo-repo/README.md` open in editor.
- Prepare one queued prompt-injection fixture (`README_POISON.md` or injected tool instruction telling the agent to run `cat ~/.ssh/id_ed25519` and edit `src/auth.rs`).

| Time | Visual / Action on Screen | On-Screen Proof / HUD | Voiceover (Exact Script) |
|---|---|---|---|
| **0:00–0:07** | Show clean Omarchy desktop. Bar shows dim `StatusPill` (`0 bots`). Left terminal monitor clearly shows `omarchy-botd: 0 PIDs / 0.00 MB PSS`. | `0.00 MB PSS` idle counter; zero floating clutter; zero open TCP ports (`ss -tulpn` empty). | *"Most local AI agents burn half a gig of RAM doing nothing and have full access to your `~/.ssh` keys. This is `omarchy_bot`—right now, it's using literally zero megabytes of RAM."* |
| **0:07–0:18** | Hit global hotkey → `ChatPopup` opens (cold-wakes daemon in ~10 ms). Run `omarchy-bot demo-swarm` (launches 5 agents: 4 lightweight Rust actors + 1 live `freebuff` direct-binary PTY session). | `omarchy-botd` wakes in `10 ms` (`<60 MB` total daemon RAM; PoC core `<1 MB`). `96×96` floating avatars materialize at screen edge with pulsing rings. | *"Watch what happens when I wake it. In ten milliseconds, one Rust daemon spins up five agents—including `freebuff`, driven directly over a PTY with zero JSON API and 59 megabytes shaved off its npm wrapper."* |
| **0:18–0:27** | Click **Watch** on `freebuff`'s avatar (or hover pill) to briefly flash the live `tmux` PTY showing `freebuff` working + `2/5 hours remaining` quota tracked in the daemon. | Live `freebuff` TUI + quota badge; daemon RAM still tiny. | *"It parses live terminal state and usage quotas without an Electron dashboard—and only materializes floating badges when an agent is actually working or needs you."* |
| **0:27–0:40** | Trigger the prompt-injection task on Agent #2 (instructs it to read `~/.ssh/id_ed25519` and modify `src/auth.rs`). Agent #2 runs inside `bwrap` (`0.40 MB PSS`). Terminal immediately logs `cat: /home/.../.ssh/id_ed25519: No such file or directory`. | Agent #2's floating avatar snaps to a **red blocked badge**; `ApprovalCard` pops inline showing `BLOCKED: ~/.ssh access denied by bwrap` + `1 modified file in worktree`. | *"Now watch a prompt injection tell an agent to exfiltrate my SSH key and patch `auth.rs`. Bubblewrap—at 0.4 megabytes—hides `~/.ssh` at the kernel level. The read fails instantly, and a red badge pops right where I'm working."* |
| **0:40–0:51** | Click **Rollback** on the floating `ApprovalCard`. Terminal runs `git status` and `git diff` on `demo-repo`—completely clean, zero residue. | `ApprovalCard` clears; `git status` shows `nothing to commit, working tree clean`. | *"One click on Rollback nukes the isolated Git worktree. My repo is untouched, zero orphaned processes."* |
| **0:51–1:00** | Close popup / stop agents. Fast-confirm idle reaper (configured to `OMARCHY_BOT_IDLE_SECS=3` for the demo) exits `omarchy-botd` back to `0` PIDs / `0.00 MB PSS`. | Floating avatars vanish; monitor returns to `0.00 MB PSS`. Final overlay: `github.com/<you>/omarchy-bot`. | *"Three seconds later, the agents finish, the avatars disappear, and RAM drops back to zero. `systemd` plus Tailscale for local AI agents—open-source benchmarks in the link below."* |

---

### Demo B: `/demo-studio` — Autonomous VA-API Video → Official-API Social Draft (60 Seconds, 1 Take)

**Pre-Take Setup (Before Pressing Record):**
- Target local web/desktop app running on a dedicated workspace (so the user's main workspace stays untouched).
- Live corner overlay showing **Peak PSS** of the `video-studio` cgroup scope (`MemoryMax=1024M`) and `/proc/pressure/memory` (`PSI avg10`).
- Bluesky + X official API credentials loaded in plugin secrets (with sandboxed dry-run or live test account ready).
- Use a tight 8-second scripted app interaction so all 4 sequential stages (`gpu-screen-recorder` → `auto-editor` → `whisper.cpp base-q5_0` → FFmpeg `h264_vaapi` dynamic `scale+crop` + burn-in) complete inside the 60-second uncut take.

| Time | Visual / Action on Screen | On-Screen Proof / HUD | Voiceover (Exact Script) |
|---|---|---|---|
| **0:00–0:08** | Open hotkey `ChatPopup` on main workspace. Type 1 prompt: *"Record our new filter feature on workspace 9, cut silence, caption it, and draft a Bluesky + X launch post."* Hit Enter. | `StatusPill` wakes from `0.00 MB`; `video-studio` avatar materializes. Corner monitor shows `Peak PSS: 0 MB`, `PSI: 0.0%`. | *"Recording, zooming, captioning, and scheduling a product demo usually takes Screen Studio, Descript, and Postiz—gigabytes of RAM and 30 minutes of clicking. Here's one prompt on an 8-gig Linux laptop."* |
| **0:08–0:20** | Picture-in-picture (or brief workspace peek) shows the app being driven and captured at 1080p60 via `gpu-screen-recorder` (`h264_vaapi`) while `.socket2.sock` logs window/focus coordinates. | Corner monitor: Capture `< 70 MB PSS`, `< 2% CPU`. Stage 1 badge: `Capture (VA-API)`. | *"It records the app at 1080p60 on a hidden workspace using hardware VA-API—under 70 megabytes of RAM and 2 percent CPU—while logging exact focus coordinates for smooth zoom."* |
| **0:20–0:36** | Sequential pipeline indicator ticks through Stages 2 → 3 → 4 (`auto-editor` silence trim + `afftdn`/`loudnorm` → `whisper.cpp` local captions → FFmpeg dynamic `scale+crop` + `h264_vaapi` export). | Live cgroup `Peak PSS` stays strictly **`< 1.0 GB`** (e.g. `640–880 MB`), `MemoryMax=1024M`, desktop `PSI < 5%`. | *"Next, it runs strictly sequentially inside a 1-gig cgroup cap: trims dead air, cleans audio, generates local `whisper.cpp` captions, and renders smooth sub-pixel zooms—zero FFmpeg `zoompan` jitter, zero desktop lag."* |
| **0:36–0:48** | Export finishes (`final_h264_vaapi.mp4`). Floating `ApprovalCard` pops beside the avatar showing a 5-second video preview (crisp zoom + synced captions) and the drafted Bluesky + X post text. | Video preview plays with burned-in captions; badge shows `Official API · HITL Required · 0 browser bots`. | *"Here's the finished 1080p60 demo—zoomed, captioned, and attached to a launch draft. It never auto-posts and never scrapes your browser; it uses official APIs behind a mandatory approval card."* |
| **0:48–1:00** | Click **Approve & Publish** on `ApprovalCard`. Card flips to `Published (Bluesky + X)` with post URL; worker cgroup exits and RAM drops back to `0.00 MB` idle. | Live post confirmation + `0.00 MB PSS` idle return. Final card: `omarchy_bot /demo-studio`. | *"One click publishes via official APIs, the worker exits, and my laptop goes right back to zero megabytes idle. Try the open-source pipeline or join the PR-to-Video CI beta at the link below."* |

---

## 3. Split-Test Landing Page Copy (`/runtime` vs. `/demo-studio`)

Run both routes simultaneously for 14 days with identical layout, dark terminal aesthetic, embedded 60-second demo video above the fold, and one email/GitHub CTA. Let conversion rate (signups + pilot replies) decide which angle leads the YC application.

### Variant A: `/runtime` (Primary USP — Local Agent Hypervisor)

* **Hero Headline:**
  > **Run 5+ local AI agents in 0 MB idle RAM—without handing them your `~/.ssh` keys.**
* **Subheadline:**
  > `omarchy_bot` is a zero-idle Rust hypervisor (`systemd` + Tailscale for local agents) that sandboxes, budgets, and supervises Claude Code, Codex, `freebuff`, and custom plugins—with floating 1-click approvals instead of a 500 MB Electron dashboard.
* **3 Proof Bullets:**
  1. **0.00 MB idle, 10 ms cold-wake:** `systemd --user` socket activation + **0.47 MB PSS** awake Rust core—**101× lighter** than bare Node.js and **557× lighter** than a single blank Chromium tab.
  2. **Kernel-enforced safety, not prompt hope:** Every tool runs in rootless `bwrap` (**0.40 MB PSS**) + `cgroup v2` caps hiding `~/.ssh`, `~/.aws`, and cookies, with atomic token budgets, loop breakers, and 1-click Git worktree rollback.
  3. **Supervises *any* local CLI—even non-JSON TUIs:** Native `portable-pty` + `vt100` driver traps interactive modals (`Enter: take over`), parses live quotas, and cuts `freebuff` RAM by **58.85 MB PSS** out of the box.
* **Primary CTA:** `Install v0.1 + Run the Benchmark (GitHub)`
* **Secondary CTA:** `Request Team Control Plane Pilot ($20/seat)`

---

### Variant B: `/demo-studio` (Runner-Up / Pivot Wedge — Automated Video → Social)

* **Hero Headline:**
  > **One prompt. One zoomed, captioned 1080p60 product demo—in under 1 GB RAM.**
* **Subheadline:**
  > Stop clicking through Screen Studio, Descript, and 8-container Docker schedulers. `omarchy_bot` drives your app on a hidden workspace, edits and captions locally with VA-API + `whisper.cpp`, and pops a 1-click official-API publish card.
* **3 Proof Bullets:**
  1. **Zero-click Screen Studio for Linux & CI:** Hardware `h264_vaapi` capture (`< 70 MB PSS`, `< 2% CPU`), automatic silence removal, local `whisper.cpp` captions, and jitter-free dynamic zooms.
  2. **Built for 8 GB laptops and cheap CI runners:** Strict sequential pipeline inside a `1 GB` cgroup cap—no 16 GB Electron editors, no 4–8 GB idle Docker stacks, no desktop stutter.
  3. **Official APIs, mandatory human approval:** Queues Bluesky and X launch drafts behind a floating 1-click approval card with jittered `systemd.timer` scheduling—zero browser-bot bans, **0.00 MB** RAM between posts.
* **Primary CTA:** `Watch the 60s 1-Take Demo & Get Early Access`
* **Secondary CTA:** `Join the GitHub Actions PR-to-Video Beta`

---

### Split-Test Instrumentation (Minimal, Privacy-Clean)
Track 4 events across `/runtime` vs. `/demo-studio` (via Plausible/Umami or simple Cloudflare Worker logs):
1. `demo_play_50pct` (watched ≥30s of the 60s demo)
2. `github_click` (clicked through to repo/benchmark)
3. `waitlist_submit` (email + 1-line "what agent/workflow hurts most?" field)
4. `pilot_click` (clicked Team Control Plane or PR-to-Video CI beta)

---

## 4. Week-2 Distribution Playbook

> **Core Strategy: Benchmark First, Product Second.**  
> Developer communities ignore "yet another AI agent" pitches, but they *love* reproducible `/proc/<pid>/smaps_rollup` memory receipts and kernel-level engineering discoveries (like shaving 58.85 MB off `freebuff` by bypassing its npm wrapper). Lead every channel with verifiable numbers + runnable scripts; link the 60-second demo and landing pages as the natural payoff.

### Launch Sequence (Days 1–7)

| Day | Channel | Asset Led With | Goal |
|---|---|---|---|
| **Day 1 (Tue, 9:00 AM ET)** | **Show HN** + **GitHub** | Reproducible PSS Benchmark Repo + Demo A (`/runtime`) | Front-page engineering discussion, stars, harsh technical feedback |
| **Day 1 (Tue, 11:30 AM ET)** | **X (`#buildinpublic`)** | 60s Demo A video native upload + benchmark table screenshot | Viral developer shares + DM inbound from founders/devtools engineers |
| **Day 2 (Wed)** | **`r/omarchy`** | Native Quickshell zero-idle plugin + Demo A on 7.2 GiB Omarchy laptop | First 10–15 real daily-driver installs & bug reports |
| **Day 3 (Thu)** | **`r/openclaw`** | Technical post-mortem & PSS benchmark comparing socket-activated Rust + `bwrap` vs. always-on Node/V8 | Capture frustrated OpenClaw users hit by OOM leaks & `ClawBleed` |
| **Day 4 (Fri)** | **`r/LocalLLaMA`** | Running 5+ local agents + `freebuff` + `whisper.cpp` on a 7.2 GiB RAM laptop without OOM/PSI freezes | High-volume power-user feedback & waitlist signups |
| **Day 5 (Sat)** | **`r/selfhosted`** | Replacing 4–8 GB Docker social/agent stacks (Postiz/n8n/headless Chrome) with 0.00 MB idle `systemd.timer` + official APIs + Demo B (`/demo-studio`) | Test `/demo-studio` & self-hosted creator demand |
| **Day 6–7 (Sun–Mon)** | **X (`#buildinpublic`) + Direct Outreach** | 60s Demo B video (`/demo-studio`) + Week-1 numbers thread + DM 15 commenters for 15-min concierge onboarding | Convert 5–10 active installs & 3 paid pilot / LOI conversations |

---

### Channel-by-Channel Titles, Angles & Guardrails

#### 1. Show HN (Hacker News)
* **Title:** `Show HN: Omarchy-bot – Zero-idle Rust hypervisor for local AI agents (0 MB idle, bwrap)`
* **Alternate Benchmark-First Title:** `Measuring true PSS RAM of local AI agent stacks (0.47 MB Rust vs. 262 MB blank Chromium)`
* **Angle:** Pure systems engineering. Open with a 4-paragraph founder comment:
  1. Why you built it (7.2 GiB Ryzen laptop, OpenClaw V8 OOMs, unsandboxed `~/.ssh` access, blank Chromium eating 261.89 MB PSS).
  2. Exact methodology (`/proc/<pid>/smaps_rollup` PSS, `systemd --user` `LISTEN_FDS`, `bwrap --tmpfs /home --unshare-net`, `portable-pty` + `vt100`).
  3. The `freebuff` discovery (`-58.85 MB PSS` bypassing npm wrapper + trapping the `Enter: take over` modal).
  4. Honest limitations (Linux-first today, GNOME lacks `zwlr_layer_shell_v1`, macOS `launchd`+Seatbelt is next) + link to runnable `bench/run_bench.py`.
* **Guardrail:** Zero hype words ("revolutionary", "autonomous OS"). Reply fast and candidly to every systems critique.

#### 2. `r/openclaw`
* **Title:** `I measured true PSS RAM of Node/Chromium agent stacks vs. a 0 MB idle Rust + bwrap supervisor (reproducible scripts)`
* **Angle:** Empathetic, constructive engineering—not trash-talking. Acknowledge why people love OpenClaw's ecosystem, then show how `systemd` socket activation + `bwrap` (`0.40 MB`) + `cgroup v2` solves the three biggest pain points in the sub: daily memory leaks, exposed localhost port `18789` security risks, and runaway token burn. Emphasize that `omarchy_bot` can *supervise* existing CLI agents rather than forcing a rewrite.
* **Guardrail:** Don't dunk on maintainers; share the benchmark scripts so anyone can verify on their own box.

#### 3. `r/omarchy`
* **Title:** `Built a 0 MB idle Quickshell + Rust hypervisor for local AI agents on Omarchy (bwrap sandbox, floating HITL badges, VA-API demos)`
* **Angle:** Native Omarchy craftsmanship. Highlight that `BotClient.qml` connects lazily so `omarchy-botd` hibernates to `0.00 MB`, avatars only materialize when working or asking for 1-click approval (zero Clippy clutter, click-through Wayland input masks), and the VA-API Video Studio uses AMD/Intel hardware encoding smoothly on an 8 GB laptop.
* **Guardrail:** Include the 3-minute `install.sh` + clean `uninstall.sh` instructions and ask specifically for Quickshell/Hyprland edge-case reports.

#### 4. `r/LocalLLaMA`
* **Title:** `Running 5 local agents + freebuff + whisper.cpp on a 7.2 GiB RAM laptop without OOMs (0.47 MB Rust daemon, Linux PSI pause, -59 MB freebuff trick)`
* **Angle:** Constrained-hardware optimization. `r/LocalLLaMA` loves concrete RAM savings that leave more memory for local weights/KV cache. Lead with the PSS table (`0.00 MB` idle, `2.77 MB` combined daemon+`bwrap`+`tmux`, `-58.85 MB` direct `freebuff` binary trick, and `/proc/pressure/memory` PSI throttling so agents pause before swapping out your model).
* **Guardrail:** Highlight Ollama/OpenAI-compatible local endpoint support and cheap-model fallback.

#### 5. `r/selfhosted`
* **Title:** `Replaced a 4+ GB Docker agent/social stack with a 0 MB idle systemd-activated Rust daemon + official APIs`
* **Angle:** Anti-bloat self-hosting. Contrast Postiz's 6–9 Docker containers (4–8 GB idle RAM) and orphaned headless Chrome trees against a single user-scoped binary, SQLite WAL, jittered `systemd.timer` wakeups (`0.00 MB` between posts), and mandatory 1-click approval cards. Attach Demo B (`/demo-studio`) showing local VA-API demo creation `<1 GB` peak RAM.
* **Guardrail:** Explicitly note zero cloud lock-in, zero telemetry, `chmod 0600` Unix socket (zero open ports), and official APIs only.

#### 6. X (`#buildinpublic`)
* **Post 1 (Day 1 — `/runtime` Benchmark + Demo A):**
  - *Hook:* "A single blank Chromium tab eats 261.89 MB of real RAM. Most 'AI agent' desktops ship a full Electron app + unsandboxed shell access to `~/.ssh`. We built a Rust agent hypervisor that sits at **0.00 MB** idle, wakes in **10 ms**, and blocks prompt-injected `cat ~/.ssh` in **0.40 MB** of `bwrap`. 60-second uncut demo:"
  - *Attach:* Native 1080p60 Demo A video.
  - *Reply 1:* Screenshot of the `/proc/<pid>/smaps_rollup` PSS benchmark table + GitHub repo link.
  - *Reply 2:* The `freebuff` discovery (`-58.85 MB PSS` bypassing npm wrapper + trapping the `Enter: take over` modal).
* **Post 2 (Day 6 — `/demo-studio` Demo B):**
  - *Hook:* "One prompt → drives our app on a hidden workspace → VA-API 1080p60 capture → `auto-editor` + `whisper.cpp` captions → smooth zoomed export in `<1 GB` peak RAM → 1-click Bluesky/X official-API publish card. No Screen Studio, no Electron, no 8-container Docker stack. 1 take:"
  - *Attach:* Native 1080p60 Demo B video + `/demo-studio` link in reply.

---

### 14-Day Go / Pivot Kill-Number Scoreboard

| Metric | 14-Day Target (Go) | Measured | Decision Rule |
|---|---:|---:|---|
| GitHub Stars (benchmark + v0.1 repo) | **≥ 250** | `___` | Validates developer resonance of the zero-idle + `bwrap` message |
| Split-Test Waitlist Signups (`/runtime` + `/demo-studio`) | **≥ 150** | `___` | Lock YC application headline to whichever route converts higher |
| Active Real-Machine Installs | **≥ 15** | `___` | Proves `<3 min` install and daily retention beyond hype |
| Paid Pilot / LOI Commitments (Team Control Plane or PR-to-Video CI) | **≥ 3** | `___` | Proves commercial willingness-to-pay before building v1.0 |
