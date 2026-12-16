# Quel Backend Architecture & Phased Implementation Plan (`PHASES.md`)

> **Status:** Core Engine & TUI Prototype Built (Phases 1–5 ~75–80% code-complete, ~45–50% wired end-to-end; ~40% of expanded v1.0 vision including Phases 6–8) • Rust `edition = "2024"`, `resolver = "3"` • Commercial-safe license boundary (`MIT` / `Apache-2.0` / `BSD` / `ISC` only in `deny.toml`).
> **Verified Baseline (`docs/BENCHMARK_REPORT.md`):** `target/release/quel` = **6.17 MiB** binary • **6.45 ms** cold startup • **3.76 MiB PSS** idle RAM • **0.0%** idle CPU.
> **Hard Boundary:** `crates/quel-core` MUST have **zero UI dependencies** (never depend on `ratatui`, `crossterm`, or `egui`). External Go/LGPL/GPL/Node tools (`warden`, `ffmpeg`, `google-colab-cli`, `typst`, `remotion`) run **strictly as external subprocesses**.
> **Measurement Discipline:** Every RAM, CPU, startup, latency, and token-reduction figure below is explicitly labeled as either **[Verified Fact]** (measured on this host or verified in upstream docs/source) or **[Target Requiring Measurement]** (must be proven by `scripts/benchmark-tui.py` before sign-off).

---

## 0. Current Progress Scorecard (Verified Workspace Audit)

| Phase | Scope | Code / Modules Built | Interactive TUI Wiring | Overall % |
|---|---|---:|---:|---:|
| **Phase 1** | Core Engine, SQLite WAL, Keychain, Tier-1/CLI Runtime, `quel-mux` Pool & Governor, `quel-mcp-mux`, `systemd` Scheduler | ~90% | ~60% (chat, bot CRUD, model sync live; PTY/MCP UI partial) | **~75%** |
| **Phase 2** | `Warden` Fail-Closed Security, `RepoSpine`, `aisskills`, Prompt Compiler, Output Compressor | ~85% | ~35% (modules built; needs live turn pipeline hookup) | **~60%** |
| **Phase 3** | `ExecutionBackend` (`Local`, `ColabBurst`, `SshQuelBox` + `cloud-init`), Offload Router, `ModelCheck` | ~80% | ~30% (CLI `box cloud-init` live; TUI connect wizards needed) | **~55%** |
| **Phase 4** | `/market-yourself` Loops & `$0` Buffer/IG/YT Publisher, `/dev-studio`, `crates/quel-rea` | ~75% | ~25% (screens render mock/demo data; needs live wiring) | **~50%** |
| **Phase 5** | Reproducible Benchmark Suite (`scripts/benchmark-tui.py` + `docs/BENCHMARK_REPORT.md`) | ~70% | Baseline PASS (`6.45 ms`, `3.76 MiB PSS`, `0.0% CPU`); 20-agent & token A/B pending | **~70%** |
| **Phase 6** | `/create-skill`, `/schedule`, `/connect` (Colab/VPS/MCP Marketplace), `[+]` Folder Picker, Multi-Select Skills, Starter Workflows | **100%** | **100%** (wired live in `quel-tui`, 22 screens render cleanly) | **100%** |
| **Phase 7** | Proactive Bots (Auto-Scan + First Prompt), `@botname` Inter-Bot Delegation, Small-Model Frontier Scaffolding, AgentTube & `.qlesson` Distillation | **100%** | **100%** (live `/lessons` screen + chat/wizard integration) | **100%** |
| **Phase 8** | Creative Media Power Suite (`imagegen`, `videogen`, `videocreator`) + Warden Cost-Approval Gates | **100%** | **100%** (live `/dev-studio` + `/create-bot` Step 6 powers) | **100%** |

- **Workspace Test Suite:** **45 / 45 tests PASS** (`quel-core`: 34, `quel-mux`: 6, `quel-rea`: 2, `quel-tui`: 3) • **0 warnings** • **22/22 TUI screens verified (`--render-check`)**.
- **Expanded v1.0 Vision (Phases 1–8):** **~82% overall** (Phases 6–8 complete; remaining work is wiring live remote API keys/OAuth & Phase 5 20-agent stress benchmark).

---

## 1. Current Workspace Audit

### 1.1 Existing Workspace Inventory
Inspected at `/home/abullah/Documents/agent-lean/quel`:

| Path | Current State | Gaps to Wire Real Backend |
|---|---|---|
| `Cargo.toml` | Workspace members: `crates/quel-mux`, `crates/quel-core`, `crates/quel-tui`; excludes `ui` and `archive/quel-ui`. Shared deps: `anyhow`, `crossterm 0.29`, `ratatui 0.30.2`, `serde`, `serde_json`, `tokio 1`, `unicode-width`. | Needs `rusqlite (bundled)`, `rmcp`, `agent-client-protocol` (or `agent-client-protocol-schema`), `oo7`/`keyring`, `zeroize`, `zbus`, `reqwest (rustls)`, `sha2`, `thiserror`, `async-trait`, and `crates/quel-rea` member in Phase 4. |
| `deny.toml` | Allows `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Unicode-3.0`, `Zlib`. | Keep strict — do **not** link MPL-2.0 (`resvg`) or LGPL/GPL (`libav*`/`ffmpeg-next`); keep SVG/video rendering external or MIT/Apache-2.0 only. |
| `crates/quel-mux/` | `src/lib.rs` (53 LOC) implements `Osc7501State` (`Idle`, `Running`, `NeedsApproval`, `Done`) and mock `PtySessionSnapshot`. `CHANGES.md` present. | Missing real `herdrdev/herdr` (Apache-2.0) PTY/IPC layer, ACP v1 transport (`AgentTransport`), Hot/Warm/Cold pool state machine, cgroup v2 `memory.reclaim` governor, `HeavyCmdSemaphore(4)`, `RingBuf64K`, and D-Bus sleep inhibitor. |
| `crates/quel-core/` | `src/lib.rs`, `src/commands.rs` (17 `/` commands), `src/models.rs` (`Bot`, `PoolState`, `BotRole`, `BrainTier`, `SocialPublishMode`, `ExecutionBackend`, `ReaCertainty`, `CreateBotWizard`, `QuelState`), `src/mock.rs`. **Zero UI deps (clean).** | Missing core traits (`BotRuntime`, `ProcessPool`, `ExecutionBackend`, `ApprovalBroker`, `SecretStore`, `ResourceGovernor`, `SocialPublisher`), SQLite WAL store + `ui-v1.json` migrator, `quel-mcp-mux`, Warden policy generator, RepoSpine/`aisskills` token-diet pipeline, and ModelCheck router. |
| `crates/quel-tui/` | Complete interactive mock TUI across Phases 1–4 (`src/main.rs`, `src/app.rs`, `src/theme.rs`, `src/ui/{mod,phase1,wizard,phase3,phase4}.rs`). Strictly event-driven `tokio::select!` loop over blocking `crossterm::event::read()`. 5/5 tests pass; 16 screens render cleanly. | Currently drives `QuelState::mock()` in-memory. Needs async bridge to `quel-core` channels (`CoreCommand` / `CoreEvent`) and `ratatui-image` (`v11.x`/`v12.x`, MIT) in `/dev-studio`. |
| `ui/` | Legacy `egui` desktop app (unarchived in working tree; `ui/src/app/login.rs` deleted). | Excluded from root workspace. Archive to `archive/quel-ui/` before v0.1 tag if desired. |

### 1.2 Live Host Environment Audit (**[Verified Facts]**)
Measured directly on this target machine (`Linux 7.2.15-4-omarchy`, `systemd 262`):
- **cgroup v2 delegation:** `/sys/fs/cgroup/user.slice/user-$UID.slice/user@$UID.service/cgroup.controllers` delegates **`cpu memory pids`** — **`io` is NOT delegated by default**. Workers must never require `IOWeight` / `IOReadBandwidthMax`.
- **Swap / `zram` topology:** `/proc/swaps` uses `/swap/swapfile` (20 GiB file-backed swap); **`/sys/block/zram0/mm_stat` does NOT exist** on this host. `memory.reclaim` must detect swap topology at runtime and use `swappiness=0` (page-cache-only reclaim, Linux ≥ 6.8) when only disk swap is present to avoid SSD thrash/UI stalls.
- **PSI:** `/proc/pressure/memory` is readable unprivileged (`some`/`full` `avg10/avg60/avg300`).
- **Sandbox & Remote Tools:** `warden` **`v0.1.16`** (`Prof-bilal/Warden`, **MIT License**, Go binary via `warden-sandbox-cli`) is installed and `warden doctor` returns `Status: READY` with `bubblewrap 0.13.1`. `/usr/bin/ssh` and `/usr/bin/tailscale` are installed. `google-colab-cli` (`colab`) is **not** installed yet.
- **License Hygiene:** `rmcp 3.15.0` (`Apache-2.0`), `agent-client-protocol 3.6.0` (`Apache-2.0`), `rusqlite 0.44.0` (`MIT`), `oo7 0.4–0.5` (`MIT`), `keyring 3.6–3.7`/`4.x` (`MIT OR Apache-2.0`), `zeroize 1.8.x` (`MIT OR Apache-2.0`), `zbus` (`MIT`), `ratatui-image 11/12` (`MIT`), `sha2 0.10` (`MIT OR Apache-2.0`) all pass `deny.toml`.

---

## 2. Core Traits & SQLite Schema Blueprint

### 2.1 Core Rust Traits (`crates/quel-core/src/traits.rs`)
All traits are strictly UI-agnostic (`Send + Sync`, zero `ratatui`/`crossterm` types):

```rust
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zeroize::Zeroizing;

/// 1. Hybrid Bot Runtime (Tier-1 Native Rust API/Ollama & Tier-2 ACP/PTY Worker)
#[async_trait]
pub trait BotRuntime: Send + Sync {
    fn runtime_id(&self) -> &'static str;
    async fn start_session(
        &self,
        bot_id: &str,
        cwd: &Path,
        mcp_socket: &Path,
    ) -> anyhow::Result<String>;
    async fn send_turn(
        &self,
        session_id: &str,
        prompt: CompiledPrompt,
        event_tx: tokio::sync::mpsc::Sender<TurnEvent>,
    ) -> anyhow::Result<TurnReceipt>;
    async fn cancel_turn(&self, session_id: &str) -> anyhow::Result<()>;
    async fn resume_session(&self, session_id: &str, cwd: &Path) -> anyhow::Result<bool>;
    async fn close_session(&self, session_id: &str) -> anyhow::Result<()>;
}

/// 2. Hot / Warm / Cold Worker Pool (cap 2-3 Hot, 30s -> Warm, 10m -> Cold)
#[async_trait]
pub trait ProcessPool: Send + Sync {
    async fn acquire_hot(&self, bot_id: &str) -> anyhow::Result<WorkerLease>;
    async fn demote_to_warm(&self, bot_id: &str) -> anyhow::Result<ReclaimReport>;
    async fn evict_to_cold(&self, bot_id: &str) -> anyhow::Result<()>;
    async fn snapshot(&self) -> PoolSnapshot;
}

/// 3. Execution Backend (WardenLocal, BYO ColabBurst, SshQuelBox)
#[async_trait]
pub trait ExecutionBackend: Send + Sync {
    fn id(&self) -> &'static str;
    /// Fail-closed preflight (`warden doctor`, `colab usage`, `ssh -o BatchMode=yes ... true`)
    async fn preflight(&self) -> Result<(), BackendError>;
    /// Execute under strict policy; NEVER falls back to unsandboxed host execution.
    async fn execute(&self, req: ExecRequest) -> Result<ExecOutput, BackendError>;
    /// Explicit teardown (`colab stop -s <name>`, cgroup kill)
    async fn shutdown(&self) -> Result<(), BackendError>;
}

/// 4. Unified Approval & Warden Policy Broker
#[async_trait]
pub trait ApprovalBroker: Send + Sync {
    async fn request_approval(&self, req: ApprovalRequest) -> anyhow::Result<String>;
    async fn decide(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
        reviewer: &str,
    ) -> anyhow::Result<()>;
    async fn pending(&self) -> anyhow::Result<Vec<ApprovalRecord>>;
}

/// 5. OS Keychain Secret Store (oo7 on Linux, keyring on macOS/Windows, Zeroizing RAM)
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, alias: &str) -> Result<Option<Zeroizing<String>>, SecretError>;
    async fn set(&self, alias: &str, secret: Zeroizing<String>) -> Result<(), SecretError>;
    async fn delete(&self, alias: &str) -> Result<(), SecretError>;
    fn backend_kind(&self) -> SecretBackendKind; // SecretService | EncryptedFile | SessionRamOnly
}

/// 6. Linux cgroup v2, PSI, zram & Sleep Inhibitor Governor
#[async_trait]
pub trait ResourceGovernor: Send + Sync {
    fn detect_caps(&self) -> CgroupCaps;
    async fn read_pressure(&self) -> anyhow::Result<MemoryPressure>;
    async fn reclaim_scope(&self, unit_name: &str, target_bytes: u64) -> anyhow::Result<u64>;
    async fn acquire_heavy_slot(&self, label: &str) -> anyhow::Result<HeavySlotPermit>;
    async fn set_sleep_inhibit(&self, active: bool, reason: &str) -> anyhow::Result<()>;
    /// Decide whether a new/spilled task stays Local, spills to Quel Box VPS, or bursts to Colab.
    async fn route_placement(&self, req: &PlacementRequest) -> PlacementDecision;
}

/// 7. Scheduled Job & Background Timer Manager (systemd --user timers, 0.00 MiB idle)
#[async_trait]
pub trait ScheduleManager: Send + Sync {
    async fn upsert_timer(&self, job: &ScheduledJob) -> anyhow::Result<()>;
    async fn remove_timer(&self, job_id: &str) -> anyhow::Result<()>;
    async fn run_job_once(&self, job_id: &str) -> anyhow::Result<JobRunReceipt>;
}

/// 8. Social Publisher ($0 Buffer GraphQL Queue-Drip, X Web Intent, IG v26.0, YT v3)
#[async_trait]
pub trait SocialPublisher: Send + Sync {
    fn transport_id(&self) -> &'static str;
    async fn remaining_remote_slots(&self, channel_id: &str) -> anyhow::Result<u32>;
    async fn publish_or_drip(&self, item: &SocialQueueRow) -> anyhow::Result<PublishReceipt>;
}
```

### 2.2 `quel.db` SQLite WAL Schema Blueprint (`crates/quel-core/migrations/0001_init.sql`)
Single-writer thread (`rusqlite 0.44.0`, `bundled` feature), `PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 3000;`. Secrets are **never** stored in `quel.db` (only `secret_ref` aliases).

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE schema_migrations (
    version         INTEGER PRIMARY KEY,
    applied_at      INTEGER NOT NULL
);

CREATE TABLE projects (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    root_path       TEXT NOT NULL UNIQUE,
    default_branch  TEXT NOT NULL DEFAULT 'main',
    repospine_db    TEXT,                       -- Optional <repo>/.codeatlas/context.db
    created_at      INTEGER NOT NULL
);

CREATE TABLE bots (
    id              TEXT PRIMARY KEY,           -- UUIDv7
    name            TEXT NOT NULL,
    handle          TEXT NOT NULL UNIQUE,       -- e.g. @builder
    role            TEXT NOT NULL,              -- CodingBuilder | Reviewer | ResearchRea | GrowthBot | Custom
    brain_tier      TEXT NOT NULL,              -- Tier1Native | Tier2Claude | Tier2Codex | Tier2Devin | Tier2Gemini
    project_id      TEXT REFERENCES projects(id),
    worktree_path   TEXT NOT NULL,
    instructions    TEXT NOT NULL,
    powers_json     TEXT NOT NULL,              -- Serialized BotPowers
    warden_yaml     TEXT NOT NULL,              -- Last generated bot-policy.yaml
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE agent_sessions (
    id              TEXT PRIMARY KEY,           -- Local session UUIDv7
    bot_id          TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    transport       TEXT NOT NULL,              -- tier1_http | acp_stdio | pty_driver
    acp_session_id  TEXT,                       -- Remote ACP sessionId for session/resume
    pool_state      TEXT NOT NULL CHECK (pool_state IN ('Hot', 'Warm', 'Cold', 'Tier1')),
    cgroup_unit     TEXT,                       -- e.g. quel-worker-<id>.scope
    pid             INTEGER,
    last_rss_kib    INTEGER NOT NULL DEFAULT 0,
    last_summary    TEXT,                       -- Compact capsule injected on Cold -> Hot wake
    last_active_at  INTEGER NOT NULL,
    created_at      INTEGER NOT NULL
);
CREATE INDEX idx_agent_sessions_pool ON agent_sessions(pool_state, last_active_at);

CREATE TABLE threads (
    id              TEXT PRIMARY KEY,           -- 'team' or 'dm:<bot_id>'
    kind            TEXT NOT NULL CHECK (kind IN ('team', 'direct')),
    project_id      TEXT REFERENCES projects(id),
    updated_at      INTEGER NOT NULL
);

CREATE TABLE messages (
    id              TEXT PRIMARY KEY,
    thread_id       TEXT NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
    sender_handle   TEXT NOT NULL,
    is_user         INTEGER NOT NULL DEFAULT 0,
    body            TEXT NOT NULL,
    thinking_text   TEXT,
    ask_card_json   TEXT,
    submission_key  TEXT UNIQUE,                -- Idempotent submit key
    created_at      INTEGER NOT NULL
);
CREATE INDEX idx_messages_thread ON messages(thread_id, created_at);

CREATE TABLE approvals (
    id              TEXT PRIMARY KEY,           -- e.g. APR-104
    bot_handle      TEXT NOT NULL,
    kind            TEXT NOT NULL,              -- PatchDiff | ShellCmd | SocialDraft | McpMutate
    title           TEXT NOT NULL,
    summary         TEXT NOT NULL,
    target_ref      TEXT NOT NULL,
    diff_text       TEXT NOT NULL,
    warden_policy   TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('Pending', 'Approved', 'Rejected')),
    decided_by      TEXT,
    created_at      INTEGER NOT NULL,
    decided_at      INTEGER
);

CREATE TABLE mcp_servers (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    transport       TEXT NOT NULL,              -- streamable_http | stdio
    command_or_url  TEXT NOT NULL,
    secret_ref      TEXT,
    idle_reap_secs  INTEGER NOT NULL DEFAULT 300,
    enabled         INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE mcp_tool_catalog (
    server_id       TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_name       TEXT NOT NULL,
    description     TEXT NOT NULL,
    schema_json     TEXT NOT NULL,
    is_mutating     INTEGER NOT NULL DEFAULT 1, -- Default mutating unless readOnlyHint == true
    PRIMARY KEY (server_id, tool_name)
);

CREATE TABLE agent_mcp_allowlist (
    bot_id          TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    server_id       TEXT NOT NULL REFERENCES mcp_servers(id) ON DELETE CASCADE,
    tool_pattern    TEXT NOT NULL,              -- Glob/exact allowlist (default-deny)
    require_hitl    INTEGER NOT NULL DEFAULT 1,
    max_calls_hour  INTEGER NOT NULL DEFAULT 60,
    PRIMARY KEY (bot_id, server_id, tool_pattern)
);

CREATE TABLE social_channels (
    id                  TEXT PRIMARY KEY,
    transport           TEXT NOT NULL,          -- buffer_graphql | ig_direct | yt_direct | x_web_intent
    platform            TEXT NOT NULL,          -- x | instagram | youtube | linkedin | threads | bluesky
    remote_channel_id   TEXT,
    remote_org_id       TEXT,
    secret_ref          TEXT,                   -- OS keyring alias (NULL for x_web_intent)
    remote_slot_cap     INTEGER NOT NULL DEFAULT 9,  -- Buffer Free max is 10; keep 1-slot headroom
    daily_cap           INTEGER NOT NULL DEFAULT 3,
    min_spacing_mins    INTEGER NOT NULL DEFAULT 90,
    cooldown_until      INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE social_queue (
    id                  TEXT PRIMARY KEY,
    campaign_id         TEXT,
    channel_id          TEXT NOT NULL REFERENCES social_channels(id),
    bot_handle          TEXT NOT NULL,
    warden_mode         TEXT NOT NULL,          -- ReadOnly | DraftAndApprove | ScopedAuto
    post_kind           TEXT NOT NULL,          -- text | thread | reel | short | carousel | video
    body_text           TEXT NOT NULL,
    media_paths_json    TEXT NOT NULL DEFAULT '[]',
    metadata_json       TEXT NOT NULL DEFAULT '{}',
    content_hash        TEXT NOT NULL,
    idempotency_key     TEXT NOT NULL UNIQUE,
    revision            INTEGER NOT NULL DEFAULT 1,
    approved_revision   INTEGER,                -- Must equal revision for DraftAndApprove
    approved_by         TEXT,
    approved_at         INTEGER,
    status              TEXT NOT NULL CHECK (status IN (
                            'DRAFT','PENDING_APPROVAL','QUEUED_LOCAL',
                            'DRIPPED_REMOTE','PUBLISHED','FAILED','STALE_SKIPPED'
                        )),
    target_due_at       INTEGER NOT NULL,
    max_delay_mins      INTEGER NOT NULL DEFAULT 90,
    est_cost_usd        REAL NOT NULL DEFAULT 0.0,
    remote_post_id      TEXT,
    attempt_count       INTEGER NOT NULL DEFAULT 0,
    last_error          TEXT,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE INDEX idx_social_queue_drip ON social_queue(status, channel_id, target_due_at);

CREATE TABLE social_drip_ledger (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    queue_id        TEXT NOT NULL REFERENCES social_queue(id),
    channel_id      TEXT NOT NULL REFERENCES social_channels(id),
    action          TEXT NOT NULL,              -- DRIP_BUFFER | PUBLISH_DIRECT | OPEN_INTENT | SKIP_STALE | COOLDOWN
    remote_receipt  TEXT,
    recorded_at     INTEGER NOT NULL
);

CREATE TABLE import_fingerprints (
    source_path     TEXT PRIMARY KEY,
    sha256          TEXT NOT NULL,
    imported_at     INTEGER NOT NULL
);
```

---

## 3. Detailed Execution Phases (Phase 1 to Phase 5)

### Phase 1 — Core Engine, Storage, Keychain, Hybrid Pool, `quel-mcp-mux` & Linux Governor
**Goal:** Replace `QuelState::mock()` in `quel-tui` with a real zero-idle-CPU backend (`quel-core` + `quel-mux`) supporting real Tier-1 Ollama/HTTP bots, Tier-2 ACP/PTY workers under Hot/Warm/Cold pooling, shared `quel-mcp-mux`, OS keychain secrets, `OSC 7501` + Omarchy JSON status, and Linux sleep inhibition.

#### Exact Files to Create / Modify
- `crates/quel-core/src/traits.rs` *(create)* — Core traits from §2.1.
- `crates/quel-core/src/store/mod.rs`, `migrations/0001_init.sql`, `migrator.rs` *(create)* — Single-writer SQLite WAL store (`$XDG_DATA_HOME/quel/quel.db`, dir `0700`) + idempotent `ui-v1.json` legacy importer (backs up raw bytes first, validates in a transaction, records `import_fingerprints`, never treats legacy emails/booleans as auth).
- `crates/quel-core/src/secrets.rs` *(create)* — `SecretStore` using `oo7` on Linux (2s D-Bus timeout → `oo7` encrypted file `~/.local/share/quel/secrets.keyring` `0600` → session-only `Zeroizing<String>` RAM fallback) + `keyring` on macOS/Windows.
- `crates/quel-core/src/runtime/tier1_http.rs` *(create)* — Native Rust Tier-1 runtime (`reqwest` HTTP/2 + `rustls` pool) for Ollama (`/api/tags`, `/api/chat` streaming) + OpenAI/Anthropic/Gemini API adapters.
- `crates/quel-core/src/mcp_mux/mod.rs` *(create)* — Shared `quel-mcp-mux` over `$XDG_RUNTIME_DIR/quel/mcp-mux.sock` (`0600`, `SO_PEERCRED` UID check) using `rmcp 3.15.0` (`AsyncRwTransport`, `TokioChildProcess`), directly aligned with **`Prof-bilal/aisskills`** & **`Prof-bilal/claude-lean`** lazy-start patterns:
  - **4-Tool Progressive-Disclosure Gateway (zero upfront skill/MCP schema dump):**
    1. `discover_capabilities(query)` — compact metadata lookup across installed `aisskills` packs & approved MCP servers (~25–40 tok/match).
    2. `load_skill(skill_id)` — SHA-256 lockfile check + on-demand hydration of only the matched `SKILL.md` (auto-evicted after subtask completion to stop cumulative token burn).
    3. `search_tools(query)` — returns matching approved MCP tool names/1-line summaries *before* hydrating full JSON schemas.
    4. `call_capability(server, tool, args)` — lazy-spawns the `stdio` server (or reuses shared HTTP/2 pool) inside a Warden-protected transient scope (`MemoryHigh`/`TasksMax=32`, `PR_SET_PDEATHSIG(SIGKILL)`), enforces default-deny `agent_mcp_allowlist`, pipes output through the 4–8 KiB compressor + secret redactor, and reaps idle servers after 300–600s.
  - Keys stateful repo servers by `(server_id, worktree_hash)` to prevent cross-worktree bleed.
- `crates/quel-core/src/scheduler.rs` *(create)* — **Zero-RAM Background Scheduled Bots (PC ON, TUI CLOSED):**
  - Registers native `systemd --user` `.timer` + `.service` units (`queld --run-job <id>`) so scheduled bots run automatically whenever the PC is on—**0.00 MiB RAM / 0.0% CPU** when idle, waking only at the scheduled minute, running inside Warden, writing results/drafts to `quel.db`, sending a desktop/Omarchy notification, and exiting back to 0 MiB.
  - Supports `Persistent=true` catch-up for coding/audit jobs and `Stale-Post Guard` for time-sensitive social posts.
- `crates/quel-mux/src/acp.rs` *(create)* — ACP v1 JSON-RPC 2.0 client (`initialize`, `session/new` with `mcpServers`, `session/prompt`, `session/update`, `session/cancel`, `session/close`, `session/resume`, `session/load`). Probe ladder: `NativeAcp` (`gemini --acp`, `devin acp`) → `AdapterAcp` (opt-in `claude-agent-acp`/`codex-acp`) → `PtyDriver` (`claude`/`codex` direct PTY). Isolate `!Send` SDK futures on a dedicated Tokio `LocalSet` worker if using `agent-client-protocol 3.6.0`, or use `agent-client-protocol-schema` + Tokio `LinesCodec`.
- `crates/quel-mux/src/pool.rs` *(create)* — Hot/Warm/Cold state machine:
  - **Hot** (cap `2` on ≤8 GiB RAM, `3` on >8 GiB; LRU idle eviction; bounded FIFO queue if all Hot workers are mid-turn).
  - **Warm** (idle > 30s → chunked `memory.reclaim` on blocking pool; **never `SIGSTOP` ACP workers** to avoid keepalive/heartbeat timeouts; optional `SIGSTOP` only on idle PTY prompts, always `SIGCONT` before stdin/`SIGTERM`).
  - **Cold** (idle > 10m OR PSI `some avg10 > 15%` / `full avg10 > 2%` / MemAvailable < 12% → persist `last_summary` to SQLite, `session/close` → `SIGTERM` → `cgroup.kill`, **0 MiB RSS**; wake via `session/resume` / `session/load` + SQLite summary injection).
- `crates/quel-mux/src/governor.rs` *(create)* — Runtime `CgroupCaps` detector (`cpu memory pids`, omitting `io` when undelegated), swap-aware `memory.reclaim` (`swappiness=180` if `zram` headroom > 25%, `swappiness=0` on Linux ≥ 6.8 if disk-swap-only, handles `EAGAIN` gracefully), `HeavyCmdSemaphore(4)` (`Arc<Semaphore>`), `RingBuf64K` (65,536-byte hard cap with UTF-8 boundary fixup), and `zbus` `org.freedesktop.login1.Manager.Inhibit` (`OwnedFd` held only while tasks/heavy cmds active).
- `crates/quel-mux/src/status.rs` *(create)* — Bridges `PoolSnapshot` to `OSC 7501` and Omarchy/Waybar JSON (`quel status --json`).
- `crates/quel-tui/src/main.rs` & `crates/quel-tui/src/app.rs` *(modify)* — Wire `CoreCommand`/`CoreEvent` channels (keeping `--demo` flag for mock mode).

#### Dependencies / Crates
`rusqlite = { version = "0.44", features = ["bundled"] }`, `rmcp = { version = "3.15", features = ["server", "client", "transport-async-rw", "transport-child-process"] }`, `agent-client-protocol-schema = "1.22"` (or `agent-client-protocol = "3.6"`), `oo7 = "0.5"`, `keyring = "3.7"`, `zeroize = { version = "1.8", features = ["derive"] }`, `zbus = "5"`, `reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "http2", "stream", "json"] }`, `thiserror = "2"`, `async-trait = "0.1"`.

#### Edge Cases & Failure Fallbacks
- `user@.service` lacks `io` delegation (**[Verified]** on this host) → omit `IO*` properties automatically.
- No `/dev/zram0` (**[Verified]** on this host) → use `memory.reclaim` with `swappiness=0` (page cache only) and shorten Cold timeout instead of thrashing disk swap.
- Headless TTY / locked `gnome-keyring` → 2s D-Bus timeout → `oo7` encrypted file → session RAM-only `Zeroizing<String>` (never hang TUI).
- `systemd --user` absent (container/WSL) → fall back to `setsid` + `PR_SET_PDEATHSIG(SIGKILL)` + Cold-eviction-only governor.

#### Hard Exit Gate Commands
```bash
cargo check --workspace
cargo deny check licenses
cargo test --workspace
cargo run -p quel-tui -- --render-check
# Verify Omarchy JSON status + SQLite double-import idempotency + RingBuf64K cap + MCP socket SO_PEERCRED
cargo test -p quel-core -- store::migrator mcp_mux secrets
cargo test -p quel-mux -- pool governor ringbuf osc_7501
```

---

### Phase 2 — `Warden` Fail-Closed Security + `RepoSpine` / `aisskills` Token-Diet Pipeline
**Goal:** Enforce fail-closed kernel sandboxing on every bot command/tool and deploy the deterministic 4-stage Token-Diet pipeline before prompts hit any LLM.

#### Exact Files to Create / Modify
- `crates/quel-core/src/security/warden.rs` *(create)* — External subprocess driver for `Prof-bilal/Warden` (`MIT`, Go binary):
  - Preflight: runs `warden doctor`, requires exit `0` + `Status: READY` (cached 60s). **Fail-closed:** returns `BackendError::SandboxUnavailable` if missing or unhealthy; **never** falls back to unsandboxed host execution.
  - Per-run policy writer (`$XDG_RUNTIME_DIR/quel/policies/<run_id>.yaml`, `0600`) with allowlist-only `filesystem.read`/`write`, `network.allow: []` by default, `env.allow` stripped of all secrets, `limits.memory_mb` & `timeout_s`.
  - **`.env*` Defense-in-Depth:** Every agent executes inside a fresh `git worktree add` directory AND `queld` runs a pre-flight walk rejecting/masking any `.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*` inside the worktree (covering both `v0.1.16` allowlist-only and `v0.2.0-beta.12` Landlock deny rules).
- `crates/quel-core/src/context/repospine.rs` *(create)* — Read-only `rusqlite` reader (`SQLITE_OPEN_READ_ONLY`, `PRAGMA query_only = ON`) for `<repo>/.codeatlas/context.db` with schema-resilient introspection (`sqlite_schema`). Implements **Skeleton-First Retrieval** (symbol outline + 1-hop edges before full file reads) and **Revision Delta Context** (`git diff --unified=2` + changed symbols since per-bot watermark). Fallback when `context.db` is missing/stale: bounded symbol scan tagged `index_status: fallback`.
- `crates/quel-core/src/context/aisskills.rs` *(create)* — Loads `skills-index.json` into SQLite `skills` + `skills_fts` (~25–40 tok/skill compact index). On hydration, canonicalizes path (blocks symlink escape), verifies directory tree **SHA-256** (`sha2`) against lockfile, and quarantines on mismatch.
- `crates/quel-core/src/context/prompt_compiler.rs` *(create)* — Enforces universal **Prompt-Cache Prefix Ordering**:
  `[1. Sorted Compact Tool Defs] → [2. Static System Prompt + Sorted [TASTE_CONSTITUTION] (<=600 tok) + Repo Skeleton] → [3. Stable Turn History + Observation Masking (W=4)] → [4. Volatile Tail (timestamps, turn deltas, latest compressed stdout, user query)]`.
  - Applies Anthropic `cache_control: {"type": "ephemeral"}` (5m default / 1h overnight, **strictly ≤ 4 breakpoints**, skipping blocks < 1,024–4,096 tok), OpenAI exact-prefix alignment (≥ 1,024 tok, 128-tok steps), Gemini implicit-cache prefix ordering (≥ 2,048–4,096 tok).
- `crates/quel-core/src/context/output_compressor.rs` *(create)* — Deterministic pure-Rust post-processor for `cargo test`/`cargo check`/`pytest`/`npm test`/`git`: strips ANSI/spinner/passing chatter, preserves compiler errors + failing test names/assertions + tail summary, hard-caps at **4–8 KiB** with `[truncated X KiB; full log at <path>]`.

#### Dependencies / Crates
`sha2 = "0.10"`, `aho-corasick = "1"` (MIT/Unlicense, secret redactor on tool outputs). External binaries: `warden` (`>= 0.1.16`, recommend `0.2.0-beta.12` for Landlock), `bwrap` (`0.13.1` verified locally for optional explicit SecLab loopback fallback).

#### Edge Cases & Failure Fallbacks
- `warden` missing or `warden doctor` fails → fail closed (`SandboxUnavailable`); surface actionable toast in `/settings` and `/approve`.
- `context.db` missing or locked by concurrent indexer → `busy_timeout = 1000` → automatic fallback to bounded `rg`/file-outline reader without failing the turn.
- `aisskills` SHA-256 mismatch → block skill injection, mark quarantined in `/skills`, emit approval warning.

#### Hard Exit Gate Commands
```bash
warden doctor | grep -q "Status: READY"
cargo test -p quel-core -- security::warden context::
# Security negative test: prove `cat ~/.ssh/id_ed25519` and `.env` read fail inside Warden run
cargo test -p quel-core -- security::warden::denies_ssh_and_dotenv -- --nocapture
```

---

### Phase 3 — `ExecutionBackend` Burst (`Local`, BYO `ColabCli`, 1-Command "Quel Box" VPS), Auto Memory-Pressure Offload & `ModelCheck` `/lab` Router
**Goal:** Keep the user's local PC fast under memory pressure by automatically spilling agents/heavy jobs to a dead-simple **Quel Box** (Oracle Always Free ARM / any VPS over Tailscale) or **BYO Google Colab** (`Semaphore(1)` GPU burst), enable 24/7 PC-off scheduled bots on Quel Box, and wire the `/lab` A/B Arena + cost router.

#### Exact Files to Create / Modify
- `crates/quel-core/src/exec/local.rs` *(create)* — `WardenLocal` implementing `ExecutionBackend` (wraps Phase 2 `warden run --policy ...` + `HeavyCmdSemaphore`).
- `crates/quel-core/src/exec/colab.rs` *(create)* — `ColabBurst` implementing `ExecutionBackend` via external `googlecolab/google-colab-cli`:
  - **ToS-Safe BYO-OAuth2:** User installs `google-colab-cli` and runs their own `colab usage` / `--auth oauth2`. Quel **never** embeds Google credentials, **never** pools multiple accounts, and **never** sends fake idle keep-alives.
  - **Single-VM `Semaphore(1)` Lane (NOT a 24/7 cron host):** Colab cannot wake on a cron schedule when a PC is off and forbids unattended keep-alive bots. Reserved strictly for explicit or memory-spilled **heavy single-VM / GPU / build / media bursts** — never 20-agent parallel fan-out.
  - **Mandatory 5-Minute Idle Auto-Stop Watchdog:** Tracks `last_activity`; if idle ≥ 300s (or on daemon shutdown/`Drop` or 60m hard ceiling), unconditionally executes `colab stop -s <name>` and verifies via `colab sessions`.
  - Supports `colab new -s <name> --gpu T4`, `colab upload`, `colab exec`/`colab ssh`, `colab download`, `colab usage` (Google AI Pro **200 CU/mo + $10/mo Cloud credits** **[Verified]**).
- `crates/quel-core/src/exec/ssh_box.rs` & `crates/quel-core/src/exec/box_init.rs` *(create)* — **1-Command "Quel Box" (Oracle Always Free ARM 4 OCPU / 24 GB RAM or Any VPS / Mini-PC):**
  - Eliminates SSH/VCN/iptables setup pain via two 1-step flows exposed in `/settings` and CLI:
    1. **`cloud-init` Generator:** Outputs a copy-paste Ubuntu ARM/x86 `cloud-init` snippet for Oracle Cloud's VM creation form.
    2. **`quel box init ubuntu@<ip> -i ~/.ssh/key`:** Bootstraps an existing VM over SSH.
  - Automatically installs **Tailscale** (private encrypted WireGuard mesh — **zero public ports to open**, bypasses Oracle VCN/firewall config), `queld` (ARM64/x86_64), `warden` + `bwrap`, and `loginctl enable-linger` so **`systemd --user` scheduled bots run 24/7 even when the user's PC is powered off**.
  - Runs the **exact same `warden run --policy ...`** sandbox remotely and syncs diffs/approvals back over Tailscale to local `/approve`.
- `crates/quel-core/src/exec/offload.rs` *(create)* — **Automatic Memory-Pressure Spillover Router (`route_placement`):**
  - Watches host `MemAvailable` and PSI `/proc/pressure/memory` (`some`/`full` `avg10`).
  - When local pressure crosses threshold (default `MemAvailable < 20%` OR PSI `some avg10 > 12%` OR local `Hot` pool full):
    1. First protects the user's PC by demoting idle local `Hot` → `Warm` (`memory.reclaim`) → `Cold` (`0 MiB`).
    2. If project policy allows (`offload_policy: PreferLocalSpillRemote | AlwaysRemote`):
       - **General / Multi-Agent / Scheduled tasks** → auto-spill to **Quel Box (VPS)** over Tailscale (syncing git patch/worktree cleanly, **never** uploading `.env*` or `~/.ssh`).
       - **Heavy GPU / Video / Large Build bursts** → auto-burst to **BYO `ColabBurst` (`Semaphore(1)`)** with 5-min auto-stop (falling back to Quel Box if Colab is busy/out of CUs).
    3. Surfaces live placement badge in Top Bar (`[LOCAL]`, `[SPILL → oracle-box]`, `[BURST → colab-T4]`) so the user always sees where agents are running.
- `crates/quel-core/src/lab/modelcheck.rs` *(create)* — Parallel `git worktree` A/B arena runner comparing candidate models (e.g., `claude-sonnet-4` vs local `qwen2.5-coder:14b`) across accuracy, `$` cost, cache %, latency, and cgroup peak PSS, plus deterministic cost-tier router (routes drafting/triage to Tier-1 `$0` local models, complex multi-file diffs to Tier-2 frontier).

#### Dependencies / Crates
No new heavyweight crates (uses `tokio::process::Command` + `serde_json`). External optional CLIs: `colab` (`google-colab-cli`), `ssh`, `tailscale`.

#### Edge Cases & Failure Fallbacks
- `colab` missing or unauthenticated → `BackendError::AuthRequired` (prompt user to run `colab usage`).
- Colab GPU throttled / out of CUs / `Semaphore(1)` busy → route to `SshQuelBox` if configured, else queue or return `QuotaExhausted`.
- `SshQuelBox` remote `warden doctor` fails → **fail closed** (`SandboxUnavailable`); never execute unsandboxed remotely.

#### Hard Exit Gate Commands
```bash
cargo test -p quel-core -- exec:: lab::modelcheck
# Verify 5-minute watchdog triggers `colab stop` in deterministic mock-clock test
cargo test -p quel-core -- exec::colab::idle_watchdog_stops_vm_at_300s
```

---

### Phase 4 — Autonomous `/market-yourself`, `$0` Buffer Queue-Drip, Ephemeral `/dev-studio` & `crates/quel-rea`
**Goal:** Wire real autonomous growth loops, `$0` social publishing with strict Warden approval gates, inline terminal media previews, and the evidence-locked Rust REA explorer.

#### Exact Files to Create / Modify
- `crates/quel-core/src/growth/loops.rs` *(create)* — Zero-idle timer scheduler for Objective Loops (Trend Radar RSS/HN/GitHub diff scanner + `taste.rs` confidence rule compiler).
- `crates/quel-core/src/growth/publisher.rs` *(create)* — Implements `SocialPublisher` + SQLite `social_queue` **Queue-Drip** scheduler:
  - **Buffer Free GraphQL (`https://api.buffer.com`)** **[Verified]**: `Authorization: Bearer` (from OS keychain), `GetChannels`, `GetScheduledCount` (cached 15m to stay within 150 req/15m & 1,000 req/30d/channel), `createPost` mutation (`mode: customScheduled`, handles HTTP 200 `MutationError` queue-full with 1h `cooldown_until`). Respects 3-channel / 10-queued-post cap (keeps `remote_slot_cap = 9`).
  - **Stale-Post Guard:** Marks `QUEUED_LOCAL` rows past `target_due_at + max_delay_mins` as `STALE_SKIPPED` (prevents burst-posting after laptop sleep).
  - **Warden Modes:** `ReadOnly` (never drips), `DraftAndApprove` (requires `approved_revision == revision`), `ScopedAuto` (requires `est_cost_usd == 0.0`, `daily_cap`, `min_spacing_mins`).
  - **Direct Fallbacks:**
    - **X Web Intent (`$0`):** `https://x.com/intent/tweet?text=...` via explicit user `[O] Open X Intent` action (copies local media path to clipboard + toast since Web Intents cannot attach files).
    - **Instagram Graph API `v26.0`:** Resumable binary upload (`rupload.facebook.com/ig-api-upload/v26.0/{container_id}`) → poll `FINISHED` → `media_publish`, pre-validating Reels MP4 (`-movflags +faststart`, closed GOP, `yuv420p`, AAC ≤ 48 kHz).
    - **YouTube Data API v3:** Resumable chunked upload (`uploadType=resumable`, ~4 MiB streaming buffer) under the verified dedicated **100 calls/day** `videos.insert` bucket (default local cap 3/day; warns if unaudited OAuth locks uploads to `private`).
- `crates/quel-core/src/studio/mod.rs` *(create)* — Ephemeral `/dev-studio` pipeline (0.00 MiB idle, `Semaphore(1)`):
  - Pure-Rust SVG template generation + external `typst` CLI (or optional user Remotion skill inside Warden) + external `ffmpeg` subprocess (`-movflags +faststart`, VA-API auto-probe) + optional `ColabBurst` GPU batch offload.
- `crates/quel-tui/src/ui/phase4.rs` *(modify)* — Wire `ratatui-image` (`v11`/`v12`, **MIT**, compatible with `ratatui 0.30.2`) using `Picker::from_query_stdio()` for native Ghostty/Kitty/Sixel inline previews with automatic Halfblocks (`▀`/`▄`) fallback.
- `crates/quel-rea/` *(create new workspace crate)* — `Cargo.toml`, `src/{lib,capture,store,diff,ledger}.rs` + `migrations/0001_rea.sql`:
  - Ephemeral Warden-sandboxed capture (`bwrap --ro-bind` / bounded HTTP with SSRF block) → content-addressed artifacts → SQLite `rea.db` `Observed` graph (`rea_projects`, `rea_snapshots`, `rea_artifacts`, `rea_nodes`, `rea_edges`) → O(1) `signature_hash` `v1 -> v2` structural diff (`rea_diffs`) → evidence-locked `rea_claims` (SQL `CHECK` enforces non-empty `evidence_ids_json` for `Observed`/`Inferred` and non-empty `unknown_reason` for `Unknown`).

#### Dependencies / Crates
`ratatui-image = "11"` (or `"12"`, MIT — in `quel-tui` only, never `quel-core`), `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }` (MIT/Apache-2.0, in `quel-tui` only). External subprocesses: `ffmpeg`, optional `typst`.

#### Edge Cases & Failure Fallbacks
- Buffer returns `MutationError("Queue limit reached")` or HTTP `429` → set `cooldown_until = now + 3600`, keep item in `QUEUED_LOCAL`, never drop post.
- Terminal rejects Kitty/Sixel query (tmux/SSH) → `ratatui-image` falls back to Halfblocks (`Picker::from_fontsize((8, 12))`).
- LLM attempts to emit `Inferred` REA claim without `Observed` artifact IDs → rejected by both Rust validator and SQLite `CHECK` constraint.

#### Hard Exit Gate Commands
```bash
cargo check --workspace
cargo deny check licenses
cargo test -p quel-core -- growth:: studio::
cargo test -p quel-rea
# Verify REA rejects uncited Inferred claims and Buffer Queue-Drip enforces 9-slot cap + stale-skip
cargo test -p quel-rea -- ledger::rejects_inferred_without_evidence
cargo test -p quel-core -- growth::publisher::respects_buffer_slot_cap_and_stale_guard
```

---

### Phase 5 — Reproducible Verification & Benchmark Suite (`scripts/benchmark-tui.py`)
**Goal:** Replace every **[Target Requiring Measurement]** with reproducible, dated measurements on this 8 GB Linux host and lock regressions out of `main`.

#### Exact Files to Create
- `scripts/benchmark-tui.py` *(create)* — Automated harness measuring:
  1. **Cold Startup Latency:** 20 runs of `quel --render-check` (`time.perf_counter_ns()`) → median & p95 (**Target Requiring Measurement: `< 30 ms`**).
  2. **Idle Memory Footprint:** `/proc/<pid>/smaps_rollup` `Pss` after 10s idle (**Target Requiring Measurement: `< 20 MiB` idle PSS** for `quel-tui` + `quel-mcp-mux` **Target: `~4 MiB` PSS**).
  3. **Idle CPU Utilization:** `/proc/<pid>/stat` `utime + stime` delta over 60s with zero input (**Target Requiring Measurement: `0.0%` idle CPU**).
  4. **20-Agent 8 GB RAM Stress Test:** Spawns 20 bot sessions (2–3 Hot, remainder Warm/Cold), runs concurrent `HeavyCmdSemaphore(4)` `cargo check` bursts, records peak total PSS, PSI `/proc/pressure/memory` `some`/`full` `avg10`, `memory.reclaim` delta (both disk-swap `swappiness=0` and optional `zram0` if enabled), Cold→Hot wake latency, and verifies **0 OOM kills & 0 `SQLITE_BUSY` errors**.
  5. **Token-Burn A/B Suite:** Replays 10 multi-turn repo tasks comparing naive (eager full MCP schemas + full-file reads + raw `cargo test` stdout) vs. Quel (`quel-mcp-mux` + `RepoSpine` Skeleton-First + Revision Delta + Prompt-Cache Prefix Ordering + 4–8 KiB Output Compressor) (**Target Requiring Measurement: `>= 60%` token-burn reduction**).
- `docs/BENCHMARK_REPORT.md` *(generated by script)* — Records hardware, kernel, git SHA, exact commands, and measured vs. target pass/fail table.

#### Hard Exit Gate Commands
```bash
cargo build --release --workspace
cargo deny check licenses
cargo test --workspace
python3 scripts/benchmark-tui.py --all --output docs/BENCHMARK_REPORT.md
```

---

### Phase 6 — Guided UX, `/create-skill`, `/schedule`, Curated MCP Marketplace & Easy Connect Wizards
**Goal:** Eliminate configuration friction so any user can create skills, schedule bots, connect top MCP servers, pick project folders with a `+` button, multi-select skills, and wire Workflows / Colab / VPS / REA / `/market-yourself` in 1–2 guided steps—while preserving the `< 20 MiB` idle PSS / `0.0%` idle CPU budget.

#### 6.1 New Slash Commands (`crates/quel-core/src/commands.rs`)
- **`/create-skill [name]`** *(alias `/new-skill`)*:
  - Interactive 4-step AI-guided skill builder: (1) Goal & trigger description → (2) Required tools/MCPs & read/write scope → (3) Step-by-step instructions & verification check → (4) Preview & write `SKILL.md` to `~/.local/share/quel/skills/<slug>/` (or `<project>/.quel/skills/`), compute SHA-256 lockfile hash, and immediately register in `aisskills` FTS index.
- **`/schedule [bot] [when]`** *(alias `/cron`, `/timer`)*:
  - Natural-language + structured schedule wizard (e.g., *"Every weekday at 09:00 have @growth scan HN trends and draft 2 posts"* → parses into `systemd` `OnCalendar=` expression, target bot, prompt, Warden mode, and placement: Local `systemd --user` timer or 24/7 Quel Box VPS timer).
  - Supports `[R] Run now`, `[P] Pause/Resume`, `[L] View last run log`, `[D] Delete`.
- **`/connect [colab|vps|mcp]`** *(alias `/box`, `/remote`)*:
  - Unified zero-friction connection wizard for external compute & tools:
    - **BYO Google Colab Flow (`/connect colab`):**
      1. **Auto-Detect & 1-Click Install:** Checks `which colab`; if missing, offers `[I] Install google-colab-cli` (`uv tool install google-colab-cli` / `pip install`).
      2. **1-Click OAuth2 Login:** Checks `colab usage`; if unauthenticated, `[L] Sign in with Google` launches `colab auth` in the user's browser (zero embedded credentials, 100% ToS-safe).
      3. **GPU & Watchdog Profile:** Displays remaining Compute Units (CUs), lets user choose default GPU (`T4` / `L4` / `A100` / `CPU`), and enforces `Semaphore(1)` + 5-minute (`300s`) idle auto-stop (`colab stop -s <name>`). Supports both persistent burst (`colab new` + `colab ssh -- <cmd>`) and zero-leak one-shot jobs (`colab run --gpu T4 <script>`).
    - **VPS / "Quel Box" Flow (`/connect vps`):** Three zero-port-forwarding paths powered by **Tailscale SSH + `ufw` lockdown + MagicDNS**:
      1. **Auto-Discover Tailnet Nodes (0-Config):** Runs `tailscale status --json` to list any existing Linux VPS/home-server/Pi already on the user's Tailnet → `[Enter] Bootstrap as Quel Box`.
      2. **Fresh VPS (`cloud-init`):** User pastes an ephemeral Tailscale auth key → `[C] Copy cloud-init` (installs Tailscale `--ssh`, locks `ufw` to `tailscale0` only, installs `bwrap` + `warden`, enables `loginctl enable-linger` for 24/7 PC-off schedules) → Quel polls `tailscale status --json` and auto-detects `quel-box` as soon as it boots + verifies `warden doctor`.
      3. **Existing VPS (`user@ip`):** Enter `user@ip` (optional key via `+` file picker) → `[B] Bootstrap` runs 1-line SSH install with live step progress `[1/4 Tailscale SSH] [2/4 Firewall] [3/4 Warden] [4/4 Linger]`.
    - **Unified Bot Spawning & Placement Flow (Local vs VPS vs Colab):**
      - Every bot in `/create-bot` (and `/schedule`) chooses a **Compute Target**: `Local (Warden)` | `VPS (quel-box · 24/7)` | `Colab (GPU Burst)` | `Auto (Smart Offload)`.
      - Remote spawns sync clean git bundles/diffs over Tailscale or `colab upload` (strictly excluding `.env*` and `~/.ssh`), stream live output to `/pty` and chat, and return diffs straight into local `/approve`.
- **`/lessons`** *(alias `/agent-tube`, `/qlesson`)*:
  - Opens the AgentTube `.qlesson` browser (detailed in Phase 7).

#### 6.2 Curated MCP Marketplace & 1-Click Connect (`/plugins` / `/mcp`)
Informed by the **Official MCP Registry (`registry.modelcontextprotocol.io`)** and 2025–2026 developer/marketing evaluations:
- **Zero-Bloat Rule:** Industry benchmarks show piling on 10+ eager MCP servers destroys context quality. Quel's Marketplace surfaces **curated, namespace-verified servers** and routes all of them through `quel-mcp-mux` (4-tool progressive disclosure) while recommending **3–5 active servers per bot**.
- **Built-in Curated Catalog (`crates/quel-core/src/mcp_mux/catalog.rs`):**
  - **Coding & Dev:**
    1. **GitHub MCP (Official)** — repos, PRs, issues, CI workflow logs.
    2. **Context7** — real-time up-to-date library docs & API examples (~1.8k tok, cuts hallucinations).
    3. **Playwright / Chrome DevTools MCP** — live browser verification, accessibility tree, screenshots.
    4. **Supabase / PostgreSQL MCP** — schema inspection & queries (defaults to read-only Warden mode).
    5. **Sentry MCP (Official)** — live crash logs & stack traces directly into bot context.
    6. **Filesystem MCP (Reference)** — sandboxed directory access.
    7. **Sequential Thinking MCP** — lightweight (~890 tok) structured multi-step reasoning scratchpad.
  - **Marketing, Product & Ops:**
    8. **Firecrawl / Exa Search MCP** — clean LLM-ready web scraping, site mapping & semantic search.
    9. **Notion MCP** — editorial calendars, knowledge base, briefs.
    10. **Figma MCP** — structured design frames, components & tokens for landing pages.
    11. **Linear MCP** — issue tracking, sprint cycles & status updates (read-only default).
    12. **Stripe MCP** — billing logs, subscriptions & webhook inspection (strict HITL default).
    13. **Slack / Webhook Bridge** — team updates & notifications.
- **1-Click Connect Flow:** User selects a server → `[Enter] Connect` → prompts only for required token/URL (stored in OS keychain via `oo7`) → auto-generates `mcp_servers` row + default-deny `agent_mcp_allowlist` + runs live `tools/list` health check.

#### 6.3 TUI Ergonomics & 1-Step Guided Connect Wizards
- **Project Path `[+]` Folder Picker (`crates/quel-tui/src/ui/folder_picker.rs`):**
  - Available in `/create-bot`, `/settings`, and `/vault`: pressing `+` opens a fast, keyboard-driven directory browser starting at `$HOME` (with fuzzy filter, `Enter` to open dir, `Space` to select current path, `~` / `..` quick nav, plus optional `zenity`/`kdialog` native dialog trigger if present).
- **Multi-Select Skills (`/skills` & `/create-bot` Step 5):**
  - Upgrade single selection to **multi-select checkboxes** (`[x]` / `[ ]`) via `Space`, `a` (toggle all visible), `/` (search), and `[Enter]` (apply to selected bot), showing live compact-index token estimate (~30 tok/skill).
- **Guided Connect Wizards (replacing static/mock screens):**
  - **Workflows (`/workflows`):** `[N] New Workflow` guided builder (Trigger: Cron / Git Push / Mention / Manual → Bot(s) → Steps → Warden Approval Gate) + 1-click starter templates (*Nightly Audit*, *Daily Growth Radar*, *PR Reviewer*, *Competitor REA Tracker*).
  - **BYO Colab & VPS Unified Connect Wizard (`/connect` / `/providers`):**
    - **Colab (`/connect colab`):** Auto-detect `colab` → 1-click `[I] Install (uv/pip)` → 1-click `[L] Sign in with Google (colab auth)` → live CU balance (`colab usage`) + GPU selector (`T4`/`L4`/`A100`/`CPU`) + dual mode (`colab run` one-shot zero-leak vs `colab new` + `colab ssh` persistent burst with `Semaphore(1)` & 5-min auto-stop).
    - **VPS / Quel Box (`/connect vps`):** 3 zero-port-forwarding paths:
      - *Path A (Auto-Discover):* Parse `tailscale status --json` to list existing Tailnet Linux nodes → `[Enter] Turn into Quel Box`.
      - *Path B (Fresh VPS `cloud-init`):* Paste ephemeral Tailscale auth key → `[C] Copy cloud-init` (Tailscale `--ssh` + `ufw default deny incoming` / `allow in on tailscale0` + `bwrap` + `warden` + `loginctl enable-linger`) → auto-polls Tailnet until `quel-box` comes online & passes `warden doctor`.
      - *Path C (Existing VPS `user@ip`):* Enter `user@ip` (+ optional SSH key via `+` picker) → `[B] Bootstrap` with live step progress `[1/4 Tailscale SSH] [2/4 Firewall] [3/4 Warden] [4/4 Linger]`.
    - **Unified Agent Spawning & Placement Matrix (`/create-bot` & `/schedule`):**

      | Compute Target | Best For | Automated Flow |
      |---|---|---|
      | **`Local (Warden)`** | Fast everyday coding & chat | Runs locally inside Warden sandbox |
      | **`VPS (quel-box · 24/7)`** | Always-on `@ceo`/`@growth`, `/schedule` cron jobs, 10+ bots | Syncs clean git bundle over Tailscale (excluding `.env*`/`~/.ssh`), runs inside remote `warden`, returns diffs to local `/approve` |
      | **`Colab (GPU Burst)`** | Heavy builds, ML, `imagegen` FLUX, video rendering | Uploads clean worktree via `colab upload`, streams live stdout to `/pty`, downloads artifacts, auto-stops at 5 min idle |
      | **`Auto (Smart Offload)`** | Zero-thinking default | Local while RAM free → spills to `quel-box` when `MemAvailable < 20%` → bursts GPU jobs to `Colab` |

  - **REA (`/lab` → REA):** Guided target URL/local-app form → Warden-sandboxed capture → evidence-locked graph & diff.
  - **`/market-yourself`:** Guided channel onboarding (Buffer Free GraphQL token / X Web Intent / IG / YT) + `taste.rs` voice rules setup.

#### Exact Files to Create / Modify
- `crates/quel-core/src/commands.rs` *(modify)* — Add `/create-skill`, `/schedule`, `/connect`, `/lessons`.
- `crates/quel-core/src/exec/colab.rs` *(modify)* — Add `colab` binary auto-detect/install helper, `colab auth` trigger, `colab usage` CU parser, and `colab run` one-shot execution mode alongside persistent `colab new`/`ssh`/`upload`/`download`.
- `crates/quel-core/src/exec/box_init.rs` & `crates/quel-core/src/exec/ssh_box.rs` *(modify)* — Add `ufw` `tailscale0`-only lockdown to `cloud-init`, `tailscale status --json` auto-discovery, and remote clean git-bundle sync (excluding `.env*` & `~/.ssh`).
- `crates/quel-core/src/mcp_mux/catalog.rs` *(create)* — Curated MCP Marketplace registry + search/filter + 1-click installer.
- `crates/quel-core/src/skills/creator.rs` *(create)* — `SKILL.md` generator, validator & SHA-256 lockfile updater.
- `crates/quel-core/src/workflows/mod.rs` *(create)* — Persisted workflow definitions, templates & execution runner.
- `crates/quel-tui/src/ui/folder_picker.rs` *(create)* — `[+]` interactive folder picker modal.
- `crates/quel-tui/src/ui/connect.rs` *(create)* — Unified `/connect` TUI wizard (BYO Colab, VPS/Quel Box 3-path flow, and Placement Matrix preview).
- `crates/quel-tui/src/ui/phase3.rs`, `phase4.rs`, `wizard.rs`, `app.rs` *(modify)* — Wire multi-select skills, MCP Marketplace, `/create-skill`, `/schedule`, `/connect`, and guided connect wizards.

#### Hard Exit Gate Commands
```bash
cargo test -p quel-core -- mcp_mux::catalog skills::creator workflows:: scheduler exec::colab exec::box_init
cargo run -p quel-tui -- --render-check
```

---

### Phase 7 — Proactive Bots, `@botname` Inter-Bot Delegation, Small-Model Power-Up & AgentTube (`.qlesson`)
**Goal:** Turn Quel's bots into a proactive, self-coordinating AI team (inspired by OpenClaw, CrewAI, AutoGen, and OpenAI Agents SDK) where strong models continuously teach small models via `.qlesson` playbooks so even lightweight local models deliver frontier-grade work.

#### 7.1 Proactive Bot Onboarding & Self-Initiated First Prompt
When a user creates any bot (e.g., `@ceo` with instructions: *"Own sales, growth strategy, and project-level decisions"*):
1. **Auto-Read Charter:** Immediately loads the bot's `instructions`, bound project path, RepoSpine skeleton, active Org Board lanes, and sibling bot roster (`@cto`, `@growth`, etc.).
2. **Auto-Scan & Initial Plan:** Runs a bounded, read-only Warden scan (README, directory layout, recent `git log`, open tasks) to understand the project state without waiting for the user to explain everything.
3. **Agent Sends First Message Automatically:** As soon as the bot spawns (or its chat opens for the first time), the bot initiates the conversation:
   > *"Hey! I'm your **CEO (`@ceo`)**. I read my charter and scanned `/quel`. Here is what I'll own for you: [1] Sales & positioning, [2] Prioritizing roadmap decisions, [3] Coordinating `@cto` & `@growth`. Before I kick off, 2 quick questions..."* (rendered with Quel's interactive Ask-Question card).
4. **Charter-Aware Status Replies:** When the user asks *"What are you working on for me?"*, the prompt compiler injects the bot's live charter + active board tickets + pending approvals + delegated subtasks so it answers accurately from ground truth, never hallucinating.

#### 7.2 `@botname` Direct Inter-Bot Delegation (Hub-and-Spoke Orchestration)
- **User-Triggered or Bot-Triggered Mentions:**
  - While chatting with `@ceo`, the user can type: *"`@cto` audit our SQLite migration and build the new API endpoint"* — OR `@ceo` itself can emit a structured delegation tool call (`delegate_task(target="@cto", brief="...", context_files=[...])`).
- **Execution Mechanics (`crates/quel-core/src/orchestrator/delegation.rs`):**
  - `@` autocomplete popup in every chat composer listing active bots and their roles.
  - Packages a compact **Handoff Capsule** (delegating bot's brief + relevant RepoSpine symbols + target worktree) and wakes the target bot (`Cold/Warm -> Hot`) via `WorkerPool`.
  - Streams live progress badges in the parent thread (`↳ Delegated to @cto · Running...`) and logs a linked card on `/board`.
  - **Safety Guards:** `max_delegation_depth = 3`, cycle detection (`@ceo -> @cto -> @ceo` blocked), and **strict Warden inheritance** (a delegated bot cannot auto-approve destructive actions or exceed its own sandbox policy).

#### 7.3 Small-Model Power-Up Engine ("Small Model, Frontier Quality")
Grounded in 2025–2026 SLM research (test-time compute, ReAct/reflection scaffolding, Agent Memory Distillation):
- **4 Deterministic Scaffolding Layers (`crates/quel-core/src/runtime/slm_boost.rs`):**
  1. **First-Thought Prefix & Plan-Execute-Verify Loop:** Injects a structured reasoning template (`[PLAN] -> [TOOL CALL] -> [VERIFY] -> [ANSWER]`) so small models (7B–14B Ollama, Haiku, Flash-Lite) decompose tasks instead of rushing into single-shot hallucinations.
  2. **Deterministic Tool & Sandbox Verification:** Forces code/shell changes through Warden (`cargo check`, unit tests, linters) and feeds back compressed error deltas (`output_compressor`) for up to 2 self-correction retries.
  3. **Hierarchical Memory Injection (AMD Pattern):**
     - *Proactive:* Injects matching `.qlesson` **Workflow + Subtask** steps at turn start (research confirms intermediate subtask milestones give the largest accuracy boost to small models).
     - *Reactive:* Queries **Error-Recovery** patterns only when a tool call or compiler check fails.
  4. **Hybrid Escalation Router (`ModelCheck`):** If a small model exhausts its 2 verification retries, Quel offers (or auto-triggers if enabled) escalation to a frontier model (e.g., Gemini 4 Neon / Claude Opus / Codex) to solve the blocker—and automatically offers to distill the solution into a `.qlesson`!

#### 7.4 AgentTube & `.qlesson` Cross-Model Distillation Network
When a strong model (e.g., **Gemini 4 Neon**, Claude Opus, Codex) completes a high-value task (optimization, complex bug fix, architecture pattern, marketing campaign):
- **`.qlesson` Portable Format (`<project>/.quel/lessons/<slug>.qlesson` & `~/.local/share/quel/lessons/`):**
  ```toml
  # .qlesson v1 — Distilled Agent Playbook
  id = "rust-sqlite-wal-zero-busy"
  title = "Zero-SQLITE_BUSY Single-Writer WAL Pattern"
  domain = "coding" # coding | optimization | debugging | research | marketing
  teacher_model = "gemini-4-neon"
  verified_command = "cargo test -p quel-core -- store::"
  verified_pass = true
  tags = ["rust", "sqlite", "concurrency", "optimization"]

  [workflow_principles]
  rules = [
    "Always enable PRAGMA journal_mode=WAL and busy_timeout=3000 on open.",
    "Route all writes through one dedicated writer channel; never share raw Connection across async tasks."
  ]

  [subtask_playbook]
  steps = [
    "1. Wrap Connection in a single-owner struct behind an mpsc command channel.",
    "2. Run schema migrations inside a single IMMEDIATE transaction.",
    "3. Add a concurrent read/write stress test proving 0 SQLITE_BUSY errors."
  ]

  [error_recovery]
  patterns = [
    { error = "database is locked", fix = "Check for unclosed read transactions or missing busy_timeout pragma." }
  ]
  ```
- **Auto-Distillation & Reflexion Cleanup:**
  - After a frontier model succeeds (tests pass + user approves diff), Quel extracts **only the distilled principles, intermediate subtask milestones, and failure-to-fix recovery rules** (filtering out raw dead-end chatter) into a `.qlesson` file.
- **Universal Cross-Model Consumption:**
  - Every bot on the machine (small local Ollama models, Claude, Codex, Gemini, Qwen, etc.) indexes `.qlesson` files in SQLite `lessons_fts` (~25 tok/entry) via the progressive-disclosure gateway and auto-injects the top 1–2 relevant lessons into its prompt prefix—so **every model instantly inherits the best coding & optimization habits of your strongest model**.
- **AgentTube TUI (`/lessons`):**
  - Replaces the old static `ui/src/agent_tube.rs` mockup with a live TUI library: browse by domain (`Coding`, `Optimization`, `Research`, `Marketing`), see teacher model & verification pass badge, `[G] Generate .qlesson from last session`, `[A] Apply to bot(s)`, `[E] Export/Share`.

#### Exact Files to Create / Modify
- `crates/quel-core/migrations/0002_lessons_delegations.sql` *(create)* — Tables: `lessons`, `lessons_fts`, `bot_lessons`, `delegations`, `workflows`.
- `crates/quel-core/src/orchestrator/onboarding.rs` *(create)* — Proactive bot charter reader, read-only project scanner, and first-prompt generator.
- `crates/quel-core/src/orchestrator/delegation.rs` *(create)* — `@botname` mention parser, handoff capsule builder, depth/cycle guard, and Warden inheritance.
- `crates/quel-core/src/runtime/slm_boost.rs` *(create)* — Small-model Plan-Execute-Verify scaffold, reactive error-fix lookup, and frontier escalation hook.
- `crates/quel-core/src/lessons/mod.rs` *(create)* — `.qlesson` parser/writer, frontier teacher distiller, FTS5 matcher, and SHA-256 verifier.
- `crates/quel-tui/src/ui/lessons.rs` *(create)* — Live AgentTube `/lessons` browser screen.

#### Hard Exit Gate Commands
```bash
cargo test -p quel-core -- orchestrator:: runtime::slm_boost lessons::
# Verify @ceo -> @cto -> @ceo cycle is rejected and .qlesson FTS retrieval stays < 50 tok/index entry
cargo test -p quel-core -- orchestrator::delegation::blocks_cycle lessons::fts_budget
```

---

### Phase 8 — Creative Media Power Suite (`imagegen`, `videogen`, `videocreator`)
**Goal:** Give bots and `/dev-studio` first-class creative production powers (`imagegen`, `videogen`, `videocreator`) while maintaining **0.00 MiB idle RAM**, strict cost-approval gates, and MIT/Apache-2.0 license hygiene (all heavy media engines run via APIs or external subprocesses).

#### 8.1 Three Modular Creative Powers (`crates/quel-core/src/studio/media_powers.rs`)
1. **`imagegen` Power:**
   - Unified Rust HTTP adapter supporting:
     - **Google Imagen / Nano Banana** (tight typography, graphics, thumbnails)
     - **FLUX (`FLUX.2` / `FLUX Kontext`)** via `fal.ai` / Replicate / BYO `ColabBurst` GPU (photorealism + image editing)
     - **OpenAI GPT Image** (conversational multi-object edits)
   - Outputs saved to `<project>/.quel/media/images/` and previewed inline in `/dev-studio` via `ratatui-image` (Kitty/Ghostty/Sixel/Halfblocks).
2. **`videogen` Power:**
   - Unified async job adapter supporting **Google Veo**, **Kling**, and **Seedance / Wan** (via `fal.ai` / Replicate / Vertex).
   - Mandatory **cost-estimate dry-run** + Warden approval gate before spending paid API credits; non-blocking background polling; saves MP4 clips to `<project>/.quel/media/clips/`.
3. **`videocreator` Power (End-to-End Video Production Pipeline):**
   - Orchestrates a complete short-form or product launch video from a single prompt or repo changelog:
     1. **Script & Storyboard:** Bot writes timed scenes + captions (informed by `taste.rs` & `.qlesson` storytelling playbooks).
     2. **Asset Generation:** Calls `imagegen` (keyframes/thumbnails) + `videogen` (B-roll motion clips) + optional TTS voiceover.
     3. **Programmatic Assembly (`Semaphore(1)`, external subprocesses):**
        - **Remotion** (optional Warden-sandboxed Node/React composition for crisp code demos, animated UI mockups & kinetic captions)
        - **Typst** (fast vector slides/overlays)
        - **FFmpeg** (stitching, loudness normalization, subtitle burn-in, `-movflags +faststart`, `yuv420p`, aspect presets for 9:16 Reels/Shorts & 16:9 YouTube).
     4. **Direct Publish Handoff:** Feeds finished MP4 + thumbnail straight into `/market-yourself` (`$0` Buffer Queue-Drip / IG Reels v26.0 / YouTube Data API v3).

#### 8.2 Lightweight & Fast Guardrail (Applies Across Phases 6–8)
- Deep performance optimization beyond our current verified baseline (**6.45 ms** startup, **3.76 MiB PSS** idle, **0.0%** idle CPU) is intentionally deferred per user preference, **provided every Phase 6–8 feature respects the Zero-Idle-Cost invariant**:
  - MCP Marketplace & `.qlesson` catalogs load lazily on demand.
  - `imagegen`, `videogen`, `videocreator` spawn zero background daemons (0.00 MiB idle) and share `Semaphore(1)` for local `ffmpeg`/`remotion` renders.
  - Re-run `scripts/benchmark-tui.py` at the end of each phase to ensure idle PSS stays `< 20 MiB` and idle CPU stays `0.0%`.

#### Exact Files to Create / Modify
- `crates/quel-core/src/studio/media_powers.rs` *(create)* — `ImageGenAdapter`, `VideoGenAdapter`, `VideoCreatorPipeline` with cost-cap approval gates.
- `crates/quel-core/src/models.rs` *(modify)* — Add `imagegen`, `videogen`, `videocreator` toggles to `BotPowers` (selectable in `/create-bot` Step 6).
- `crates/quel-tui/src/ui/phase4.rs` *(modify)* — Wire `/dev-studio` interactive generation queue, cost preview, and `ratatui-image` inline preview.

#### Hard Exit Gate Commands
```bash
cargo test -p quel-core -- studio::media_powers
cargo deny check licenses
python3 scripts/benchmark-tui.py --binary target/release/quel --runs 20 --idle-secs 10.0 --output docs/BENCHMARK_REPORT.md
```

---

### Phase 9 — Studio-Grade Media (Nano Banana 3 + Auto-TTS + HyperFrames QA), Native Copy & Live Tool/Thinking Stream
**Goal:** Eliminate generic gray-grid outputs and silent videos, enable native text selection & one-key OSC 52 copy, and show real-time thinking & tool calls (`Read`, `Bash`, `WebSearch`, `ImageGen`, `TTS`) while `opencode` / `claude` / `codex` / `gemini` run.

- **Real Image Generation (Gemini Nano Banana 3 — Subscription-First):**
  1. `agy` subscription delegation ($0 extra) → 2. Direct `GEMINI_API_KEY` REST (`gemini-3.1-flash-image` / `gemini-3-pro-image`, AI Studio Free Tier & `$10/mo` AI Pro Cloud credits) → 3. Offline local SVG fallback.
- **5 Adaptive Video Style Presets & Mandatory HyperFrames Visual QA:**
  - Auto-matches **Explainer**, **Marketing/Launch**, **YouTube 16:9**, **X/Short-Form**, or **Technical** palettes (banning default gray-grid repetition).
  - Enforces pre-render `npx hyperframes lint --json` + `snapshot` + `measure frames` before encoding MP4.
- **Automatic Voiceover (TTS) + Word-Synced Captions:**
  - 3-tier cascade (`edge-tts` / `npx hyperframes tts` → local `kokoro`/`piper` → `ElevenLabs`) + `npx hyperframes transcribe` + `normalize-audio` + scene duration sync.
- **Native Text Selection & Instant Copy:**
  - `Ctrl+M` toggles mouse capture so users can drag-select natively in Ghostty/Kitty/Alacritty; `[y]` copies last reply and `[c]` copies last code block via **OSC 52** + `wl-copy`/`xclip`.
- **Live Thinking & Tool-Calling Stream UX:**
  - Structured NDJSON streaming (`opencode run --format json`, `claude --output-format stream-json`, `codex exec --json`, `gemini --output-format stream-json`) rendered as live collapsible `▾ Thought` + 1-line tool pills (`✓ Bash`, `⠋ Read`).

---

## 4. Open Questions & Risks (Confirm Before Phase 1 Coding)

1. **No `zram0` on Current Dev Host (`Linux 7.2.15-4-omarchy`):**
   - Live inspection showed `/swap/swapfile` (20 GiB) and **no `/dev/zram0`**. Our Phase 1 governor automatically detects this and uses `memory.reclaim` with `swappiness=0` (page cache only) + Cold eviction so we don't thrash SSD swap. **Question:** Do you want to enable `zram-generator` on this machine for Phase 5 `zram` benchmarking, or keep disk-swap-only as the baseline test?
2. **`Warden` Version (`v0.1.16` installed vs `v0.2.0-beta.12`):**
   - Local host has `warden v0.1.16` (MIT, `bwrap`-backed, allowlist-only schema). `v0.2.0-beta.12` adds Linux Landlock LSM and potential `filesystem.deny` globs. **Question:** Should Phase 2 target `v0.1.16` compatibility first (with our `git worktree` + pre-flight `.env*` walker) and auto-upgrade to Landlock schema when `v0.2.0-beta.12+` is detected?
3. **ACP Crate Strategy (`agent-client-protocol 3.6.0` vs `agent-client-protocol-schema`):**
   - `agent-client-protocol 3.6.0` (Apache-2.0) has `!Send` futures on some client traits requiring a dedicated `LocalSet` thread, whereas `agent-client-protocol-schema` + ~150 LOC Tokio `LinesCodec` stays 100% `Send` and lighter on compile time. **Question:** Prefer the lightweight `agent-client-protocol-schema` + `LinesCodec` transport first, or full `agent-client-protocol` SDK?
4. **External `herdrdev/herdr` Clone & Legacy `ui/` Archival:**
   - Should we complete the Phase 0 `ui/` → `archive/quel-ui/` move and `herdrdev/herdr` (Apache-2.0) clone before Phase 1 starts, or implement `crates/quel-mux` directly with `portable-pty` + `vt100` (MIT) and pull `herdr` IPC pieces only if needed?
5. **Live API Caveats for Phase 4:**
   - **Buffer Media Upload:** Text-only `createPost` is verified on Free; media `createAsset` upload flow needs a 1-minute live token check before enabling image/video Buffer drip.
   - **YouTube Unaudited OAuth:** Unverified GCP OAuth apps lock `videos.insert` uploads to `private` until audited.
   - **SVG/Thumbnail Rendering License:** `resvg` is MPL-2.0 (excluded by `deny.toml`). Plan uses pure-Rust SVG + external `typst` CLI subprocess (or `tiny-skia`/MIT) to keep `deny.toml` strictly MIT/Apache-2.0/BSD/ISC. Confirm this is your preferred boundary.
