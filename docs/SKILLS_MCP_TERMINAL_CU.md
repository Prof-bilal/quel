# `omarchy_bot` Core Power-User Engines Specification
### *Skill Tab (JIT Loading) · Built-In Lightweight Terminal (`omarchy-term`) · Zero-Zombie MCP Hub · 4-Tier Computer Use Engine*

> **Status:** Product & Engineering Specification (v1.0)  
> **Companion Docs:** [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) · [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md) · [PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md)  
> **Hardware Baseline:** 4–8 GB RAM Linux PCs (verified on AMD Ryzen 5 7430U, 7.2 GiB usable RAM, Omarchy / Hyprland / Quickshell, `Linux 7.2.15-4-omarchy`)  
> **Global Invariants:** **0.00 MB PSS** when idle (socket-activated) · Zero Electron · Zero ambient root · Zero 30k–140k MCP token bloat · Zero orphaned subprocess zombies · Zero screenshot-history RAM blowups.

---

## Executive Budget Overview

Every subsystem in this spec is engineered to fit inside the verified local baseline from [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md) (`0.00 MB` idle, `0.47 MB` awake Rust PoC, `0.40 MB` `bwrap`, `1.90 MB` `tmux`).

| Engine | Idle RAM (PSS) | Active RAM Overhead (PSS) | Latency Target | LLM Token Budget |
| :--- | :---: | :---: | :---: | :--- |
| **1. Skill Tab + JIT Loader** | **0.00 MB** (`Loader` destroyed) | **~0 MB** (Tier 1–2) / **2–8 MB** (Tier 3 WASM) / **+3–6 MB** QML drawer open | `<10 ms` index search; `<25 ms` schema hydrate | **~25–40 tok/skill** in index (vs **30k–140k** eager MCP bloat: **-95% to -98%**) |
| **2. Built-In Terminal (`omarchy-term`)** | **0.00 MB** (no open pane) | **~2–5 MB** (`portable-pty` + `vt100` + optional `tmux` 1.90 MB + lazy `TermPane.qml`) | `<5 ms` cell-diff frame; `<50 ms` `foot` fallback | **~150–600 tok** masked viewport diff (never raw ANSI streams) |
| **3. Zero-Zombie MCP Hub** | **0.00 MB** (reaped after 5–10m) | **~0 MB** (Streamable HTTP) / **0.40 MB** `bwrap` + 1 shared `stdio` proc | `<2 ms` HTTP/2 reuse; `<1 µs` allowlist check | **~30 tok/server** compact index; lazy `tools/list` on demand only |
| **4. 4-Tier Computer Use** | **0.00 MB** | **<5 MB** (T0/T1) · **15–40 MB** (T2 AT-SPI2) · **<25 MB** (T3 2-frame ring-buffer) | **1–5 ms** (T0/T1) · **10–50 ms** (T2) · **VLM RTT** (T3) | **0 tok** (T0) · **~100 tok** (T1) · **<1,500 tok** (T2) · **80–95% fewer vision tok** |

```mermaid
flowchart LR
    subgraph UI["Lazy Quickshell UI (0 MB when closed)"]
        ST["SkillTabDrawer.qml<br/>Browse • Toggle • Secrets • Bindings"]
        TP["TermPane.qml<br/>Instant Watch / Takeover"]
        AC["ApprovalCard.qml<br/>Inline HITL on 96×96 Avatar"]
    end

    subgraph DAEMON["omarchy-botd (Rust/Tokio • 0.00 MB idle • ~15–30 MB active)"]
        JIT["JIT Skill Registry<br/>SQLite FTS5 + sqlite-vec"]
        PTY["omarchy-term PTY Engine<br/>portable-pty + vt100 + State Machine"]
        MCP["Zero-Zombie MCP Hub<br/>Streamable HTTP + PR_SET_PDEATHSIG"]
        CU["4-Tier Computer Use Router<br/>T0 CLI → T1 IPC → T2 AT-SPI2 → T3 grim"]
        GRD["guards.rs + sandbox.rs<br/>Budgets • Leases • bwrap • Git Worktree"]
    end

    ST & TP & AC <-->|"NDJSON UDS (0600, lazy connect)"| DAEMON
    JIT --> MCP & PTY & CU
    GRD --- JIT & PTY & MCP & CU
```

---

## Engine 1: Skill Tab (On-Demand Skill Configuration UI & JIT Runtime)

### 1.1 Problem & Design Goal
Standard agent frameworks (OpenClaw, Claude Desktop, LangGraph) eagerly dump every installed tool's full JSON schema into the system prompt (**30,000–140,000 tokens** per turn) and keep idle Node/Python runtimes alive in RAM. `omarchy_bot` solves both:
1. **UI Layer (`SkillTabDrawer.qml`):** A lazy-loaded QML drawer (**0.00 MB** when closed) where users browse installed skills, toggle them globally or per-agent, bind opaque secrets, set per-skill rate/token budgets, and inspect security grants.
2. **Runtime Layer (JIT / On-Demand Skill Loading):** Agents see **only a compact skill index** (~25–40 tokens per skill). Full JSON schemas and Tier 3/4 runtimes are hydrated **strictly on demand** for the active task turn, then evicted after a 5–10 minute prompt-cache-aligned idle window.

### 1.2 JIT Skill Loading Lifecycle (2-Phase Resolution)

```mermaid
sequenceDiagram
    participant A as Bot Actor (LLM)
    participant D as omarchy-botd (JIT Registry)
    participant B as Blackboard (SQLite FTS5)
    participant R as Skill Runtime (Tier 1–4)

    Note over A,D: System prompt carries ONLY compact Skill Index (~30 tok/skill)
    A->>D: Tool call: skill_load(query="bluesky post", skill_id="official.api.bluesky")
    D->>B: Verify agent_skill_bindings + Ed25519 lockfile + Revocation List (<1 µs)
    B-->>D: Approved schema + capability grants
    D->>R: Lazy-hydrate runtime (Tier 1–2: 0 ms / Tier 3 WASM: ~4 ms / Tier 4 bwrap: ~35 ms)
    D-->>A: Inject full tool JSON schema into ephemeral turn context (TTL = 5–10m)
    A->>D: Tool call: official.api.bluesky.create_post(text=...)
    D->>D: guards.rs: Rate bucket + HITL ApprovalCard + Opaque Secret Injection
    D->>R: Execute tool
    R-->>D: Scrubbed JSON response (secrets redacted)
    D-->>A: Tool result
    Note over D,R: After idle_reap_secs (300–600s), drop schema from turn & reap Tier 3/4 runtime → 0 MB
```

**Prompt Injection & Context Hygiene Rules:**
- **Compact Index Format (injected into every bot's system prompt):**
  ```text
  # Available Skills (call `skill_load(id)` to hydrate exact parameters before use)
  - official.pty.freebuff [T1]: Supervise freebuff coding CLI (keywords: code, repo, refactor)
  - official.api.bluesky [T2]: Draft/post to Bluesky ATProto (keywords: social, post, thread)
  - official.video.studio [T4]: Record screen, auto-zoom, caption & export MP4 (keywords: video, screen)
  ```
- **Deterministic Eviction:** Hydrated schemas are tagged with `last_used_turn` and `loaded_at`. When a task completes or `idle_reap_secs` (default `300s`) elapses, the schema is dropped from the active prompt window so old tools never pollute long-running sessions.
- **No Raw Secrets in Context:** Secret bindings store only an opaque keyring alias (`keyring://omarchy-bot/bsky_app_password`). The LLM never sees the value; `omarchy-botd` injects it strictly at the transport boundary (HTTP header / isolated handle) and runs an Aho-Corasick redactor over all tool outputs.

### 1.3 Exact Data Models

#### SQLite Schema (`daemon/migrations/002_skills_runtime.sql`)
```sql
-- Installed skills catalog (synced from plugins.lock.toml + plugin.toml)
CREATE TABLE skills (
    id                  TEXT PRIMARY KEY,          -- e.g. 'official.api.bluesky'
    name                TEXT NOT NULL,
    version             TEXT NOT NULL,
    execution_tier      INTEGER NOT NULL CHECK (execution_tier BETWEEN 1 AND 4),
    kind                TEXT NOT NULL,             -- pty-profile | http-api | video-template | wasm-skill | subprocess-actuator
    trust_tier          TEXT NOT NULL,             -- official | partner | community | local
    tos_risk            TEXT NOT NULL DEFAULT 'none',
    global_enabled      INTEGER NOT NULL DEFAULT 1,
    summary             TEXT NOT NULL,             -- <= 160 chars (used in compact JIT index)
    keywords_json       TEXT NOT NULL,             -- JSON array of strings
    index_tokens        INTEGER NOT NULL,          -- Precomputed token count of compact index line
    full_schema_json    TEXT NOT NULL,             -- Full OpenAI/Anthropic tool schemas (hydrated on demand)
    full_schema_tokens  INTEGER NOT NULL,          -- Precomputed token count when hydrated
    capabilities_hash   TEXT NOT NULL,             -- SHA-256 of approved capabilities
    manifest_path       TEXT NOT NULL,
    quarantined_reason  TEXT                       -- Non-null if revoked via revocations.json.sig
);

-- FTS5 index for fast local JIT skill_search (<2 ms)
CREATE VIRTUAL TABLE skills_fts USING fts5(
    id UNINDEXED,
    name,
    summary,
    keywords_json,
    content='skills',
    content_rowid='rowid'
);

-- Per-agent skill bindings & granular overrides
CREATE TABLE agent_skill_bindings (
    bot_id                  TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    skill_id                TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    enabled                 INTEGER NOT NULL DEFAULT 1,
    jit_mode                TEXT NOT NULL DEFAULT 'on_demand', -- 'on_demand' | 'pinned' | 'disabled'
    allowed_actions_json    TEXT,                  -- NULL = all non-disabled manifest actions; else JSON allowlist
    hitl_override_json      TEXT,                  -- Extra actions requiring HITL beyond manifest defaults
    daily_call_cap          INTEGER,               -- Optional per-agent/per-skill daily cap
    daily_token_cap         INTEGER,               -- Optional per-agent/per-skill token cap
    max_memory_mb_override  INTEGER,               -- Can ONLY tighten (<= manifest max_memory_mb)
    secret_profile          TEXT DEFAULT 'default',-- Keyring namespace (e.g. 'work' vs 'personal')
    PRIMARY KEY (bot_id, skill_id)
);

-- Runtime secret binding status (values live in OS keyring / systemd-creds, NEVER in SQLite)
CREATE TABLE skill_secret_refs (
    skill_id        TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    secret_name     TEXT NOT NULL,
    secret_profile  TEXT NOT NULL DEFAULT 'default',
    backend         TEXT NOT NULL,                 -- 'secret-service' | 'systemd-creds'
    configured_at   INTEGER NOT NULL,              -- Unix timestamp
    PRIMARY KEY (skill_id, secret_name, secret_profile)
);
```

#### Rust Core Structs (`daemon/src/skills.rs`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillIndexEntry {
    pub id: String,
    pub tier: u8,
    pub summary: String,
    pub keywords: Vec<String>,
    pub index_tokens: u32,
}

#[derive(Debug, Clone)]
pub struct HydratedSkill {
    pub skill_id: String,
    pub schemas: Vec<serde_json::Value>,
    pub schema_tokens: u32,
    pub hydrated_at: Instant,
    pub last_used: Instant,
    pub idle_reap_secs: u64,
}

pub enum JitMode {
    OnDemand, // Default: compact index only; hydrate on `skill_load`
    Pinned,   // Always hydrated for this bot (capped at max 3 pinned skills/bot to prevent bloat)
    Disabled,
}
```

#### NDJSON Socket Protocol (UI ↔ `omarchy-botd`)
```jsonc
// Request full Skill Tab state for a specific bot (or "all")
{"type": "skill_tab_list", "bot_id": "coder-1"}

// Response
{
  "type": "skill_tab_snapshot",
  "bot_id": "coder-1",
  "index_tokens_total": 412,
  "hydrated_tokens_now": 0,
  "saved_tokens_vs_eager": 48200,
  "skills": [
    {
      "id": "official.pty.freebuff",
      "name": "freebuff CLI Supervisor",
      "tier": 1,
      "trust_tier": "official",
      "global_enabled": true,
      "bot_bound": true,
      "jit_mode": "on_demand",
      "active_ram_mb": 0.0,
      "secrets_ready": true,
      "daily_calls_used": 3,
      "daily_call_cap": 20
    }
  ]
}

// Toggle binding, tighten budget, or store secret (secret value goes over 0600 UDS straight to keyring, zero disk log)
{"type": "skill_bind_update", "bot_id": "coder-1", "skill_id": "official.api.bluesky", "enabled": true, "jit_mode": "on_demand", "daily_call_cap": 5}
{"type": "skill_secret_set", "skill_id": "official.api.bluesky", "secret_name": "bsky_app_password", "profile": "default", "value": "xxxx-xxxx-xxxx-xxxx"}
```

### 1.4 UI Interactions (`shell-plugin/SkillTabDrawer.qml`)
- **Zero-Idle Lifecycle:** Wrapped in `Loader { id: skillDrawerLoader; active: skillTabOpen }`. Opening via `StatusPill.qml` or hotkey (`Super+Shift+S`) lazily connects `BotClient.qml` over `/run/user/$UID/omarchy-bot.sock` (~10 ms cold wake). Closing destroys the QML scene tree completely (**0.00 MB** residual RAM).
- **Layout & Interactions:**
  ```text
  ┌────────────────────────────────────────────────────────────────────────────┐
  │  SKILLS & JIT RUNTIME   [Bot: coder-1 ▾]   [Search skills...]   [+ Store]  │
  │  Prompt Budget: 412 tok index • 0 tok hydrated (saving 48.2k tok) • 0 MB   │
  ├────────────────────────────────────────────────────────────────────────────┤
  │  TIER 1: PTY PROFILES (~0 MB)                                              │
  │  [✓] official.pty.freebuff   VERIFIED   [JIT ▾]  Quota: 2/5h   [Configure] │
  │  [ ] official.pty.claude     VERIFIED   [OFF ▾]  Secrets: OK   [Configure] │
  │                                                                            │
  │  TIER 2: DECLARATIVE HTTP APIS (~0 MB)                                     │
  │  [✓] official.api.github     VERIFIED   [JIT ▾]  Key: ●●●●     [Configure] │
  │  [✓] official.api.bluesky    VERIFIED   [JIT ▾]  Calls: 1/10   [Configure] │
  │                                                                            │
  │  TIER 3–4: WASM & SANDBOXED ACTUATORS                                      │
  │  [✓] official.video.studio   VERIFIED   [JIT ▾]  Idle (0 MB)   [Configure] │
  ├────────────────────────────────────────────────────────────────────────────┤
  │  INLINE CONFIG PANE (official.api.bluesky)                                 │
  │  • Secret `bsky_app_password`: [ Set / Rotate in Keyring ] (hidden from AI)│
  │  • Budget: Max [10] calls/day • Min [20]m spacing • HITL: [Always Ask ✓]   │
  │  • Bind to Bots: [✓] social-bot  [ ] coder-1  [ ] research-bot             │
  └────────────────────────────────────────────────────────────────────────────┘
  ```
- **Guardrails in UI:**
  - Users can only **tighten** manifest capability ceilings (e.g., lower `max_memory_mb` or add HITL actions), never loosen them.
  - Pinning more than 3 skills (`jit_mode = "pinned"`) displays an amber token-bloat warning badge.

### 1.5 RAM & Token Budgets (Engine 1)
- **RAM:** `0.00 MB` closed · `+3–6 MB` QML while drawer is open · `0.00 MB` for Tier 1–2 skills · `2–8 MB` per active Tier 3 WASM instance (reaped after 300s).
- **Tokens:** 50 installed skills = **~1,500 tokens** in compact index + **~600–1,200 tokens** for 1–2 JIT-hydrated skills per active turn = **~2,100–2,700 tokens total**, vs **30,000–140,000 tokens** in eager MCP setups (**95–98% reduction**).

---

## Engine 2: Built-In Lightweight Terminal (`omarchy-term` / PTY Engine)

### 2.1 Problem & Design Goal
High-value coding agents (`freebuff`, Claude Code, Codex, Aider) and interactive DevOps CLIs emit **zero JSON or machine-readable APIs**—they are full-screen ANSI TUIs with spinners, ads, and interactive modals. Spawning a full GPU terminal emulator or Electron xterm.js per bot wastes 60–250 MB RAM.

`omarchy-term` is our built-in minimal PTY + `vt100` terminal engine inside `omarchy-botd` (`~2–5 MB` total overhead) that:
1. Runs CLIs **headlessly** inside `portable-pty` + `vt100` (with optional `tmux` persistence at **1.90 MB PSS**).
2. Launches direct native binaries whenever available—verified on this machine to save **58.85 MB PSS (-28%)** on `freebuff` (`154.18 MB` direct `~/.config/manicode/freebuff` vs `213.03 MB` npm wrapper).
3. Lets the user pop open an **instant on-demand Watch / Takeover pane** (`TermPane.qml`, 0 MB when closed) or attach via `foot -e tmux attach` (falling back to `$TERMINAL`, never assuming `kitty`).

### 2.2 Architecture & Multi-Signal State Machine

```mermaid
stateDiagram-v2
    [*] --> STARTING: spawn(profile, worktree)
    STARTING --> IDLE: idle_regex matched + quiescence
    IDLE --> WORKING: send_prompt(bracketed_paste + \r)
    WORKING --> WAITING_FOR_INPUT: waiting_modal_regex matched<br/>(e.g. "Enter: take over", "(y/n)")
    WAITING_FOR_INPUT --> WORKING: HITL ApprovalCard approved<br/>OR Human Takeover released
    WAITING_FOR_INPUT --> HUMAN_TAKEOVER: User clicks "Take Over"
    WORKING --> HUMAN_TAKEOVER: User clicks "Take Over"
    HUMAN_TAKEOVER --> WORKING: User clicks "Release to Bot"
    HUMAN_TAKEOVER --> IDLE: User closes modal & idle_regex matches
    WORKING --> DONE: idle_regex + masked quiescence<br/>+ no active child proc + git diff/sentinel
    DONE --> IDLE: Ready for next task
    WORKING --> FAILED: timeout / non-zero exit / OOM cgroup kill
```

**Five Deterministic Signals Combined in `daemon/src/tty_driver.rs`:**
1. **Direct-Binary Discovery & Cgroup Sandbox:** Resolves `binary_candidates` (e.g., `~/.config/manicode/freebuff`) and launches inside `systemd-run --user --scope` + `bwrap` (0.40 MB PSS) with only `${ACTIVE_WORKTREE}` mounted RW and `max_concurrency` semaphore enforced (`max_concurrency = 1` for free-tier `freebuff`).
2. **Masked `vt100` Screen Quiescence:** Parses raw PTY bytes into a `120×40` `vt100::Parser` grid (`TERM=xterm-256color`). Before hashing the screen for quiescence (`quiescence_ms = 2000`), rows matching `mask_rows_regex` (e.g., `Ad \[Report` on `freebuff` or spinner lines) are zeroed out so rotating ads never reset the idle timer or trigger false completions.
3. **Interactive Modal (`WAITING_FOR_INPUT`) Detection:** Every screen frame is scanned against `waiting_modal_regex` (e.g., `Enter: take over\s+Esc: back to draft`, `\(y/n\)`, `Allow\?`). On match, `tty_driver.rs` **immediately halts automated input**, transitions to `WAITING_FOR_INPUT`, emits `tty_waiting` over UDS, and materializes an amber `ApprovalCard.qml` on the bot's avatar—preventing blind `Enter` presses from hijacking another active session.
4. **Live Quota Scraping → `guards.rs`:** Scans the `vt100` header/footer against `quota_regex` (e.g., `(\d+)/(\d+) hours remaining` on `freebuff`) and writes remaining quota directly into `guards.rs` so the router stops scheduling `freebuff` jobs before hitting a hard wall.
5. **Kernel Process-Tree & Secondary State Verification:** Inspects `/proc/<pid>/stat`, child PIDs, and `tcgetpgrp(pty_fd)`. If a child tool (`cargo test`, `pytest`, `git`) holds the foreground process group, state remains `WORKING` regardless of screen stillness. Optionally watches secondary tool state files (e.g., `~/.config/manicode/freebuff-live-<pid>.json`) and verifies task completion via `git status`/`git diff` delta.

**Safe Input Injection:**
- Multi-line prompts are always wrapped in **bracketed paste** (`\x1b[200~` + payload + `\x1b[201~`), followed by a 50 ms settle delay and `\r`—guaranteeing embedded newlines never prematurely submit half a prompt.

### 2.3 Exact Data Models

#### Rust Structs (`daemon/src/tty_driver.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PtyState {
    Starting,
    Idle,
    Working,
    WaitingForInput,
    HumanTakeover,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtyProfile {
    pub id: String,                         // e.g. "official.pty.freebuff"
    pub binary_candidates: Vec<String>,     // ["~/.config/manicode/freebuff"]
    pub args: Vec<String>,
    pub cols: u16,                          // 120
    pub rows: u16,                          // 40
    pub term: String,                       // "xterm-256color"
    pub bracketed_paste: bool,              // true
    pub quiescence_ms: u64,                 // 2000
    pub max_concurrency: u32,               // 1 for freebuff
    pub idle_regex: String,
    pub mask_rows_regex: Vec<String>,       // ["Ad \\[Report"]
    pub quota_regex: Option<String>,        // "(\\d+)/(\\d+) hours remaining"
    pub waiting_modal_regex: Vec<String>,   // ["Enter: take over\\s+Esc: back to draft", ...]
    pub secondary_state_glob: Option<String>, // "~/.config/manicode/freebuff-live-*.json"
}

pub struct PtySession {
    pub session_id: String,
    pub bot_id: String,
    pub profile_id: String,
    pub tmux_session: Option<String>,       // e.g. "omarchy-s_0193" (optional persistence)
    pub state: PtyState,
    pub parser: vt100::Parser,              // ~120 KB for 120x40 + 500-line scrollback
    pub last_masked_hash: u64,
    pub quiet_since: Instant,
    pub quota_remaining: Option<(u32, u32)>,// (remaining, total)
    pub watchers: usize,                    // Active TermPane.qml subscribers (0 = headless)
    pub human_lock: bool,                   // True during HUMAN_TAKEOVER
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ScreenRowDiff {
    pub row: u16,
    pub text: String,                       // Plain text or compact ANSI SGR runs
    pub masked: bool,                       // True if matched mask_rows_regex (dimmed in UI)
}
```

#### SQLite Table (`pty_sessions`)
```sql
CREATE TABLE pty_sessions (
    session_id          TEXT PRIMARY KEY,
    bot_id              TEXT NOT NULL REFERENCES bots(id),
    profile_id          TEXT NOT NULL,
    worktree_path       TEXT NOT NULL,
    tmux_session        TEXT,
    state               TEXT NOT NULL,
    quota_remaining     INTEGER,
    quota_total         INTEGER,
    started_at          INTEGER NOT NULL,
    last_activity_at    INTEGER NOT NULL,
    exit_code           INTEGER
);
```

#### NDJSON Watch / Takeover Protocol
```jsonc
// UI -> daemon: Subscribe to live cell diffs for instant Watch pane
{"type": "tty_watch_start", "session_id": "s_0193"}

// daemon -> UI: Incremental dirty-row diff (sent at max 15 FPS only when watchers > 0)
{
  "type": "tty_frame_diff",
  "session_id": "s_0193",
  "state": "WAITING_FOR_INPUT",
  "cursor": {"row": 36, "col": 4},
  "quota": {"remaining": 2, "total": 5, "unit": "hours"},
  "modal_match": "Enter: take over  Esc: back to draft",
  "rows": [
    {"row": 34, "text": "Limited access without a subscription allows one session...", "masked": false},
    {"row": 35, "text": "Enter: take over  Esc: back to draft", "masked": false}
  ]
}

// UI -> daemon: Take over keyboard control, send raw keystrokes, or release back to bot
{"type": "tty_takeover", "session_id": "s_0193", "acquire": true}
{"type": "tty_input", "session_id": "s_0193", "data_b64": "G1s="}
{"type": "tty_open_external_term", "session_id": "s_0193"} // Spawns `foot -e tmux attach -t omarchy-s_0193`
```

### 2.4 UI Interactions (`TermPane.qml` & `foot` Fallback)
- **Headless by Default:** Zero terminal windows open while a bot drives `freebuff`/Claude Code. The bot's 96×96 avatar shows a small `TTY` badge + live quota pill (`2/5h`).
- **Instant Watch (`TermPane.qml`):** Clicking `Watch` on the avatar (or `ApprovalCard.qml` when `WAITING_FOR_INPUT` fires) activates `Loader { active: termPaneOpen }` rendering a lightweight `120×40` monospace canvas fed by `tty_frame_diff` NDJSON deltas:
  ```text
  ┌──────────────────────────────────────────────────────────────────────┐
  │  omarchy-term • freebuff (coder-1) • [WAITING_FOR_INPUT] • 2/5h left │
  │  [ Take Over Keyboard ]   [ Open in foot ]   [ Approve Enter ]  [✕]  │
  ├──────────────────────────────────────────────────────────────────────┤
  │  DeepSeek V4.1 Flash Efficient · /tmp/wt-0193 · Chat: New chat       │
  │  ...                                                                 │
  │  ┌────────────────────────────────────────────────────────────────┐  │
  │  │ Limited access without a subscription allows one session...    │  │
  │  │ Enter: take over   Esc: back to draft                          │  │
  │  └────────────────────────────────────────────────────────────────┘  │
  └──────────────────────────────────────────────────────────────────────┘
  ```
- **Takeover Flow:** Clicking `[ Take Over Keyboard ]` sets `human_lock = true`, captures keyboard via `WlrKeyboardFocus.OnDemand` + `HyprlandFocusGrab`, and forwards keystrokes directly to the PTY master FD. Clicking `[ Release to Bot ]` re-evaluates screen state and resumes automation.
- **External Terminal Fallback:** Clicking `[ Open in foot ]` launches `foot -e tmux attach -t omarchy-<session_id>` (or `$TERMINAL -e tmux attach ...` if `foot` is absent) for heavy interactive debugging.

### 2.5 RAM & Token Budgets (Engine 2)
- **RAM (Engine Overhead, excluding child CLI):**
  - Headless PTY + `vt100` (`120×40` + 500-line scrollback) inside `omarchy-botd`: **~0.3–0.6 MB**.
  - Optional `tmux` persistence server (shared across all PTY sessions): **1.90 MB PSS** (verified).
  - On-demand `TermPane.qml` while open: **~1.5–2.5 MB** incremental Quickshell RAM (**0.00 MB** when closed).
  - **Total `omarchy-term` overhead:** **~2–5 MB PSS** (and launching `freebuff` direct binary saves **58.85 MB PSS** vs npm).
- **Tokens:** Instead of feeding raw ANSI escape codes (5k–20k tokens) to the supervisor LLM, `tty_driver.rs` extracts clean masked text diffs (~150–600 tokens per checkpoint) plus structured `state` and `quota` fields.

---

## Engine 3: Zero-Zombie MCP Hub (`daemon/src/mcp_router.rs`)

### 3.1 Problem & Design Goal
Standard MCP clients spawn 1 subprocess per server per agent (e.g., 5 agents × 4 `npx`/`uvx` servers = 20 Node/Python processes = **1.2–2.5 GB RAM**), dump **30k–140k tokens** of `tools/list` JSON into every prompt, and leak orphaned zombie trees whenever an agent crashes or exits.

`omarchy-botd`'s **Zero-Zombie MCP Hub** acts as a single multiplexed router for all bots:
1. **Streamable HTTP First:** Connects to remote or local HTTP MCP endpoints over `omarchy-botd`'s single shared `reqwest` HTTP/2 + TLS pool (**~0 MB extra process RAM**).
2. **`PR_SET_PDEATHSIG` + Cgroup v2 Stdio Multiplexer:** Legacy `stdio` MCP servers run inside `systemd-run --user --scope` + `bwrap` (0.40 MB PSS) with `prctl(PR_SET_PDEATHSIG, SIGKILL)` in `pre_exec`, multiplexed across all bots (1 shared process per stateless server).
3. **5–10 Min Idle Reaper:** Prompt-cache-aligned reaper tears down idle `stdio` cgroups and HTTP SSE streams, ensuring `omarchy-botd` can always hibernate to **0.00 MB**.
4. **Per-Agent Capability Allowlists & Lazy `tools/list` Injection:** Tools are cached in SQLite and injected lazily per task, filtered strictly by each bot's allowlist.

### 3.2 Transport & Lifecycle Architecture

```mermaid
flowchart TD
    B1["Bot 1 (coder)"] & B2["Bot 2 (research)"] & B3["Bot 3 (social)"]
    B1 & B2 & B3 -->|"1. Lazy mcp_search / mcp_load"| CAT["SQLite mcp_tool_catalog<br/>Compact Index (~30 tok/server)"]
    B1 & B2 & B3 -->|"2. tools/call"| GATE["Per-Agent Allowlist + guards.rs<br/>Rate Buckets • HITL • Secret Broker"]
    GATE -->|"Streamable HTTP (Preferred)"| HTTP["Shared reqwest HTTP/2 Pool<br/>~0 MB extra RAM • Opaque Auth Header"]
    GATE -->|"Legacy stdio (Multiplexed)"| STDIO["1× Shared Stdio Worker<br/>systemd-run --scope + bwrap (0.40 MB)<br/>+ PR_SET_PDEATHSIG(SIGKILL)"]
    REAP["5–10m Idle Reaper<br/>(Aligned with Prompt Cache TTL)"] -.->|"SIGTERM → 2s → cgroup SIGKILL"| STDIO
    REAP -.->|"Close idle SSE"| HTTP
```

**Zombie-Elimination Guarantees (3 Layers):**
1. **Kernel Parent-Death Signal:** Before `execve`, `mcp_router.rs` calls `libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL)` so if `omarchy-botd` ever crashes (`SIGKILL`/`SIGSEGV`), the Linux kernel immediately kills the MCP child.
2. **Transient Cgroup v2 Scope:** Every `stdio` MCP runs in `omarchy-mcp-<server_id>.scope` with `MemoryHigh`, `MemoryMax`, `TasksMax=32`, and `CPUQuota`. On idle reap or shutdown, `systemctl --user kill --signal=SIGKILL` wipes the entire process subtree (including grandchild `node`/`chrome` processes).
3. **Single-Flight Multiplexing:** Concurrent calls from multiple bots to a stateless `stdio` MCP are serialized/tagged by JSON-RPC `id` over one stdin/stdout pipe, with per-call timeouts (`max_execution_secs`) and automatic restart on broken pipe.

### 3.3 Exact Data Models

#### Configuration (`~/.config/omarchy-bot/mcp.toml`)
```toml
[[servers]]
id = "linear"
transport = "streamable-http"               # Preferred: ~0 MB extra RAM
url = "https://mcp.linear.app/mcp"
secret_binding = "linear_oauth_token"       # Injected via Authorization header; hidden from LLM
idle_reap_secs = 300
allow_domains = ["mcp.linear.app"]

[[servers]]
id = "sqlite-local"
transport = "stdio"                         # Legacy fallback: bwrap + PR_SET_PDEATHSIG
command = "/usr/bin/mcp-server-sqlite"
args = ["--db-path", "${WORKSPACE}/app.db"]
network = "none"                            # --unshare-net in bwrap
read_paths = ["${WORKSPACE}/app.db"]
write_paths = []                            # Read-only by default
max_memory_mb = 128
idle_reap_secs = 300                        # Reaped after 5 min idle
```

#### SQLite Schema (`daemon/migrations/003_mcp_hub.sql`)
```sql
CREATE TABLE mcp_servers (
    id                  TEXT PRIMARY KEY,
    transport           TEXT NOT NULL CHECK (transport IN ('streamable-http', 'stdio')),
    config_json         TEXT NOT NULL,
    enabled             INTEGER NOT NULL DEFAULT 1,
    idle_reap_secs      INTEGER NOT NULL DEFAULT 300,
    last_catalog_sync   INTEGER,
    tool_count          INTEGER NOT NULL DEFAULT 0,
    total_schema_tokens INTEGER NOT NULL DEFAULT 0
);

-- Cached tools/list schemas (prevents spawning stdio servers just to inspect tools)
CREATE TABLE mcp_tool_catalog (
    server_id           TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_name           TEXT NOT NULL,
    description         TEXT NOT NULL,          -- Truncated to <=160 chars for compact index
    input_schema_json   TEXT NOT NULL,          -- Full JSON Schema (lazy-injected on demand)
    schema_tokens       INTEGER NOT NULL,
    is_mutating_hint    INTEGER NOT NULL DEFAULT 1, -- Defaults true unless MCP readOnlyHint=true
    PRIMARY KEY (server_id, tool_name)
);

-- Per-agent capability allowlists (default-deny: bots see ZERO MCP tools until explicitly bound)
CREATE TABLE agent_mcp_allowlist (
    bot_id              TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    server_id           TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_pattern        TEXT NOT NULL,          -- Exact tool name or prefix glob e.g. 'issues_get*'
    require_hitl        INTEGER NOT NULL DEFAULT 1,
    max_calls_per_hour  INTEGER NOT NULL DEFAULT 60,
    PRIMARY KEY (bot_id, server_id, tool_pattern)
);
```

#### Rust Hub Structs (`daemon/src/mcp_router.rs`)
```rust
pub struct McpHub {
    http_client: reqwest::Client, // Shared across daemon (~0 MB extra)
    active_stdio: DashMap<String, Arc<StdioMcpProcess>>,
    reaper_interval: Duration,    // Sweeps every 30s for idle > idle_reap_secs
}

pub struct StdioMcpProcess {
    pub server_id: String,
    pub cgroup_scope: String,     // "omarchy-mcp-<id>.scope"
    pub child_pid: u32,
    pub stdin_tx: mpsc::Sender<JsonRpcRequest>,
    pub pending: DashMap<u64, oneshot::Sender<JsonRpcResponse>>,
    pub last_used: AtomicU64,     // Epoch secs for 5–10m idle reaper
}
```

### 3.4 UI Interactions (Integrated into Skill Tab → MCP Section)
- Inside `SkillTabDrawer.qml`, an `MCP Servers` filter tab displays each server's transport (`HTTP/2 ~0 MB` vs `STDIO bwrap`), live state (`Dormant 0 MB` / `Active 24 MB • reaps in 4m 12s`), cached tool count, and per-bot tool allowlist checkboxes.
- Users can click `[ Refresh Catalog ]` (wakes server once, caches `tools/list` into SQLite, then reaps) or `[ Kill Now ]` to immediately terminate a `stdio` cgroup.

### 3.5 RAM & Token Budgets (Engine 3)
- **RAM:**
  - Idle / dormant: **0.00 MB** (schemas live in SQLite).
  - Active Streamable HTTP MCP: **~0 MB** extra (reuses daemon HTTP/2 pool).
  - Active `stdio` MCP: **0.40 MB PSS** (`bwrap`) + 1 shared server binary (capped by cgroup `MemoryMax=128–256M`, reaped after 5–10m).
- **Tokens:**
  - Compact server/tool index: **~25–40 tokens/server** (or **~15 tokens/tool** for allowed tools).
  - Lazy `tools/list` injection: Hydrates only the 1–3 requested tools (~200–600 tokens) instead of dumping 30k–140k tokens of unused MCP schemas.

---

## Engine 4: 4-Tier Computer Use Engine (`actuators/wayland-control/`)

### 4.1 Problem & Design Goal
Pure screenshot-based computer-use agents (Claude Computer Use, Open Interpreter, OSWorld baselines) burn **10k–50k vision tokens per task**, take **3–10 seconds per click**, leak hundreds of megabytes of Base64 PNG history in RAM, and drop to **20.6%–31.4% success** on long-horizon OSWorld 2.0 tasks.

`omarchy_bot` routes every desktop action through a **strictly escalating 4-Tier Computer Use Engine** that solves **≥ 85% of desktop tasks in Tiers 0–2 with zero screenshots**, isolates automation inside a **hidden bot workspace**, and wraps all mutations in `bwrap` + Landlock + Git-worktree rollback + inline HITL `ApprovalCard.qml`.

### 4.2 4-Tier Escalation Pipeline

```mermaid
flowchart TD
    REQ["Agent Action Request<br/>(e.g., 'Pause Spotify', 'Click Deploy in Browser', 'Export Figma Frame')"]
    REQ --> T0{"Tier 0: CLI / D-Bus / MPRIS<br/>(<5 MB • 1–5 ms • 0 vision tok)"}
    T0 -->|Handled| OK["Done (Deterministic)"]
    T0 -->|Needs GUI Window| T1{"Tier 1: Hyprland .socket2.sock IPC<br/>+ Hidden Bot Workspace<br/>(<5 MB • <5 ms • ~100 tok)"}
    T1 -->|Window/Workspace Op| OK
    T1 -->|Needs In-App UI| T2{"Tier 2: Pruned AT-SPI2 Tree<br/>+ doAction() / wlrctl / wtype<br/>(15–40 MB • 10–50 ms • <1,500 tok)"}
    T2 -->|Accessible Node Found| OK
    T2 -->|Canvas / Game / Opaque App| T3["Tier 3: Cropped grim -g<br/>+ Remote VLM + 2-Frame Ring-Buffer<br/>(Never local OmniParser V2)"]
    T3 --> OK

    subgraph SAFETY["Mandatory Safety Envelope (All Mutating Tiers)"]
        S1["bwrap (0.40 MB PSS) + Landlock<br/>(~/.ssh, ~/.aws, cookies hidden)"]
        S2["Git Worktree + trash-cli<br/>(1-Click Rollback)"]
        S3["Inline HITL ApprovalCard.qml<br/>on 96×96 Floating Avatar"]
    end
    T0 & T1 & T2 & T3 -.-> SAFETY
```

#### Tier-by-Tier Engineering Details
1. **Tier 0 — Deterministic CLI & D-Bus (`<5 MB`, `1–5 ms`, `0` vision tokens):**
   - Direct OS/app control via `busctl` (D-Bus), `playerctl` (MPRIS media), `systemctl --user`, `wl-copy`/`wl-paste`, `xdg-open`, and structured CLI tools (`git`, `gh`, `jq`, `rg`).
   - Always preferred over GUI clicking when a deterministic command exists.
2. **Tier 1 — Compositor Push IPC + Hidden Bot Workspace (`<5 MB`, `<5 ms`, `~50–150` tokens):**
   - Subscribes to Hyprland's event stream (`$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket2.sock`) for `activewindowv2>>`, `workspacev2>>`, `openwindow>>`, `closewindow>>`.
   - Calls `hyprctl activewindow -j` / `clients -j` **only on delta** (never polling in a tight loop).
   - **Hidden Bot Workspace:** Bot-launched GUI apps are dispatched via Hyprland window rules to a dedicated workspace (`special:omarchy-bot` or an on-demand headless output via `hyprctl output create headless`) so bots automate apps without stealing the user's active focus or mouse cursor.
3. **Tier 2 — Pruned AT-SPI2 + Rootless Wayland Input (`15–40 MB`, `10–50 ms`, `<1,500` tokens):**
   - Queries the target application's accessibility tree via D-Bus (`atspi` Rust crate).
   - **Aggressive Tree Pruning:** Strips layout containers, off-screen nodes, and invisible elements; retains only interactive/readable roles (`push-button`, `text`, `entry`, `menu-item`, `link`, `check-box`, `combo-box`, `tab`) and assigns compact turn-local IDs (`e1`, `e2`, ...) capped at **1,500 tokens**.
   - **Semantic-First Actuation:** Calls `AT-SPI2` `Action::doAction("click"|"press")` or `EditableText::setTextContents()` directly (zero cursor movement needed!).
   - **Rootless Wayland Input Fallback:** When a toolkit ignores `doAction()`, computes screen coordinates from `(hyprctl activewindow -j bbox + AT-SPI2 component extents)` and injects pointer/keyboard events via **`wlrctl`** and **`wtype`** (unprivileged Wayland virtual-input protocols—**never** blanket `/dev/uinput` root access).
4. **Tier 3 — Cropped `grim` + Remote VLM Ring-Buffer (`Canvas / Games / Opaque Apps Only`):**
   - Captures **only** the target window's bounding box via `grim -g "<x>,<y> <w>x<h>" -` (downscaled to max `1280px` longest edge, WebP/PNG) and sends to the user's configured remote VLM. *(Local OmniParser V2 is explicitly banned on 4–8 GB hosts to prevent OOM/swap thrashing.)*
   - **2-Frame Ring-Buffer (Zero Screenshot-History Bloat):** `FrameRingBuffer` holds at most **2 frames** in RAM (`prev_frame`, `curr_frame` for post-action visual diff verification). Immediately after step verification, the raw Base64 image bytes are **purged** from the LLM message array and replaced with a 1-line text summary (`"[Step 4 verified: Export modal closed, file saved]"`), keeping context flat over 50+ step tasks.

### 4.3 Security Boundaries & 1-Click Rollback Stack
- **`bwrap` (0.40 MB PSS verified) + Landlock:** Every shell/file actuator runs with `--ro-bind / / --tmpfs /home --proc /proc --dev /dev --die-with-parent`, selectively binding only the active project worktree. `~/.ssh`, `~/.aws`, `~/.gnupg`, `.env`, and browser cookie directories are completely invisible.
- **Polkit Only:** Privileged system actions escalate strictly through Polkit (`pkexec` / `org.freedesktop.PolicyKit1`), never passwordless `sudo`.
- **Git-Worktree 1-Click Rollback:** Before any bot modifies a Git repository, `sandbox.rs` creates an isolated worktree (`git worktree add ~/.local/share/omarchy-bot/worktrees/<task_id> -b omarchy-bot/<task_id>`). Non-git file deletions route through `trash-cli` instead of `rm`. Users can revert an entire bot task in one click (`[ Undo ]` on the avatar or `omarchy-bot undo <task_id>`).
- **Inline HITL `ApprovalCard.qml`:** Any mutating Tier 2/3 GUI click on an external/sensitive window, outbound network action, or destructive file op pauses the bot and materializes an inline approval card directly anchored to its 96×96 avatar.

### 4.4 Exact Data Models

#### Rust Structs (`actuators/wayland-control/src/lib.rs`)
```rust
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum CuTier {
    Tier0CliDbus,
    Tier1CompositorIpc,
    Tier2AtSpi2,
    Tier3CroppedVision,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrunedA11yNode {
    pub id: String,              // Compact turn-local ID: "e1", "e2"...
    pub role: String,            // "push-button" | "entry" | "link" | ...
    pub name: String,            // Truncated <= 80 chars
    pub value: Option<String>,   // Redacted if role == "password-text"
    pub bbox: [i32; 4],          // [x, y, w, h] relative to output
    pub actions: Vec<String>,    // ["click", "focus"]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum CuAction {
    CliCommand { program: String, args: Vec<String>, worktree: Option<String> },
    WorkspaceDispatch { app_class: String, workspace: String },
    AtSpiAction { node_id: String, action: String },
    AtSpiSetText { node_id: String, text: String },
    WaylandClick { x: i32, y: i32, button: String },      // Executed via wlrctl
    WaylandType { text: String },                         // Executed via wtype
    VisionInspect { window_addr: String, prompt: String },// Cropped grim -> remote VLM
}

/// Strictly bounded 2-frame ring-buffer: prevents Base64 screenshot RAM/token leaks
pub struct FrameRingBuffer {
    slots: [Option<Vec<u8>>; 2],
    head: usize,
    max_frame_bytes: usize, // Default 512 KB (downscaled WebP/PNG)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitlApprovalRequest {
    pub approval_id: String,
    pub bot_id: String,
    pub tier: CuTier,
    pub risk_level: String,      // "low" | "medium" | "high"
    pub summary: String,         // e.g. "Click 'Publish' in Chromium (workspace special:omarchy-bot)"
    pub diff_preview: Option<String>,
    pub worktree_branch: Option<String>,
    pub timeout_secs: u64,       // Auto-deny on timeout
}
```

#### SQLite Schema (`daemon/migrations/004_cu_audit.sql`)
```sql
CREATE TABLE cu_audit_log (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id         TEXT NOT NULL,
    bot_id          TEXT NOT NULL,
    tier            INTEGER NOT NULL CHECK (tier BETWEEN 0 AND 3),
    action_json     TEXT NOT NULL,
    target_window   TEXT,
    hitl_approval_id TEXT,
    status          TEXT NOT NULL,     -- 'ok' | 'denied' | 'failed' | 'rolled_back'
    latency_ms      INTEGER NOT NULL,
    tokens_used     INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL
);

CREATE TABLE worktree_checkpoints (
    task_id         TEXT PRIMARY KEY,
    bot_id          TEXT NOT NULL,
    repo_root       TEXT NOT NULL,
    worktree_path   TEXT NOT NULL,
    branch_name     TEXT NOT NULL,
    base_commit     TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'active', -- 'active' | 'merged' | 'rolled_back'
    created_at      INTEGER NOT NULL
);
```

### 4.5 UI Interactions (`ApprovalCard.qml` & Rollback UX)
When a bot triggers a guarded Computer Use action or finishes a Git-worktree edit, the 96×96 floating avatar materializes an inline `ApprovalCard.qml` (click-through outside its bounds via `PanelWindow.mask`):

```text
┌────────────────────────────────────────────────────────────────────┐
│  [!] APPROVAL REQUIRED • coder-1 (Tier 2: AT-SPI2 / Git Worktree)  │
│  Action: Apply 3 file edits & click "Create Pull Request"          │
│  Target: Firefox (workspace: special:omarchy-bot) • Node: e14      │
│  Sandbox: bwrap (no ~/.ssh) • Branch: omarchy-bot/t_0942           │
├────────────────────────────────────────────────────────────────────┤
│  Diff: +42 / -11 lines across 3 files (daemon/src/guards.rs ...)   │
├────────────────────────────────────────────────────────────────────┤
│   [ Approve ]   [ Deny ]   [ Inspect / Watch ]   [ 1-Click Undo ]  │
└────────────────────────────────────────────────────────────────────┘
```

- **1-Click Undo:** Clicking `[ 1-Click Undo ]` (or running `omarchy-bot undo t_0942`) runs `git worktree remove --force <path>` + `git branch -D omarchy-bot/t_0942` (or `trash-restore` for non-git files), logs `rolled_back` to `cu_audit_log`, and dismisses the avatar.

### 4.6 RAM & Token Budgets (Engine 4)
- **RAM:**
  - Tier 0 & Tier 1: **< 5 MB** total (event-driven `.socket2.sock` reader + short-lived CLI calls).
  - Tier 2 (AT-SPI2): **15–40 MB** transient during tree fetch; pruned struct held in memory is **< 64 KB**.
  - Tier 3 (Cropped `grim` + Ring-Buffer): **< 25 MB** peak (2 frames × ≤512 KB + `grim` transient process); **0 MB** retained in history.
  - `bwrap` sandbox: **0.40 MB PSS** (verified).
- **Tokens:**
  - Tier 0: **0** vision tokens (~30–100 text tokens).
  - Tier 1: **~50–150** text tokens (window list JSON delta).
  - Tier 2: **< 1,500** text tokens (pruned interactive AT-SPI2 nodes); **0** vision tokens.
  - Tier 3: **~400–1,200** vision tokens per cropped window frame, immediately evicted after verification (**80–95% fewer vision tokens** over multi-step tasks compared to full-screen screenshot-history agents).

---

## Cross-Engine Integration Checklist (Implementation Order)

1. **Migrations & Core Types:** Apply `002_skills_runtime.sql`, `003_mcp_hub.sql`, and `004_cu_audit.sql` to `blackboard.rs` (single-writer `mpsc` actor).
2. **Engine 2 (`tty_driver.rs` + `TermPane.qml`):** Implement `portable-pty` + `vt100` + `freebuff.toml` direct-binary profile, ad-row masking, `WAITING_FOR_INPUT` modal detector, and `foot -e tmux attach` fallback.
3. **Engine 1 & 3 (`skills.rs` + `mcp_router.rs` + `SkillTabDrawer.qml`):** Wire JIT `skill_load` / `skills_fts`, Streamable HTTP + `PR_SET_PDEATHSIG` `stdio` multiplexer, 5–10m idle reaper, and lazy QML drawer.
4. **Engine 4 (`actuators/wayland-control/` + `ApprovalCard.qml`):** Wire Tier 0–3 escalator, hidden Hyprland workspace, pruned AT-SPI2 + `wlrctl`/`wtype`, 2-frame `grim` ring-buffer, and Git-worktree 1-click rollback.
