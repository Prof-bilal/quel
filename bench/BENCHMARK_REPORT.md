# `omarchy_bot` — Concept Benchmark & Live `freebuff` PTY Proof

> **Hardware Tested:** 7.2 GiB usable RAM, `Linux 7.2.15-4-omarchy` (x86_64)  
> **Metric:** Linux `/proc/<pid>/smaps_rollup` **PSS** (Proportional Set Size — true un-double-counted RAM) and **RSS** across full process trees.  
> **Reproducible Scripts:** [omarchy_botd_poc.rs](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/omarchy_botd_poc.rs), [run_bench.py](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/run_bench.py), [probe_freebuff.sh](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/probe_freebuff.sh), [test_live_host.sh](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/test_live_host.sh).

---

## 1. Real Measured Memory & Latency Comparison (This Machine)

| Component / Runtime | Measured PSS (MB) | Measured RSS (MB) | Processes | Key Finding |
|---|---:|---:|---:|---|
| **`omarchy_botd_poc` (Rust, idle / hibernated)** | **0.00 MB** | **0.00 MB** | **0** | Auto-hibernated cleanly on idle; **1.11 ms** ready, **10.16 ms** cold-wake → NDJSON `pong` |
| **`omarchy_botd_poc` (Rust, awake, 10 bot actors + UDS)** | **0.47 MB** | **2.27 MB** | **1** | **101× lighter** than minimal Node.js, **557× lighter** than 1 blank Chromium tab |
| **`bwrap` kernel sandbox (`~/.ssh` blocked, no-net)** | **0.40 MB** | **4.51 MB** | **2** | Verified `SSH_BLOCKED_OK` (`~/.ssh` completely invisible to sandboxed agent) |
| **`tmux` server (1 PTY session)** | **1.90 MB** | **6.40 MB** | **2** | Persistence + attach/watch layer for non-JSON CLI agents |
| **Python 3 minimal HTTP server** (Open Interpreter / browser-use floor) | **10.89 MB** | **19.70 MB** | **1** | Bare stdlib only (before LLM/Playwright/FastAPI imports) |
| **Node.js minimal HTTP server** (OpenClaw floor) | **47.48 MB** | **51.33 MB** | **1** | Bare `node` only (before gateway, session state, or skills) |
| **`freebuff` direct binary** (LIVE idle session) | **154.18 MB** | **191.97 MB** | **3** | Direct `~/.config/manicode/freebuff` — **saves ~59 MB PSS (-28%)** vs npm wrapper |
| **`freebuff` via `npm` wrapper** (LIVE idle session) | **213.03 MB** | **256.17 MB** | **4** | `node` wrapper alone wastes **59.93 MB PSS** sitting idle |
| **Chromium headless (1 blank `about:blank` tab)** | **261.89 MB** | **1,238.39 MB** | **13** | Floor for Electron dashboards & Playwright/browser-use per-agent browsers |

### Headline Ratios (Measured on This Hardware)
- **Zero-idle proof:** `omarchy_botd_poc` drops to **0.00 MB** when unused and wakes to answer an NDJSON request over Unix socket in **10.16 ms**.
- **Awake daemon + sandbox + PTY layer combined:** `0.47 + 0.40 + 1.90 = 2.77 MB PSS` — **94× lighter** than a single blank headless Chromium tab (**261.89 MB PSS**) and **17× lighter** than a bare Node.js HTTP server (**47.48 MB PSS**).

---

## 2. Live `freebuff` PTY Proof (No JSON Required)

We launched `freebuff` live inside a detached `tmux` PTY (120×40) and tested driving it without any JSON/API output.

### What Worked
1. **Direct-binary optimization discovered:** Running `~/.config/manicode/freebuff` directly instead of the npm `freebuff` wrapper cuts idle RAM from **213.03 MB → 154.18 MB PSS** (**-58.85 MB saved immediately**).
2. **Deterministic `IDLE` detection in 3 seconds:** The TUI reliably renders a clean prompt box:
   - Idle marker: `Enter a coding task or / for commands`
   - Status bar: `DeepSeek V4.1 Flash Efficient · <cwd> · /model to change · Chat: New chat`
   - Quota readout visible on screen: `2/5 hours remaining` (parseable for our usage-limit budget tracker!)
   - Ad banner clearly tagged: `Ad [Report 1]` (trivially masked out so ad text never triggers state transitions).
3. **Keystroke injection worked:** `tmux send-keys -l` + `Enter` cleanly submitted the prompt into the TUI.

### Critical Real-World Discovery (Why Our State Machine Matters)
When the prompt was submitted, `freebuff` immediately popped up an interactive modal (captured in [freebuff_working_4s.txt](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/results/freebuff_working_4s.txt)):
> `Limited access without a subscription allows one session across CLI and Desktop. Take over to stop the other session and use it here.`  
> `Enter: take over  Esc: back to draft`

**3 Engineering Rules Learned Directly From This Live Test:**
1. **Mandatory `WAITING_FOR_INPUT` state:** Regex-detect `Enter: take over` (and `(y/n)`, `Allow`, etc.) and surface a floating HITL approval badge — never blindly hit Enter and hijack the user's other active session!
2. **Per-tool concurrency semaphore (`max_concurrency = 1`):** Free-tier `freebuff` enforces 1 active session globally, so `omarchy-botd` must serialize `freebuff` jobs through a 1-slot queue in `freebuff.toml`.
3. **Hidden live state file:** `freebuff` writes `~/.config/manicode/freebuff-live-<pid>.json` while running — worth inspecting as an optional secondary signal alongside PTY screen state.
