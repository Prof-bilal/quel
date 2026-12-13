# `omarchy_bot` — Agent Creation, Lifecycle & Orchestration Specification

> **Document Scope:** Technical & UX specification for creating, configuring, supervising, and coordinating local AI agents in `omarchy_bot`.  
> **Parent Architecture:** [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md)  
> **Verified Local Benchmarks:** [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md)

---

## 0. Design Laws & Memory Invariants

Creating and running an agent in `omarchy_bot` must feel as effortless as OpenClaw or Grok Bot — **one sentence or two clicks** — while obeying strict low-RAM and least-privilege invariants verified on a 7.2 GiB Linux host (`Linux 7.2.15-4-omarchy`):

| Invariant | Target / Verified Value | Mechanism |
|---|---|---|
| **Daemon Idle RAM** | **0.00 MB PSS** *(verified)* | `systemd --user` socket activation (`omarchy-botd.socket` on `/run/user/$UID/omarchy-bot.sock`, `0600`); auto-hibernate after 5–10 min idle. |
| **Cold-Wake Latency** | **10.16 ms** *(verified PoC)* | Socket activation passes FD 3 (`LISTEN_FDS`); UI connects lazily only on hotkey, timer, or active task. |
| **Idle Actor Footprint (Awake)** | **~500 B – 2 KB** per actor | Compact Rust `AgentHandle` + `Arc<AgentConfig>` in `omarchy-botd`; prompts, history, and embeddings stay in SQLite WAL until `THINKING`. |
| **Sandbox & PTY Overhead** | **0.40 MB** (`bwrap`) + **1.90 MB** (`tmux`) *(verified)* | Transient `systemd-run --user --scope` cgroup v2 caps + `bwrap` secret masking (`~/.ssh`, `~/.aws`, `.env`, browser cookies invisible). |
| **Canonical Source of Truth** | **1 TOML file per agent** | Every creation path (natural language, QML drawer, or hand-edit) compiles to `~/.config/omarchy-bot/agents/<slug>.toml`. Zero hidden opaque state. |
| **Default UI Occlusion** | **0 floating windows at idle** | Compact `StatusPill.qml` when idle; `96×96` floating avatars materialize only when an agent is working or waiting for HITL approval. |

---

## 1. Three Effortless Ways to Create an Agent

All three creation paths produce the **exact same canonical artifact**: a validated `~/.config/omarchy-bot/agents/<slug>.toml` file, an indexed row in the SQLite blackboard (`bots` table), and (if scheduled or path-triggered) a managed `systemd --user` unit (`omarchy-bot-agent-<slug>.timer` / `.path`) so the daemon stays at **0.00 MB RAM** between runs.

```mermaid
flowchart LR
    NL["1. Natural-Language Builder<br/>1 sentence in ChatPopup / CLI"] --> COMP["Agent Compiler<br/>(builder.rs)"]
    UI["2. QML Create-Agent Drawer<br/>2 clicks from Starter Templates"] --> COMP
    TOML["3. Declarative TOML<br/>~/.config/omarchy-bot/agents/&lt;slug&gt;.toml"] --> VAL["Schema & Safety Validator<br/>(guards.rs)"]
    COMP -->|"Preview & Confirm Card"| VAL
    VAL -->|"Atomic Write + Reload"| DISK["&lt;slug&gt;.toml + SQLite row"]
    VAL -->|"If cron / path trigger"| SYSD["systemd --user<br/>.timer / .path (0 MB idle)"]
```

---

### 1A. One-Sentence Natural-Language Builder

**Entry Points:**
- Global hotkey (`Super+Shift+A`) → `ChatPopup.qml` → type `/new <sentence>` or plain natural language.
- CLI: `omarchy-bot new "Create a bot that runs freebuff on my repo every evening and summarizes changes"`.

#### End-to-End UX Flow
1. **Lazy Wake:** Pressing the hotkey opens `ChatPopup.qml` and connects lazily to `/run/user/$UID/omarchy-bot.sock`, waking `omarchy-botd` in ~10 ms.
2. **Intent Compilation (`builder.rs`):** The built-in meta-compiler sends the user's sentence + a compact local catalog (installed TTY profiles like `freebuff`, active Hyprland CWD/git repo, available starter templates, and capability schema — **< 1,800 tokens total**) to the user's default LLM with strict structured-output JSON schema.
3. **Deterministic Safety Normalization:** Before showing anything to the user, `guards.rs` clamps the draft:
   - Strips any unrequested write paths, forces `net = "none"` unless web/API is needed, and enables `git_worktree = true` for any code-editing agent.
   - Injects `max_concurrency = 1` automatically when `runtime.profile = "freebuff"` (enforced by live `freebuff` free-tier testing).
   - Assigns safe default 3-tier budgets (e.g., `50_000` tokens/day, 80% cheap-model fallback).
4. **One-Card Review & Confirm (`ApprovalCard.qml` / CLI Diff):**
   The user never edits raw TOML unless they click **"Edit TOML"**. Instead, a compact summary card appears:

   ```text
   ┌──────────────────────────────────────────────────────────────┐
   │  NEW AGENT: evening-freebuff-reviewer                        │
   │  Runtime:   PTY → freebuff (direct binary, ~154 MB active)   │
   │             Summary LLM → cheap-fallback (DeepSeek/Flash)    │
   │  Schedule:  Daily 19:00 (+0–10m jitter) via systemd.timer    │
   │  Scope:     ~/Documents/agent-lean (Git worktree, no ~/.ssh) │
   │  Approvals: Ask before taking over freebuff session or merge │
   │  Budget:    50k tokens/day • 1 concurrent freebuff session   │
   │                                                              │
   │  [ Create & Enable ]   [ Customize in Drawer ]   [ Cancel ]  │
   └──────────────────────────────────────────────────────────────┘
   ```

5. **Commit:** Clicking **Create & Enable** writes `~/.config/omarchy-bot/agents/evening-freebuff-reviewer.toml`, inserts the row into SQLite, installs + enables `omarchy-bot-agent-evening-freebuff-reviewer.timer`, and immediately lets `omarchy-botd` return to idle hibernation.

**Hard Security Rule:** High-risk capabilities (outbound social posting, `net = "full"`, shell writes outside the workspace, or Tier 2–3 GUI input) are **never** silently granted by the NL builder; they render with an amber warning badge and require an explicit checkbox toggle before creation.

---

### 1B. Lightweight QML Create-Agent Drawer (`CreateAgentDrawer.qml`)

Designed for zero-friction visual creation without Electron or a browser dashboard:
- **Zero Idle Cost:** Wrapped in `Loader { active: drawerOpen }` inside the Quickshell plugin. When closed, its QML item tree is destroyed (**0 bytes**). When open, incremental RAM is **< 8 MB**.
- **Wayland Ergonomics:** `WlrLayer.Top`, `WlrKeyboardFocus.OnDemand`, `HyprlandFocusGrab` (`onCleared: drawerOpen = false`) for instant click-outside or `Esc` dismissal, full keyboard navigation (`Tab` / `Enter`).
- **3 Compact Panes (fits 520×620 px):**
  1. **Template & Identity:** Pick a starter template (*Coder/Freebuff*, *Video Producer*, *Social Publisher*, *Deep Researcher*, *Desktop Operator*, or *Blank*), set name/slug, icon glyph, and Omarchy theme accent color.
  2. **Brain & Trigger:** Choose runtime backend (`Cloud LLM`, `Local Ollama`, or `PTY CLI` profile dropdown) and trigger (`Manual/Hotkey`, `Schedule (systemd.timer)`, `File/Window Event`).
  3. **Boundaries & Budget:** Toggle workspace path, network mode (`Off` / `Allowlist` / `Full`), HITL approval level (`Mutating Actions` default), and daily token cap slider.
- **Live Resource Badge:** Footer displays exact projected footprint before saving:
  `Idle: 0.00 MB • Actor: ~1.2 KB • Active Tool Peak: ~154 MB (freebuff direct)`.

---

### 1C. Declarative TOML (`~/.config/omarchy-bot/agents/<slug>.toml`)

Power users, dotfiles managers, and git-synced setups can author or edit agents directly as plain TOML.

#### Validation & Reload Semantics
- **Awake daemon:** Watches `~/.config/omarchy-bot/agents/` via `inotify`; invalid TOML is rejected with a desktop notification and never overwrites the last-good in-memory config.
- **Hibernated daemon (0 MB):** Zero background watcher. Running `omarchy-bot apply` (or waking the daemon via hotkey/timer) reconciles modified TOML files against SQLite and `systemd --user` timers in < 5 ms.
- **CLI helpers:** `omarchy-bot validate <slug>.toml`, `omarchy-bot apply`, `omarchy-bot list`, `omarchy-bot export <slug>`.

#### Full Annotated Schema Example

```toml
# ~/.config/omarchy-bot/agents/evening-freebuff-reviewer.toml
schema_version = 1

[agent]
slug = "evening-freebuff-reviewer"
name = "Evening Freebuff Reviewer"
description = "Runs freebuff on the repo every evening, reviews diffs, and posts a concise summary."
enabled = true
system_prompt = """
You supervise a coding pass on the target Git repository.
1. Inspect recent commits and open TODOs.
2. Delegate focused fixes to the freebuff PTY session inside the isolated Git worktree.
3. Produce a concise bullet summary of verified changes and test results.
Never push or merge without human approval.
"""

[avatar]
icon = "nf-md-robot_happy_outline"      # Nerd Font glyph or local SVG path
color = "accent"                        # "accent" | "blue" | "amber" | "green" | "#hex"
materialize = "on_activity"             # "on_activity" (default) | "always" | "never"

[runtime]
kind = "pty_cli"                        # "llm_api" | "local_llm" | "pty_cli"
# For kind = "pty_cli":
tty_profile = "freebuff"                # Loads ~/.config/omarchy-bot/tty-profiles/freebuff.toml
# Companion LLM used by the actor for planning & summarizing PTY output:
supervisor_provider = "deepseek"        # "anthropic" | "openai" | "gemini" | "grok" | "deepseek" | "ollama"
supervisor_model = "deepseek-chat"
fallback_model = "gemini-2.5-flash"     # Auto-used at 80% daily budget or HTTP 429
max_context_tokens = 16000              # Hard cap to prevent unbounded session growth
temperature = 0.2

[triggers]
hotkey = "SUPER+SHIFT+F"                # Optional Hyprland bind synced on `omarchy-bot apply`
allow_a2a = true                        # Can be invoked by Supervisor/Router or peer agents

[[triggers.schedule]]
# Compiles to ~/.config/systemd/user/omarchy-bot-agent-evening-freebuff-reviewer.timer
on_calendar = "*-*-* 19:00:00"
randomized_delay_sec = 600              # 0–10 min jitter
persistent = true                       # Catch up missed runs after sleep
stale_skip_after_sec = 14400            # Skip if missed by > 4 hours
prompt = "Review today's commits, run freebuff on pending issues, and summarize changes."

# Optional event triggers (compile to systemd.path when hibernated, or .socket2 filter when awake)
# [[triggers.file_watch]]
# path = "~/Documents/agent-lean/TODO.md"
# events = ["modify"]
# debounce_sec = 30

[memory]
namespace = "agent:evening-freebuff-reviewer"
shared_read = ["repo:agent-lean"]       # Read-only access to shared project facts
shared_write = []                       # Explicit opt-in for writing shared blackboard facts
fts5_enabled = true                     # SQLite FTS5 keyword recall
vec_enabled = true                      # sqlite-vec semantic recall (~200 KB ext)
max_working_messages = 40               # Rolling window; older turns summarized & archived
ephemeral_ttl_hours = 24                # Auto-prune raw tool logs; screenshots dropped immediately

[capabilities]
fs_read = ["~/Documents/agent-lean"]
fs_write = ["~/Documents/agent-lean"]   # Always isolated via Git worktree when git_worktree = true
git_worktree = true                     # Isolated branch + 1-click rollback
trash_instead_of_rm = true              # Enforce trash-cli for deletions
net = "none"                            # "none" | "allowlist" | "full" (LLM API handled by daemon)
net_allowlist = []                      # Used only when net = "allowlist"
tools = ["git.status", "git.diff", "tty.freebuff", "notify.summary"]
mcp_servers = []                        # Lazy-loaded schemas only for listed servers
pc_control_tier = 0                     # 0=CLI/D-Bus, 1=Hyprland IPC, 2=AT-SPI2/wtype, 3=Cropped grim+VLM
approval_policy = "hitl_mutating"       # "auto" | "hitl_mutating" | "hitl_always"
require_approval_for = ["git.merge", "tty.takeover", "outbound.post"]

[budgets]
# Tier 1: Atomic SQLite LLM token caps
daily_tokens = 50000
monthly_tokens = 1000000
soft_warning_pct = 80                   # Emits warning + switches to fallback_model
hard_stop_pct = 100                     # Transitions to PAUSED_BUDGET

# Tier 2: Platform / external action rate buckets
max_external_actions_per_day = 0        # No outbound social/webhook posts
min_action_spacing_sec = 1200

# Tier 3: OS Resource & Concurrency cgroup v2 caps
max_concurrency = 1                     # Enforced globally for freebuff free tier
memory_high_mb = 384
memory_max_mb = 512
cpu_quota_pct = 150
tasks_max = 64
pause_on_psi_full_avg10 = 5.0           # Auto-pause if Linux memory PSI full avg10 > 5%

[coordination]
role = "specialist"                     # "supervisor" | "specialist"
can_delegate_to = []                    # Explicit allowlist of peer slugs
max_delegation_depth = 2
lease_ttl_sec = 300                     # Exclusive file/repo lease TTL with heartbeat
```

---

## 2. Agent Anatomy & Memory-Budgeted Runtime Model

### How Idle Actors Stay Within ~500 B – 2 KB

In Node/Python frameworks (OpenClaw, CrewAI, LangGraph), each agent holds an interpreter heap, duplicated SDK clients, and unbounded JSON history. In `omarchy-botd`, an idle actor is a tiny Rust struct stored in a `HashMap<AgentId, AgentHandle>`:

```rust
// ~480–1,600 bytes heap total per idle actor (config Arc-shared, zero buffered history)
pub struct AgentHandle {
    pub id: u32,
    pub slug: CompactString,              // ~24 B inline
    pub state: AgentState,                // 1–8 B enum
    pub config: Arc<AgentConfig>,         // ~320–900 B immutable TOML snapshot
    pub active_task_id: Option<u64>,      // 16 B
    pub active_lease_id: Option<u64>,     // 16 B
    pub tokens_today: AtomicU64,          // 8 B (mirrored atomically to SQLite)
    pub loop_ring: [(u64, u16); 4],       // 40 B recent (tool+args_hash, err_code)
    pub last_transition_ms: u64,          // 8 B
    pub cmd_tx: mpsc::Sender<ActorCmd>,   // 24 B (channel created lazily on wake)
}
```

- **When `DORMANT` (daemon hibernated):** **0 B RAM** (serialized in TOML + SQLite on disk).
- **When `IDLE` (daemon awake for another bot):** **~500 B – 2 KB RAM** (no Tokio task spawned until a message arrives, no open HTTP connections, no loaded MCP tool JSON, no chat history in RAM).
- **When `THINKING` / `TOOL_RUNNING`:** Streams context from SQLite WAL (`max_working_messages`), borrows the daemon's single shared `reqwest` HTTP/2 + TLS pool, and spawns heavy tools only inside transient cgroup v2 + `bwrap` scopes.

---

### Core Anatomy Components

#### 1. Identity & Avatar
- **`slug`:** Unique lowercase identifier (`[a-z0-9-]`), used for TOML filename, SQLite partition key, `systemd` unit names, and Git worktree branches (`bot/<slug>/<task_id>`).
- **Avatar Materialization:** `OmarchyBotOverlay.qml` creates a `96×96` `PanelWindow` (`~72–290 KB` raw `ARGB8888` buffer) **only** when the actor enters `THINKING`, `TOOL_RUNNING`, `WAITING_FOR_INPUT`, `PAUSED_*`, or `ERROR` (unless `materialize = "always"`). When the actor returns to `IDLE`, the window is destroyed after a 3-second settle animation.

#### 2. Runtime Backends (3 Uniform Drivers)

| Backend (`runtime.kind`) | Transport & Sharing | Typical Active Footprint | Best For |
|---|---|---|---|
| **`llm_api`** | Single daemon-wide `reqwest` HTTP/2 + TLS pool; provider-agnostic (Anthropic, OpenAI, Gemini, Grok, DeepSeek). | ~1–4 MB incremental | Planning, summarization, social drafting, research synthesis, cheap-model fallback. |
| **`local_llm`** | Local `ollama` or `llama.cpp` HTTP endpoint; gated by global LLM semaphore (`max = 1`) + PSI check (`avg10 < 5%`). | Model-dependent (user-managed) | Private/offline tasks when RAM headroom allows. |
| **`pty_cli`** | `portable-pty` + `vt100` (120×40 grid) + optional `tmux` persistence (`1.90 MB` PSS) + `~/.config/omarchy-bot/tty-profiles/<tool>.toml`. | ~1–3 MB driver + child binary (e.g., `154.18 MB` direct `freebuff`) | Driving non-JSON TUI coding agents (`freebuff`, Claude Code, Codex) with ad-row masking, live quota scraping, and `WAITING_FOR_INPUT` modal detection. |

> **Verified `freebuff` Optimization:** `profiles/freebuff.toml` launches `~/.config/manicode/freebuff` directly rather than the `npm` wrapper — saving **58.85 MB PSS (-28%)** immediately — masks `Ad \[Report` rows, scrapes `(\d+)/(\d+) hours remaining` into `guards.rs`, enforces `max_concurrency = 1`, and pauses on `Enter: take over` modals rather than hijacking another active session. Clicking **"Watch"** on the avatar spawns `foot -e tmux attach` on demand.

#### 3. Triggers (Zero-Idle Preserving)
- **Hotkey:** `omarchy-bot apply` writes a clean include snippet (`~/.config/hypr/omarchy-bot-binds.conf`) mapping hotkeys to `omarchy-bot wake <slug>`.
- **Cron (`systemd.timer`):** Each `[[triggers.schedule]]` generates a user timer (`OnCalendar`, `RandomizedDelaySec`, `Persistent=true`) calling `omarchy-bot run <slug> --trigger=schedule`. Between ticks, `omarchy-botd` stays at **0.00 MB**.
- **File Events (`systemd.path` / `inotify`):** Compiles to a `systemd.path` unit so watching a file does not pin `omarchy-botd` in memory.
- **Window / Workspace Events:** Subscribed via Hyprland `.socket2.sock` (`activewindowv2>>`, `workspacev2>>`) only when the daemon is already awake or a user explicitly enables an active desktop watcher.

#### 4. Scoped Memory (Single-Writer SQLite WAL + FTS5 + `sqlite-vec`)
- **Single-Writer Serialization:** All actors submit writes over `tokio::sync::mpsc` to `blackboard.rs` — eliminating `SQLITE_BUSY` lock storms under 10–50 concurrent actors.
- **Strict Namespacing:** Every row in `messages`, `facts`, and `embeddings` is tagged with `namespace` (`agent:<slug>` or `shared:<name>`). Read queries filter strictly by `agent.memory.namespace` ∪ `agent.memory.shared_read`.
- **Bounded Growth:** Sliding working window (`max_working_messages`) + periodic rolling summary; raw Base64 PNG frames from Tier 3 vision are dropped immediately after step verification (never persisted to SQLite).

#### 5. Least-Privilege Capabilities (`bwrap` + Landlock + Polkit)
- **Deny-by-Default:** An agent with empty `capabilities` can only converse with its LLM and read/write its own SQLite namespace.
- **Kernel Isolation:** File/shell tools execute inside `systemd-run --user --scope` + `bwrap` (`0.40 MB PSS`), mounting `/` read-only, masking `$HOME` with `--tmpfs /home`, and bind-mounting **only** `fs_read` (`--ro-bind`) and `fs_write` (`--bind`). `~/.ssh`, `~/.aws`, `.env`, and browser profile cookies are structurally unreachable.
- **Privilege Escalation:** Never uses passwordless `sudo`; privileged OS actions route through Polkit + inline `ApprovalCard.qml`.
- **Lazy MCP Schemas:** Only MCP servers listed in `capabilities.mcp_servers` have their tool schemas loaded on demand per task (avoiding 30k–140k token `tools/list` prompt bloat).

#### 6. Per-Agent 3-Tier Atomic Budgets (`guards.rs`)
1. **Tier 1 — LLM Token Caps:** Atomic SQLite `UPDATE budget_counters` per request. Hitting `soft_warning_pct` (80%) emits `guard_tripped` (`level: "warn"`) and switches to `fallback_model`. Hitting `hard_stop_pct` (100%) transitions the actor to `PAUSED_BUDGET`.
2. **Tier 2 — Platform Action Rate Buckets:** Token-bucket limits per external platform (e.g., X/LinkedIn posts/day + minimum 20–90 min spacing; replies/DMs/likes disabled by default).
3. **Tier 3 — OS Resource & Concurrency Semaphores:** Per-tool concurrency caps (e.g., `freebuff = 1`, `chromium = 1`, heavy local tools `= 2–3`), cgroup v2 `MemoryHigh`/`MemoryMax`/`CPUQuota`, plus **Linux PSI Guard** (`memory PSI full avg10 > 5%` pauses non-critical actors so Hyprland never stutters).

---

## 3. Agent Lifecycle State Machine & NDJSON Socket Protocol

### 3A. Lifecycle State Machine

```mermaid
stateDiagram-v2
    [*] --> DORMANT : Daemon hibernated (0.00 MB)
    DORMANT --> IDLE : Socket wake / hotkey / systemd.timer (~10 ms)
    IDLE --> DORMANT : 5–10m global idle (auto-hibernate)

    IDLE --> THINKING : Prompt / Trigger / A2A Handoff
    THINKING --> TOOL_RUNNING : Tool call / PTY send / MCP call
    THINKING --> WAITING_FOR_INPUT : Clarifying question or HITL plan approval
    THINKING --> IDLE : Final answer / task completed

    TOOL_RUNNING --> THINKING : Tool output verified
    TOOL_RUNNING --> WAITING_FOR_INPUT : HITL ApprovalCard / PTY modal (e.g. freebuff takeover)
    TOOL_RUNNING --> PAUSED_LOOP : 3× identical (tool, args, err) or A→B→A cycle
    TOOL_RUNNING --> PAUSED_BUDGET : 100% token cap / rate bucket / PSI > 5%
    TOOL_RUNNING --> ERROR : Unrecoverable crash / sandbox violation

    WAITING_FOR_INPUT --> TOOL_RUNNING : User approves (Approve / Take Over)
    WAITING_FOR_INPUT --> THINKING : User replies or denies with feedback
    WAITING_FOR_INPUT --> IDLE : User cancels task

    PAUSED_LOOP --> THINKING : User resets / adjusts prompt
    PAUSED_LOOP --> IDLE : User aborts + rollback
    PAUSED_BUDGET --> THINKING : User grants budget override or next day reset
    PAUSED_BUDGET --> IDLE : User aborts

    ERROR --> IDLE : User acknowledges / auto-cleanup + lease release
```

#### State Behavior & UI Mapping

| State | Avatar Visible? | Avatar Micro-Indicator | Active Resources | Exit / Recovery |
|---|---|---|---|---|
| `DORMANT` | No (`StatusPill` only) | None | **0.00 MB** (daemon exited) | Socket wake via hotkey, timer, or CLI |
| `IDLE` | No (unless `always`) | None | **~500 B–2 KB** actor struct | New prompt/trigger, or auto-hibernate to `DORMANT` |
| `THINKING` | Yes (`96×96`) | Pulsing accent ring | Shared HTTP/2 stream | Emits `chat_delta`, invokes tool, or completes |
| `TOOL_RUNNING` | Yes (`96×96`) | Tool icon badge (e.g., terminal, camera, git) | Transient cgroup + `bwrap` / PTY | Returns output to `THINKING` or triggers guard |
| `WAITING_FOR_INPUT` | Yes (`96×96` + card) | Amber badge + `ApprovalCard.qml` | Paused (zero LLM spend; PTY held) | User clicks Approve / Deny / Reply / Cancel |
| `PAUSED_LOOP` | Yes (`96×96`) | Red loop badge | Frozen; leases held until abort/TTL | User edits instructions or aborts (1-click rollback) |
| `PAUSED_BUDGET` | Yes (`96×96`) | Red gauge badge | Frozen; zero further API/tool calls | User grants one-time override or waits for reset |
| `ERROR` | Yes (`96×96`) | Red exclamation badge | Tool scope torn down; leases released | Error summary shown; returns to `IDLE` on ack |

---

### 3B. Compositor-Agnostic NDJSON Protocol (`/run/user/$UID/omarchy-bot.sock`)

- **Transport:** Unix Domain Socket (`chmod 0600`, `SO_PEERCRED` verified to same `$UID`), newline-delimited UTF-8 JSON (`\n` terminated). Never binds TCP or `0.0.0.0`.
- **Lazy Client Rule:** UI clients (`BotClient.qml`) open a connection only when the user opens `ChatPopup` / `CreateAgentDrawer` or when the daemon notifies via a lightweight `systemd`/D-Bus wakeup signal that an agent became active. When all agents return to `IDLE`, clients close the socket cleanly so `omarchy-botd` can auto-hibernate to `0.00 MB`.
- **Common Envelope:** Every daemon-to-client event carries `v` (protocol version `1`), `ts` (RFC3339 ms), `seq` (monotonic uint64), `type`, `bot_id` (slug), `task_id` (nullable), and `payload`.

#### Daemon → UI Event Reference (Exact Wire Examples)

1. **State Transition (`agent_state_changed`)**
```json
{"v":1,"ts":"2026-12-11T19:00:12.104Z","seq":41,"type":"agent_state_changed","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"from":"IDLE","to":"THINKING","reason":"schedule_trigger","avatar":{"icon":"nf-md-robot_happy_outline","color":"accent","badge":"pulse"}}}
```

2. **Streaming Chat Output (`chat_delta`)**
```json
{"v":1,"ts":"2026-12-11T19:00:13.420Z","seq":42,"type":"chat_delta","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"delta":"Found 3 new commits since yesterday. Launching freebuff in isolated worktree...","done":false}}
```

3. **Tool Lifecycle (`tool_started` / `tool_finished`)**
```json
{"v":1,"ts":"2026-12-11T19:00:14.005Z","seq":43,"type":"tool_started","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"tool":"tty.freebuff","worktree":"bot/evening-freebuff-reviewer/tsk_01JFM9A","watchable":true,"cgroup_scope":"omarchy-bot-tsk_01JFM9A.scope"}}
{"v":1,"ts":"2026-12-11T19:01:42.811Z","seq":55,"type":"tool_finished","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"tool":"tty.freebuff","ok":true,"duration_ms":88806,"summary":"Modified 2 files (+41/-9); cargo test passed"}}
```

4. **PTY Interactive Modal (`tty_waiting` — Live `freebuff` Session-Conflict Example)**
```json
{"v":1,"ts":"2026-12-11T19:00:18.210Z","seq":44,"type":"tty_waiting","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"approval_id":"apr_9912","profile":"freebuff","matched_rule":"session_conflict_modal","prompt_excerpt":"Limited access without a subscription allows one session across CLI and Desktop. Take over to stop the other session and use it here.","actions":[{"id":"takeover","label":"Take Over Session","keys":"\r","style":"warning"},{"id":"cancel","label":"Keep Other Session","keys":"\u001b","style":"secondary"}],"watch_cmd":"foot -e tmux attach -t ob_tsk_01JFM9A"}}
```

5. **HITL Approval Request (`approval_request` — Git Merge / Outbound Post / Destructive Action)**
```json
{"v":1,"ts":"2026-12-11T19:01:44.010Z","seq":56,"type":"approval_request","bot_id":"evening-freebuff-reviewer","task_id":"tsk_01JFM9A","payload":{"approval_id":"apr_9913","kind":"git.merge","title":"Merge worktree changes into main?","summary":"2 files changed (+41/-9), tests passing.","diff_ref":"git diff main..bot/evening-freebuff-reviewer/tsk_01JFM9A","risk":"medium","actions":["approve","deny","rollback"]}}
```

6. **Control-Plane Guard Tripped (`guard_tripped` — Loop / Budget / PSI)**
```json
{"v":1,"ts":"2026-12-11T19:02:10.500Z","seq":58,"type":"guard_tripped","bot_id":"deep-researcher","task_id":"tsk_01JFM9B","payload":{"guard":"loop_breaker","level":"pause","new_state":"PAUSED_LOOP","detail":"3 consecutive identical calls to web.fetch(403) on example.com","can_override":false}}
{"v":1,"ts":"2026-12-11T19:03:00.000Z","seq":59,"type":"guard_tripped","bot_id":"social-publisher","task_id":"tsk_01JFM9C","payload":{"guard":"token_budget","level":"warn","used":40200,"limit":50000,"action":"switched_to_fallback_model","fallback_model":"gemini-2.5-flash"}}
```

7. **Agent Error (`agent_error`), Metrics (`bot_metrics`), and Auto-Hibernate (`daemon_hibernating`)**
```json
{"v":1,"ts":"2026-12-11T19:04:12.002Z","seq":60,"type":"agent_error","bot_id":"video-producer","task_id":"tsk_01JFM9D","payload":{"code":"VAAPI_DEVICE_BUSY","message":"gpu-screen-recorder exited with code 1; /dev/dri/renderD128 busy","recoverable":true,"leases_released":true}}
{"v":1,"ts":"2026-12-11T19:05:00.000Z","seq":61,"type":"bot_metrics","bot_id":"_daemon","task_id":null,"payload":{"daemon_pss_mb":14.2,"active_actors":1,"idle_actors":4,"psi_mem_full_avg10":0.4,"freebuff_quota_hours":"2/5"}}
{"v":1,"ts":"2026-12-11T19:15:00.000Z","seq":62,"type":"daemon_hibernating","bot_id":"_daemon","task_id":null,"payload":{"idle_secs":600,"next_scheduled_wake":"2026-12-12T19:00:00Z"}}
```

#### UI / CLI → Daemon Command Examples
```json
{"v":1,"cmd":"create_agent_nl","prompt":"Create a bot that runs freebuff on my repo every evening and summarizes changes","cwd":"/home/abullah/Documents/agent-lean"}
{"v":1,"cmd":"confirm_agent","draft_id":"drf_7721","enable_timer":true}
{"v":1,"cmd":"send_prompt","bot_id":"evening-freebuff-reviewer","text":"Focus only on daemon/src/guards.rs tonight"}
{"v":1,"cmd":"approval_decision","approval_id":"apr_9912","decision":"cancel"}
{"v":1,"cmd":"rollback_task","task_id":"tsk_01JFM9A"}
{"v":1,"cmd":"watch_tty","task_id":"tsk_01JFM9A"}
```

---

## 4. Multi-Agent Coordination

`omarchy_bot` coordinates multiple specialist agents inside the **same single Rust daemon** — no message broker containers, no Redis, no inter-process HTTP overhead.

```mermaid
sequenceDiagram
    participant U as User (Hotkey / ChatPopup)
    participant S as Supervisor / Router (router.rs)
    participant G as Guards & Leases (guards.rs)
    participant V as video-producer
    participant P as social-publisher
    participant UI as ApprovalCard.qml

    U->>S: "Record workspace 2 demo & draft X/LinkedIn launch post"
    S->>G: Check budgets, PSI (<5%), acquire lease(ws:2)
    G-->>S: Lease granted (TTL 300s)
    S->>V: A2A Handoff (task_id, depth=1, stage=1..4)
    V-->>S: Artifact manifest (clip.mp4, transcript.srt, sha256)
    S->>G: Release lease(ws:2), check social rate bucket
    S->>P: A2A Handoff (artifact_ref, draft_only=true)
    P->>UI: approval_request (preview copy + clip thumbnail)
    UI-->>P: User clicks Approve (or Schedule)
    P-->>U: Queued in SQLite posts + systemd.timer
```

### 4A. Supervisor / Router (`router.rs`)
- **Single Entrypoint:** When the user sends a multi-step prompt without naming a specific bot, `router.rs` decomposes the request into a bounded execution DAG (max depth `<= 3`, max fan-out `<= 4` lightweight actors, strictly sequential for heavy local actuators like Video Studio or `freebuff`).
- **Pre-Flight Admission Control:** Before dispatching to any specialist, `router.rs` verifies capability match, remaining Tier 1–2 budgets, tool concurrency semaphore availability, and Linux PSI headroom.
- **No Unbounded Delegation:** Every handoff increments `delegation_depth` and appends `bot_id` to `call_chain`. Any cycle (`A -> B -> A`) or depth overflow immediately trips `guards.rs` → `PAUSED_LOOP`.

### 4B. A2A Handoff Protocol
Agents never pass raw megabyte blobs or full chat transcripts to each other. Handoffs are compact typed rows in the SQLite `tasks` table using **Optimistic Concurrency Control**:

```sql
UPDATE tasks
   SET status = 'assigned', assignee_bot = ?, version = version + 1, updated_at = ?
 WHERE id = ? AND version = ?;
```

A handoff envelope contains only:
- `parent_task_id`, `from_bot`, `to_bot`, `delegation_depth`, `call_chain`
- `objective` (concise task brief, ≤ 2 KB)
- `artifact_refs` (array of `{ path, sha256, mime, bytes }` — e.g., exported `.mp4`, `.srt`, or Git worktree branch ref)
- `return_schema` (expected JSON fields for the parent to resume cleanly)

### 4C. TTL File & Resource Leases (`guards.rs`)
To prevent two agents from editing the same file, fighting over the same Git repo, or recording the same Hyprland workspace simultaneously, `guards.rs` enforces SQLite-backed leases:

| Field | Semantics |
|---|---|
| `resource_key` | Canonicalized path (`fs:/home/abullah/Documents/agent-lean/src/main.rs`), repo (`git:/home/abullah/Documents/agent-lean`), or desktop resource (`hypr:workspace:2`, `tool:freebuff`). |
| `mode` | `exclusive` (writes/PTY/recording) or `shared` (concurrent readers). |
| `holder_bot_id` / `task_id` | Owning actor and task. |
| `expires_at` | Default `now + 300s`; automatically renewed via actor heartbeat while `TOOL_RUNNING`. |

- **Contention Handling:** If Bot B requests an `exclusive` lease held by Bot A, Bot B waits up to a short timeout (15s) or yields to the task queue — never silently overwriting Bot A's edits.
- **Crash & Hibernate Safety:** Expired leases are reaped automatically on any acquire call; daemon crash or graceful error releases all held leases immediately.

### 4D. Git-Worktree Isolation & 1-Click Rollback (`sandbox.rs`)
Every agent with `capabilities.git_worktree = true` **never** mutates the user's live working tree directly:

1. **Isolated Checkout:** On task start, `sandbox.rs` creates `.omarchy-worktrees/<slug>-<task_id>` checked out on branch `bot/<slug>/<task_id>` from `HEAD`. The `bwrap` sandbox bind-mounts *only* that worktree as writable.
2. **Verification & Diff Preview:** After the agent finishes (and runs tests inside the worktree), `omarchy-botd` computes `git diff --stat` and surfaces `ApprovalCard.qml` (or `omarchy-bot diff <task_id>`).
3. **1-Click Merge:** Fast-forwards or squashes `bot/<slug>/<task_id>` into the user's branch, then removes the worktree.
4. **1-Click Rollback (< 50 ms):** Clicking **Rollback** (or `omarchy-bot rollback <task_id>`) executes `git worktree remove --force`, deletes the temporary branch, releases all leases, and logs the abort in SQLite — leaving the user's primary repo 100% untouched. Non-git deletions inside allowed directories are intercepted via `trash-cli` so they remain recoverable from `~/.local/share/Trash`.

---

## 5. Starter Agent Templates (Shipped Out of the Box)

Shipped in `/usr/share/omarchy-bot/templates/*.toml` and selectable in 1 click from `CreateAgentDrawer.qml` or `omarchy-bot init <template>`. All templates start **disabled** until the user activates them, consuming **0.00 MB RAM** out of the box.

### Template Comparison Matrix

| Template Slug | Role | Runtime Backend | Idle RAM | Active Peak RAM | Default Trigger | Default HITL Policy |
|---|---|---|---:|---:|---|---|
| **`coder-freebuff`** | Coding & Refactoring Supervisor | `pty_cli` (`freebuff` direct) + LLM summarizer | 0 MB / ~1.2 KB | ~158 MB (`freebuff` + `tmux`) | Hotkey + optional evening timer | `hitl_mutating` (`git.merge`, `tty.takeover`) |
| **`video-producer`** | Launch Demo Video Studio | `llm_api` + 4-stage sequential VA-API pipeline | 0 MB / ~1.1 KB | **< 1.0 GB** sequential (`~65 MB` rec) | Hotkey / A2A handoff | `hitl_mutating` (export overwrite / publish handoff) |
| **`social-publisher`** | Official-API Social Publisher | `llm_api` + Official APIs (X, Bluesky, Mastodon, LinkedIn, Threads) | 0 MB / ~1.0 KB | ~20 MB | `systemd.timer` jittered queue / A2A | `hitl_always` before every outbound post |
| **`deep-researcher`** | Deep Web & Docs Researcher | `llm_api` + `Lightpanda` CDP (`web-lightpanda`) | 0 MB / ~1.2 KB | ~140 MB (Lightpanda) | Hotkey / Chat / A2A | `auto` (strictly read-only FS + allowlisted web) |
| **`desktop-operator`** | Wayland PC Automation | `llm_api` + 4-Tier Wayland Control (Tier 0–2 first) | 0 MB / ~1.1 KB | ~35 MB | Hotkey / Chat | `hitl_mutating` (Tier 2–3 input & destructive cmds) |

---

### Starter Template Specifications

#### 1. `coder-freebuff` — Coder / Freebuff Supervisor
- **Purpose:** Drives non-JSON `freebuff` TUI sessions safely on any local Git repo, handles free-tier session modals without hijacking active work, tracks remaining `freebuff` hours automatically, and delivers verified diffs with 1-click rollback.
- **Key Config Highlights:**
  - `runtime.kind = "pty_cli"`, `tty_profile = "freebuff"` (direct `~/.config/manicode/freebuff`, `-58.85 MB PSS` vs npm).
  - `capabilities.git_worktree = true`, `net = "none"`, `require_approval_for = ["git.merge", "tty.takeover"]`.
  - `budgets.max_concurrency = 1` (free-tier global serialization), `daily_tokens = 50000`.

#### 2. `video-producer` — Launch Demo Video Producer
- **Purpose:** Turns a live desktop workflow into a polished Screen-Studio-style launch video on 7.2 GiB AMD/Intel hardware (`h264_vaapi`) without manual editing or cloud credits.
- **Key Config Highlights:**
  - Executes 4 stages **strictly sequentially** inside `systemd-run --user --scope` (`MemoryHigh=896M`, `MemoryMax=1024M`):
    1. `gpu-screen-recorder` (`h264_vaapi`, ~65 MB) + `.socket2.sock` / DRM cursor telemetry.
    2. `auto-editor` (`h264_vaapi`) + FFmpeg `afftdn` → 2-pass `loudnorm`.
    3. `whisper.cpp` (`base-q5_0`, `-t 6`) local captions.
    4. Smooth sub-pixel `scale`+`crop` auto-zoom + Typst/SVG lower-thirds + FFmpeg `h264_vaapi` export.
  - `coordination.can_delegate_to = ["social-publisher"]` to hand off the finished `.mp4` + `.srt` for launch-post drafting.

#### 3. `social-publisher` — Official-API Social Draft Publisher
- **Purpose:** Replaces 4–8 GB Docker social stacks (Postiz) with a zero-idle official-API queue for X, Bluesky, Mastodon, LinkedIn, and Threads.
- **Key Config Highlights:**
  - `capabilities.tools = ["social.draft", "social.schedule", "social.publish_official_api"]`, `approval_policy = "hitl_always"`.
  - `budgets.max_external_actions_per_day = 5`, `min_action_spacing_sec = 1800` (30 min minimum spacing); replies, DMs, follows, and likes are **disabled by default**.
  - Deduplicates drafts by content hash in SQLite `posts`, schedules via `omarchy-bot-sched.timer` (`RandomizedDelaySec`, stale-post skip policy). Opt-in browser fallback is disabled by default and requires explicit ToS acknowledgement.

#### 4. `deep-researcher` — Deep Web Researcher
- **Purpose:** Fast, cited web research and documentation synthesis at 9×–16× lower RAM than Headless Chrome, saving verified facts and source URLs into scoped SQLite FTS5 + `sqlite-vec` memory.
- **Key Config Highlights:**
  - `capabilities.tools = ["web.lightpanda_fetch", "web.lightpanda_extract", "memory.save_fact"]`, `fs_write = []` (strictly read-only outside its SQLite memory + optional `~/Documents/research/` export).
  - `budgets.max_concurrency = 1` (single `Lightpanda` instance handling up to 25 tabs in ~123 MB), `daily_tokens = 100000`, `soft_warning_pct = 80` → automatic cheap-model fallback.

#### 5. `desktop-operator` — 4-Tier Wayland Desktop Operator
- **Purpose:** Automates local desktop apps and system workflows via CLI/D-Bus (Tier 0), Hyprland `.socket2` IPC (Tier 1), and pruned AT-SPI2 + rootless `wlrctl`/`wtype` (Tier 2), falling back to cropped `grim` + VLM (Tier 3) only for canvas/opaque apps.
- **Key Config Highlights:**
  - `capabilities.pc_control_tier = 2` (Tier 3 opt-in per task), `dedicated_bot_workspace = true` (runs GUI steps on a hidden Hyprland workspace without stealing the user's cursor).
  - `approval_policy = "hitl_mutating"` — any file deletion, payment/form submit, or Polkit action pauses in `WAITING_FOR_INPUT` with an inline `ApprovalCard.qml`.
