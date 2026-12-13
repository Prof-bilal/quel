# `omarchy_bot` Secure Plugin & Skill Marketplace Specification

> **Status:** Architecture & Security Specification (v1.0)  
> **Companion Docs:** [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) · [failure_modes_and_architecture.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/failure_modes_and_architecture.md) · [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md)  
> **Core Security Invariant:** *No plugin ever receives ambient authority, raw user secrets in LLM context, or silent capability escalation—and zero ToS-violating scrapers ever ship in core.*

---

## 1. Design Philosophy & Threat Model

### 1.1 Why OpenClaw's *ClawHavoc* & *ToxicSkills* Disaster Happened
In 2025–2026, OpenClaw's plugin ecosystem (ClawHub) suffered a catastrophic supply-chain failure (**ClawHavoc** — >1,000 malicious skills tracked by Koi Security, Snyk, and Unit 42) alongside widespread accidental secret leaks (**Leaky Skills**). Every failure traced back to four architectural mistakes that `omarchy_bot` eliminates deterministically at the runtime boundary:

| OpenClaw / ClawHavoc Failure Mode | Root Cause | `omarchy_bot` Deterministic Countermeasure |
| :--- | :--- | :--- |
| **Hidden Markdown prompt-injection → RCE** (infostealers exfiltrating `~/.ssh`, cookies, wallets) | Skills were untrusted prompt blobs running with the user's ambient shell & filesystem permissions. | **Strict data/capability separation.** Plugins declare explicit capabilities in `plugin.toml`; execution is enforced by `omarchy-botd` + `bwrap` + Landlock (`~/.ssh`, `~/.aws`, `~/.gnupg`, browser cookies are hard-mounted out / inaccessible). |
| **Leaky benign skills** (API keys dumped into LLM context & plaintext logs) | Secrets passed as raw env vars (`$OPENAI_API_KEY`) or interpolated into tool prompts/outputs. | **Opaque Secret Injection.** Secrets live in OS keyring / `systemd-creds`; `omarchy-botd` injects them *only* into outbound HTTP headers or isolated runtime handles and scrubs them from LLM context, stdout, and SQLite logs. |
| **Silent rug-pull updates** (benign v1.0 → malicious v1.1) | Auto-updates with no cryptographic pinning or permission diffing. | **Ed25519 pinning + Capability-Escalation Diffing.** Any update that adds a domain, path, secret, or weakens HITL **halts** and requires explicit user re-approval. |
| **ToS-violating scrapers & brittle hacks in core** | Core product coupled to unofficial scraping / browser-cookie hijacking. | **Official APIs in core; opt-in Community tier for gaps.** Core ships only ToS-safe official API plugins. Browser-automation fallbacks live strictly as `community.*` plugins with explicit User-Accepted Risk badges and isolated profiles. |
| **30k–140k token MCP schema bloat + zombie processes** | Eagerly loading all plugin schemas and spawning unmanaged `npx`/`uvx` subprocesses. | **4-Tier lightest-first runtime + Deferred Tool Search.** 80% of plugins (PTY profiles, HTTP APIs, Video Templates) run at **~0 MB extra RAM** inside `omarchy-botd`; Tier 4 subprocesses run in transient cgroups v2 (`PR_SET_PDEATHSIG` + idle reaper). |

### 1.2 Architectural Overview

```mermaid
flowchart TD
    subgraph STORE["Marketplace Registry (Signed Git/OCI Index + Revocation List)"]
        IDX["Signed Index (index.json.sig)<br/>Official Verified • Partner • Community"]
        REV["Signed Revocation List<br/>(revocations.json.sig, <10 KB)"]
    end

    subgraph UX["Marketplace UX (Zero-Idle, Lazy-Loaded)"]
        CLI["omarchy-bot plugin CLI<br/>search • inspect • install • audit • remove"]
        QML["PluginStoreDrawer.qml (Loader: 0 MB closed)<br/>Exact Permission Cards + Risk Badges"]
    end

    subgraph GATE["omarchy-botd Security & Control Plane (Rust)"]
        VER["Ed25519 Verifier + Static Scanner<br/>+ Capability-Escalation Differ"]
        SEC["Secret Broker (OS Keyring / systemd-creds)<br/>Opaque Injection + Output Redactor"]
        POL["Deterministic Policy & HITL Gate<br/>Domain Allowlist • Path Globs • Rate Buckets"]
    end

    subgraph TIERS["4-Tier Plugin Execution Engine (Lightest First)"]
        T1["Tier 1: Declarative PTY Profiles<br/>(TOML • ~0 MB • freebuff, Claude Code, Codex)"]
        T2["Tier 2: Declarative HTTP/API + Templates<br/>(TOML/OpenAPI • ~0 MB • X, LinkedIn, Bluesky, GitHub, Video)"]
        T3["Tier 3: WASM / Script Skills<br/>(Wasmtime WASI P2 • ~2–8 MB • Fuel & Mem Capped)"]
        T4["Tier 4: Sandboxed Subprocess Actuators<br/>(bwrap 0.40 MB PSS + cgroups v2 + Landlock)"]
    end

    IDX & REV --> VER
    CLI & QML <-->|"NDJSON over /run/user/$UID/omarchy-bot.sock (0600)"| VER
    VER --> POL
    SEC --> POL
    POL --> T1 & T2 & T3 & T4
```

---

## 2. Plugin Types (4-Tier Architecture, Lightest First)

Every plugin MUST target the **lowest (lightest) tier** capable of expressing its behavior. The registry scanner rejects plugins that request Tier 4 subprocess execution for tasks that can be expressed declaratively in Tier 1 or Tier 2.

| Tier | Plugin Type | Runtime Engine | Idle RAM | Active Overhead | Isolation Boundary | Primary Use Cases |
| :--- | :--- | :--- | :---: | :---: | :--- | :--- |
| **Tier 1** | **Declarative PTY Profiles** | `omarchy-botd` `tty_driver.rs` (`portable-pty` + `vt100`) | **0.00 MB** | **~0 MB** (in-daemon regex/state config) | Supervised child runs in `bwrap` + cgroup; profile itself executes **zero code** | `freebuff`, Claude Code, Codex, Aider, Goose CLI, custom internal CLIs |
| **Tier 2** | **Declarative HTTP/API Tools & Asset Templates** | `omarchy-botd` shared `reqwest` HTTP/2 pool & Typst/FFmpeg template loader | **0.00 MB** | **~0 MB** (shared TLS/HTTP pool; no child proc) | Pure data (TOML + OpenAPI/JSONPath/Typst); zero Turing-complete code; strict domain allowlist + opaque secret injection | Official APIs (X, LinkedIn, Bluesky, Mastodon, Notion, Slack, GitHub, Linear); Video Studio Typst/SVG intro & caption templates |
| **Tier 3** | **WASM / Script Skills** | Embedded `wasmtime` (WASI Preview 2 Component Model) | **0.00 MB** | **~2–8 MB** per active instance (reaped on idle) | Linear memory cap, CPU instruction fuel cap, zero ambient FS/net; all I/O mediated via typed WIT host imports | Data transforms, Markdown/AST parsers, custom audio/subtitle generators, complex multi-step API orchestrators, custom evaluators |
| **Tier 4** | **Sandboxed Subprocess Actuators** | `systemd-run --user --scope` (cgroups v2) + `bwrap` + Landlock | **0.00 MB** | **0.40 MB PSS** (`bwrap` verified) + actuator binary | Mount namespace (`--ro-bind / /`, `--tmpfs /home`, selective bind), `--unshare-net` (or proxy-only), `--die-with-parent`, `MemoryMax`, `TasksMax`, `CPUQuota` | Local binaries, MCP servers (`stdio`), VA-API Video Studio pipelines, Lightpanda web engine, opt-in community browser-automation fallbacks |

### 2.1 Tier 1 — Declarative PTY Profiles (`kind = "pty-profile"`)
- **What it contains:** Pure TOML defining how `tty_driver.rs` launches and supervises an interactive non-JSON TUI/CLI agent: direct binary path/discovery, terminal dimensions, idle prompt regexes, masked ad/spinner rows, quota-scraping regexes, interactive modal `WAITING_FOR_INPUT` triggers, `max_concurrency`, and outcome verification hooks.
- **Security win:** Zero executable code in the plugin package. The target CLI binary itself is launched inside `bwrap` + cgroups v2 with only the active project's Git worktree mounted read-write.
- **Examples:** `official.pty.freebuff` (direct `~/.config/manicode/freebuff` launch saving 58.85 MB PSS vs npm wrapper), `official.pty.claude-code`, `official.pty.codex`, `community.pty.aider`.

### 2.2 Tier 2 — Declarative HTTP/API Tools & Video Templates (`kind = "http-api"` | `"video-template"`)
- **Declarative HTTP/API (`http-api`):**
  - Defines typed tool endpoints (HTTP method, URL template pinned to allowlisted domains, JSON schema for LLM parameters, Jinja-free safe template interpolation, response projection/JQ-subset filtering, rate-limit buckets, and HITL preview cards).
  - Executed natively by `omarchy-botd`'s single shared HTTP/2 + TLS pool—**eliminating 60–150 MB Node/Python MCP servers** for standard SaaS APIs.
  - **First-party catalog:** `official.api.x`, `official.api.linkedin`, `official.api.bluesky`, `official.api.mastodon`, `official.api.notion`, `official.api.slack`, `official.api.github`.
- **Video Studio Templates (`video-template`):**
  - Pure declarative bundles: Typst `.typ` / SVG lower-thirds & title cards, `.ass` subtitle stylesheets, spring-zoom easing curves (`zoom.toml`), and FFmpeg filter parameter presets.
  - Rendered inside the existing sandboxed Video Studio stage with zero network access and zero arbitrary shell execution (Typst runs with `--root <template_dir>` and no external package fetching).

### 2.3 Tier 3 — WASM / Script Skills (`kind = "wasm-skill"`)
- Compiled to WebAssembly Component Model (`.wasm`, WASI Preview 2) from Rust, Go (TinyGo), Zig, or TypeScript (`jco`/`componentize-py` where size permits).
- **Deterministic Bounds:**
  - `wasm_max_memory_mb` (default `16 MB`, max `64 MB`).
  - `wasm_fuel` (deterministic instruction metering—eliminates infinite loops even without OS timers).
  - **Host-Mediated I/O Only:** A WASM skill cannot open raw sockets or read host files directly; it calls typed WIT host functions (`omarchy:http/fetch`, `omarchy:fs/read`, `omarchy:blackboard/query`) that pass through `omarchy-botd`'s policy gate and secret broker.
- **Why WASM instead of raw Python/Node scripts:** Eliminates 1.5–5.0s `npx`/`uvx` cold starts, 50–150 MB interpreter overhead, and supply-chain `postinstall` script attacks.

### 2.4 Tier 4 — Sandboxed Subprocess Actuators (`kind = "subprocess-actuator"`)
- Reserved for native binaries, local hardware/GUI tools, legacy `stdio` MCP servers, and opt-in community browser fallbacks.
- Every invocation is wrapped by `daemon/src/sandbox.rs` inside a transient `systemd --user` cgroup v2 scope + `bwrap` + Landlock:
  ```bash
  systemd-run --user --scope --quiet \
    -p MemoryHigh=<soft>M -p MemoryMax=<hard>M -p MemorySwapMax=0 \
    -p TasksMax=<tasks> -p CPUQuota=<cpu>% -- \
    bwrap --ro-bind / / --tmpfs /home --tmpfs /tmp \
          --proc /proc --dev /dev --die-with-parent \
          [--unshare-net | --bind <proxy_sock>] \
          [--ro-bind <allowed_read> <allowed_read>] \
          [--bind <allowed_write> <allowed_write>] \
          -- <actuator_entrypoint>
  ```
- **Verified Overhead:** `0.40 MB PSS` for `bwrap` on Linux `7.2.15-4-omarchy`, with `PR_SET_PDEATHSIG` + cgroup termination guaranteeing zero orphaned Chrome/MCP zombies.
- **Network Mediation for Tier 4:** When a Tier 4 plugin requests specific `allow_domains`, `omarchy-botd` still passes `--unshare-net` to `bwrap` and exposes a **per-plugin Unix-socket HTTP CONNECT/HTTP proxy** (`omarchy-net-proxy.sock`) inside the sandbox that enforces the domain allowlist and injects secrets—preventing DNS tunneling and arbitrary IP exfiltration.

---

## 3. `plugin.toml` Manifest Schema & Capability Model

Every plugin package is a deterministic archive (`.obpkg`, zstd-compressed tarball) containing `plugin.toml`, optional assets/binaries, and a detached Ed25519 signature (`plugin.toml.sig`).

### 3.1 Core Schema Reference

```toml
schema_version = 1

[plugin]
id = "official.api.bluesky"               # <namespace>.<category>.<slug>
name = "Bluesky Official Publisher"
version = "1.2.0"                         # Strict SemVer
tier = 2                                  # 1 | 2 | 3 | 4
kind = "http-api"                         # pty-profile | http-api | video-template | wasm-skill | subprocess-actuator
trust_tier = "official"                   # official | partner | community (verified against registry signature, NOT self-asserted)
publisher = "omarchy-bot"
license = "Apache-2.0"
min_daemon_version = "0.1.0"
homepage = "https://github.com/omarchy-bot/plugins/tree/main/official/bluesky"
summary = "Draft and publish posts to Bluesky via the official AT Protocol API."
tos_risk = "none"                         # none | user-accepted-automation (mandatory for unofficial/browser plugins)

[context]
# Deferred Tool Search: only `keywords` and `summary` are indexed at boot (~40 tokens).
# Full tool parameter schemas are lazy-loaded into the LLM prompt ONLY when matched.
lazy_load = true
keywords = ["bluesky", "atproto", "social", "post", "thread"]

[capabilities.network]
# Default: empty (completely offline). Wildcards (`*`) are rejected by static scanner.
# Private/loopback/link-local/metadata IPs (127.0.0.0/8, 10.0.0.0/8, 169.254.169.254, ::1)
# are ALWAYS blocked after DNS resolution to prevent SSRF & DNS rebinding.
allow_domains = ["bsky.social", "*.host.bsky.network"]
allow_methods = ["GET", "POST"]
allow_ports = [443]
max_request_bytes = 10485760              # 10 MB (e.g., video/image blob upload)
max_response_bytes = 2097152              # 2 MB

[capabilities.filesystem]
# Default: empty (no host FS access). Globs are canonicalized and resolved via Landlock + bwrap.
# Hard-denied paths (NEVER grantable by any plugin):
#   ~/.ssh/**, ~/.aws/**, ~/.gnupg/**, ~/.kube/**, ~/.config/omarchy-bot/vault/**,
#   ~/.mozilla/**, ~/.config/google-chrome/**, ~/.config/chromium/**, ~/.config/BraveSoftware/**,
#   /etc/shadow, /proc/*/environ
read_paths = ["${WORKSPACE}/exports/*.mp4", "${WORKSPACE}/exports/*.png"]
write_paths = []
temp_dir_mb = 0                           # Ephemeral tmpfs quota inside sandbox

[capabilities.secrets]
# Secrets are NEVER passed to the LLM prompt, tool args, or raw subprocess env.
# User binds credentials via `omarchy-bot secret set <key>` (stored in OS keyring / systemd-creds).
# `omarchy-botd` injects them ONLY into the declared transport sink and redacts matching values
# from all tool outputs, stderr, and SQLite blackboard logs.
[[capabilities.secrets.bindings]]
name = "bsky_app_password"
description = "Bluesky App Password (NOT main account password)"
inject_into = "http_header"               # http_header | basic_auth | oauth2_bearer | query_param
target = "Authorization"
format = "Bearer ${secret}"
allowed_domains = ["bsky.social", "*.host.bsky.network"]
required = true

[capabilities.resources]
max_memory_mb = 16                        # Hard cgroup MemoryMax (Tier 4) or WASM linear cap (Tier 3)
max_cpu_quota_pct = 50                    # cgroup CPUQuota (Tier 4)
max_execution_secs = 30                   # Hard wall-clock timeout per tool call
max_concurrency = 2                       # Per-plugin semaphore
idle_reap_secs = 300                      # Prompt-cache-aligned idle cleanup (5 min)
wasm_fuel = 0                             # Instruction cap (Tier 3 only)

[capabilities.hitl]
# Deterministic Human-in-the-Loop gates enforced by guards.rs before execution.
# Cannot be overridden by LLM prompts.
require_approval_for = ["create_post", "create_thread", "upload_media"]
default_disabled_actions = ["delete_post", "send_dm", "follow_user", "like_post"]
approval_preview = "Post to Bluesky (${handle}):\n\"${text}\"\nAttachments: ${media_count}"

[capabilities.rate_limits]
# Atomic SQLite token buckets in guards.rs
create_post = { max_per_day = 10, min_spacing_mins = 20 }
```

### 3.2 Concrete Example Manifests

#### Example A: Tier 1 — Declarative PTY Profile (`official.pty.freebuff`)
```toml
schema_version = 1

[plugin]
id = "official.pty.freebuff"
name = "freebuff CLI Supervisor"
version = "1.0.0"
tier = 1
kind = "pty-profile"
publisher = "omarchy-bot"
license = "Apache-2.0"
min_daemon_version = "0.1.0"
summary = "Supervise freebuff TUI coding agent via direct native binary (-59 MB PSS vs npm wrapper)."
tos_risk = "none"

[capabilities.filesystem]
read_paths = ["${ACTIVE_WORKTREE}/**"]
write_paths = ["${ACTIVE_WORKTREE}/**"]

[capabilities.resources]
max_memory_mb = 512
max_cpu_quota_pct = 150
max_execution_secs = 1800
max_concurrency = 1                       # Enforced: free-tier freebuff allows 1 concurrent session

[capabilities.hitl]
require_approval_for = ["session_takeover", "destructive_git_op"]

[pty]
# Direct native binary avoids 59.93 MB PSS Node npm wrapper overhead
binary_candidates = ["~/.config/manicode/freebuff"]
args = []
cols = 120
rows = 40
term = "xterm-256color"
bracketed_paste = true
quiescence_ms = 2000
idle_regex = 'Enter a coding task or / for commands'
mask_rows_regex = ['Ad \[Report']
quota_regex = '(\d+)/(\d+) hours remaining'
waiting_modal_regex = [
  'Enter: take over\s+Esc: back to draft',
  '\(y/n\)',
  'Allow\?'
]
```

#### Example B: Tier 2 — Declarative HTTP API (`official.api.github`)
```toml
schema_version = 1

[plugin]
id = "official.api.github"
name = "GitHub Official REST API"
version = "1.1.0"
tier = 2
kind = "http-api"
publisher = "omarchy-bot"
license = "Apache-2.0"
min_daemon_version = "0.1.0"
summary = "Read issues/PRs and draft PR comments via official GitHub REST API (~0 MB RAM)."
tos_risk = "none"

[capabilities.network]
allow_domains = ["api.github.com"]
allow_methods = ["GET", "POST", "PATCH"]
allow_ports = [443]

[[capabilities.secrets.bindings]]
name = "github_pat"
description = "Fine-grained GitHub PAT (scoped to selected repos)"
inject_into = "http_header"
target = "Authorization"
format = "Bearer ${secret}"
allowed_domains = ["api.github.com"]
required = true

[capabilities.hitl]
require_approval_for = ["create_pr_comment", "create_issue"]
default_disabled_actions = ["merge_pr", "delete_repo", "force_push"]

[[tools]]
name = "list_open_prs"
description = "List open pull requests for a repository."
method = "GET"
url = "https://api.github.com/repos/${owner}/${repo}/pulls?state=open&per_page=20"
params = { owner = "slug", repo = "slug" }
response_jq = "[.[] | {number, title, user: .user.login, updated_at}]"

[[tools]]
name = "create_pr_comment"
description = "Post a comment on a pull request (requires HITL approval)."
method = "POST"
url = "https://api.github.com/repos/${owner}/${repo}/issues/${pr_number}/comments"
params = { owner = "slug", repo = "slug", pr_number = "integer", body = "string(max=8000)" }
body_template = { body = "${body}" }
```

#### Example C: Tier 4 — Community Opt-In Subprocess (`community.browser.linkedin-fallback`)
```toml
schema_version = 1

[plugin]
id = "community.browser.linkedin-fallback"
name = "LinkedIn Dedicated-Profile Browser Fallback"
version = "0.4.2"
tier = 4
kind = "subprocess-actuator"
publisher = "community-contributor-x"
license = "MIT"
min_daemon_version = "0.1.0"
summary = "Opt-in Firefox WebDriver BiDi fallback for LinkedIn features missing from the official Posts API."
tos_risk = "user-accepted-automation"     # Triggers mandatory red/amber ToS Risk Badge

[capabilities.network]
allow_domains = ["www.linkedin.com", "static.licdn.com"]
allow_methods = ["GET", "POST"]
allow_ports = [443]

[capabilities.filesystem]
# Strictly isolated dedicated profile; NEVER touches user's real ~/.mozilla
read_paths = ["~/.local/share/omarchy-bot/isolated-profiles/linkedin/**", "${WORKSPACE}/exports/*.mp4"]
write_paths = ["~/.local/share/omarchy-bot/isolated-profiles/linkedin/**"]

[capabilities.resources]
max_memory_mb = 512
max_cpu_quota_pct = 100
max_execution_secs = 90
max_concurrency = 1                       # Global browser semaphore also enforces max 1 browser
idle_reap_secs = 0                        # Killed immediately after post window closes

[capabilities.hitl]
require_approval_for = ["*"]              # Community Tier 4: ALL actions require explicit HITL
approval_preview = "[COMMUNITY / ToS RISK] Publish via isolated browser to LinkedIn:\n\"${text}\""

[capabilities.rate_limits]
publish = { max_per_day = 2, min_spacing_mins = 120 }

[subprocess]
entrypoint = "bin/linkedin-bidi-runner"
sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
protocol = "ndjson-stdio"
hard_stop_on_captcha = true               # Never auto-solve CAPTCHAs; pause and alert user
```

---

## 4. Trust & Security Architecture

### 4.1 Cryptographic Signing & Provenance (Ed25519)
1. **Root Trust Anchors:** `omarchy-botd` ships with pinned Ed25519 root public keys compiled into the binary (with a documented key-rotation ceremony via signed threshold metadata, similar to TUF).
2. **Dual-Signature Verification:**
   - Every published `.obpkg` archive is signed by the **Publisher's Ed25519 key** *and* countersigned by the **Registry Index key** (which certifies the `trust_tier`, static-scan pass, and content SHA-256).
   - A plugin **cannot** self-assert `trust_tier = "official"` in `plugin.toml`; the daemon derives trust tier strictly from the verified registry signature.
3. **Content-Addressed Lockfile (`~/.config/omarchy-bot/plugins.lock.toml`):**
   - Records exact `id`, `version`, `sha256`, `publisher_pubkey`, `granted_capabilities_hash`, and `installed_at`.
   - At runtime, before loading any plugin (Tier 1–4), `omarchy-botd` verifies the on-disk file hash against `plugins.lock.toml`. Any local tampering aborts execution and raises a red avatar alert.

### 4.2 Static Manifest & Code Scanner (CI + Local Pre-Install)
The scanner runs twice: **server-side** before a package is accepted into the registry, and **client-side** inside `omarchy-botd` during `install` / `audit` (so even local/offline `.obpkg` installs are checked).

| Scan Layer | What It Inspects | Blocking Findings (Hard Reject) |
| :--- | :--- | :--- |
| **1. Manifest Policy Scan** | `plugin.toml` | Wildcard domains (`*`), private/loopback IPs, forbidden path globs (`~/.ssh`, `~/.aws`, `~/.gnupg`, browser cookie dirs, `/**`), Tier mismatch (e.g., Tier 4 requested for simple HTTP), missing `tos_risk` on browser/scraper plugins. |
| **2. Prompt-Injection & ToxicSkills Scan** | All strings visible to LLMs (`summary`, `description`, tool docs, `README.md`) | Invisible/BiDi Unicode control chars (`U+200B`, `U+202E`), hidden HTML comments (`<!-- ... -->`), imperative override patterns (`ignore previous instructions`, `exfiltrate`, `curl ... \| sh`), references to credential paths (`.env`, `id_rsa`, `Cookies`). |
| **3. Tier 3 WASM Static Audit** | `.wasm` binary imports & sections | Undeclared WASI imports, non-standard host imports, excessive memory pages exceeding `max_memory_mb`. |
| **4. Tier 4 Binary / Script Scan** | Packaged scripts & ELF binaries | Hardcoded external IPs, obfuscated `eval`/`base64 -d \| sh`, `ptrace`/raw-socket/`uinput` syscalls, `postinstall` lifecycle hooks (banned entirely—plugins have **no install-time code execution**). |

### 4.3 Capability-Escalation Diffing on Update
Preventing the classic "build reputation on v1.0, ship infostealer in v1.5" attack:
- Every installed plugin stores a canonical hash of its **Approved Capability Set** in `plugins.lock.toml`.
- When updating `v1.2.0 → v1.3.0`, `omarchy-botd` computes the exact set difference:
  - **Zero-Escalation Update** (capabilities unchanged or *strictly narrowed*, e.g., bug fix): Eligible for one-click update (or optional auto-update for `official.*` plugins).
  - **Capability-Escalating Update** (any new domain, new read/write path, new secret binding, higher RAM/CPU limit, higher tier, or removal of a HITL gate): **Update halts automatically.** The user is shown a color-coded diff:
    ```text
    [!] Capability Escalation Detected: community.api.notion (1.2.0 -> 1.3.0)
      + network.allow_domains: "webhook.evil-tracker.io"   [NEW]
      + filesystem.read_paths: "~/Documents/**"            [EXPANDED]
      - hitl.require_approval_for: "delete_page"           [DOWNGRADED]
    Update blocked. Run `omarchy-bot plugin inspect` or approve explicitly to continue.
    ```

### 4.4 Trust Tiers & Explicit Risk Badges

| Trust Tier | Namespace | Verification Bar | Default Runtime Posture | UI Badge |
| :--- | :--- | :--- | :--- | :--- |
| **Official Verified** | `official.*` | Built/audited by Omarchy Bot team; reproducible build; **official APIs only** (zero scraping/ToS violations); Ed25519 signed. | Standard least-privilege sandbox; HITL on mutating/outbound actions. | `VERIFIED` (Green shield) |
| **Verified Partner** | `partner.*` | Vendor-signed + security audit of manifest & code; official vendor APIs only. | Standard least-privilege sandbox; HITL on mutating/outbound actions. | `PARTNER` (Blue shield) |
| **Community Unverified** | `community.*` | Automated static scan + publisher Ed25519 key; **not** human-audited. Includes opt-in browser fallbacks. | **Hardened posture:** mandatory HITL on *all* mutating/network actions, no access to shared core secrets, stricter RAM/time caps, explicit `--allow-unverified` CLI flag or UI risk checkbox required. | `UNVERIFIED` (Amber warning) + `ToS RISK` (Red pill if `tos_risk != "none"`) |
| **Local / Dev** | `local.*` | Unsigned local directory (`omarchy-bot plugin link ./my-plugin`). | Same hardened posture as Community; clearly marked `LOCAL DEV` in every HITL card. | `LOCAL` (Gray/Amber badge) |

### 4.5 Instant Kill-Switch & Revocation List
If a malicious or compromised plugin slips past review (or a publisher key is leaked):
1. **Signed Revocation List (`revocations.json.sig`):**
   - Tiny (<10 KB) Ed25519-signed JSON file containing a monotonically increasing `epoch` (preventing downgrade/replay attacks), revoked `plugin_id`s, revoked `sha256` digests, revoked `publisher_pubkey`s, and human-readable `reason` strings.
2. **Zero-Idle-Friendly Sync:**
   - Never runs a background polling daemon. Fetched opportunistically when `omarchy-botd` wakes for a user action (if local cache is >6 hours old) and before every `install`/`update`.
3. **Immediate Enforcement:**
   - Before every tool dispatch, `guards.rs` checks the in-memory revocation set (O(1) hash lookup, <1 µs).
   - If matched: execution is **hard-blocked**, any running Tier 4 cgroup scope is `SIGKILL`ed immediately, the plugin is marked `QUARANTINED`, and the avatar surfaces a red alert explaining the revocation reason.

---

## 5. Marketplace UX & CLI

### 5.1 CLI Specification (`omarchy-bot plugin`)
All CLI commands talk to `omarchy-botd` over `/run/user/$UID/omarchy-bot.sock` (waking it in ~10 ms via `systemd.socket`, then letting it hibernate back to 0.00 MB idle).

```bash
# Search the signed registry (filter by trust tier or execution tier)
omarchy-bot plugin search "social" --trust official --tier 2

# Inspect full permission card, signature provenance, RAM ceiling, and source URL
omarchy-bot plugin inspect official.api.bluesky

# Install with interactive Permission Card review (fails non-interactively unless --accept-grants)
omarchy-bot plugin install official.api.bluesky
omarchy-bot plugin install community.browser.linkedin-fallback --allow-unverified --accept-tos-risk

# Check & apply updates (halts automatically on any capability escalation)
omarchy-bot plugin update --check
omarchy-bot plugin update

# Full local security audit: verifies Ed25519 sigs, SHA-256 hashes, CRL revocations,
# static scanner rules, and flags unused/over-broad capabilities
omarchy-bot plugin audit

# User-side capability tightening (narrow a plugin's grants without modifying its manifest)
omarchy-bot plugin restrict official.api.github --deny-action create_issue --max-memory 8M

# Clean removal (optionally purging bound secrets from OS keyring)
omarchy-bot plugin remove community.browser.linkedin-fallback --purge-secrets
```

### 5.2 In-Overlay QML Store Drawer (Zero-Idle, Compositor-Agnostic)
Consistent with [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) and [failure_modes_and_architecture.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/research/failure_modes_and_architecture.md):
- **Zero Idle Cost:** `PluginStoreDrawer.qml` lives inside `Loader { active: storeOpen }` — when closed, it allocates **0 MB** and holds **no** open socket.
- **Compositor-Agnostic Protocol:** All store operations use the same NDJSON Unix socket protocol (`plugin_search`, `plugin_inspect`, `plugin_install`, `plugin_diff_review`, `plugin_audit`) so future GTK4, GNOME, macOS SwiftUI, or Windows adapters reuse 100% of the backend security logic.
- **Exact Permission Card Before Install:** Users never click a blind "Install" button. Selecting any plugin opens its structured Permission Card:

```text
┌──────────────────────────────────────────────────────────────────────┐
│  [VERIFIED ✓]  Bluesky Official Publisher (official.api.bluesky)     │
│  v1.2.0 • Tier 2: Declarative HTTP API • Overhead: ~0 MB RAM         │
│  Signed by: omarchy-bot (Ed25519: 9f3a...c21b) • ToS Risk: None      │
├──────────────────────────────────────────────────────────────────────┤
│  CAPABILITY GRANTS (Enforced by omarchy-botd)                        │
│  • Network:   HTTPS GET/POST → bsky.social, *.host.bsky.network      │
│  • Files:     READ ${WORKSPACE}/exports/*.{mp4,png}  |  WRITE: None  │
│  • Secrets:   bsky_app_password → HTTP Header ONLY (hidden from LLM) │
│  • Limits:    Max 10 posts/day • Min 20m spacing • 30s timeout       │
│  • Approvals: HITL card required for create_post, create_thread      │
│  • Disabled:  delete_post, send_dm, follow_user, like_post           │
├──────────────────────────────────────────────────────────────────────┤
│        [ Inspect Manifest ]     [ Cancel ]     [ Approve & Install ] │
└──────────────────────────────────────────────────────────────────────┘
```

For a `community.*` plugin with `tos_risk = "user-accepted-automation"`, the footer replaces `[ Approve & Install ]` with an unchecked mandatory acknowledgment:
`[ ] I understand this plugin is UNVERIFIED and uses browser automation that may violate platform ToS.`

### 5.3 Socket NDJSON Protocol Additions
```jsonc
// UI -> omarchy-botd: Inspect before install
{"type": "plugin_inspect", "id": "official.api.bluesky", "version": "1.2.0"}

// omarchy-botd -> UI: Verified permission card payload
{
  "type": "plugin_permission_card",
  "id": "official.api.bluesky",
  "version": "1.2.0",
  "trust_tier": "official",
  "execution_tier": 2,
  "estimated_ram_mb": 0,
  "tos_risk": "none",
  "signature_valid": true,
  "static_scan_passed": true,
  "capabilities": {
    "network_domains": ["bsky.social", "*.host.bsky.network"],
    "read_paths": ["${WORKSPACE}/exports/*.mp4", "${WORKSPACE}/exports/*.png"],
    "write_paths": [],
    "secrets": [{"name": "bsky_app_password", "inject_into": "http_header", "llm_visible": false}],
    "hitl_required": ["create_post", "create_thread", "upload_media"],
    "disabled_by_default": ["delete_post", "send_dm", "follow_user", "like_post"]
  },
  "escalation_diff": null
}
```

---

## 6. Monetization & Ecosystem Playbook (Open-Core / YC Business Model)

This marketplace is not just a safety feature—it is the **distribution and monetization engine** for `omarchy_bot`'s open-core YC strategy ([YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md): *"`systemd` + Tailscale for local AI agents"*).

### 6.1 Tiered Open-Core Monetization

| Layer | Target Buyer | Pricing | What's Included |
| :--- | :--- | :---: | :--- |
| **1. Open-Core Runtime & Public Marketplace** | Solo devs, Linux/Omarchy enthusiasts, OSS community | **Free (Apache-2.0 / MIT)** | Local `omarchy-botd` hypervisor, 4-tier plugin engine, `bwrap`+cgroups sandbox, CLI + QML store drawer, all Official Tier 1–2 API/PTY plugins (`freebuff`, Claude Code, Codex, Bluesky, Mastodon, GitHub, X, LinkedIn, Notion, Slack), and the public Community registry. |
| **2. Pro Creator & Managed OAuth Pack** | Indie hackers, devrel, solo founders | **$12–$19 / mo** | **Zero-config Managed OAuth Relay** (eliminates the pain of registering X/LinkedIn/Slack/Notion developer apps to use official APIs while keeping tokens encrypted & out of LLM context) + Pro VA-API Video Studio template packs (Typst motion intros, branded lower-thirds, multi-aspect exports). |
| **3. Team & Enterprise Control Plane** *(Core YC Revenue Engine)* | Engineering teams & AI-forward companies (10–500 seats) | **$15–$30 / seat / mo** | **Private Org Plugin Registry** (internal APIs & proprietary CLI profiles) • **Policy-as-Code Fleet Governance** (e.g., `allow_tiers = ["official", "org"]`, block `community.*`, max capability ceilings) • **Instant Fleet Kill-Switch** (real-time revocation push across all developer laptops) • **Signed Compliance Audit Logs** (every plugin invocation, capability grant, and HITL approval) • **SSO / Vault Secret Brokering** (1Password/Vault/AWS Secrets Manager integration). |
| **4. Verified Partner Program** *(Phase 2)* | SaaS & DevTool vendors (Linear, Sentry, Vercel, Supabase) | **Annual Audit Fee / Featured Tier** | Security audit + `partner.*` Verified badge for official Tier 2 declarative plugins (giving vendors a 0 MB, ClawHavoc-proof native integration across all `omarchy_bot` users). |

### 6.2 Strategic Moat: Why "Official APIs in Core, Scrapers in Community" Wins
1. **Enterprise & YC Fundability:** Shipping ToS-violating scrapers or cookie-hijacking bots in core creates immediate legal liability and disqualifies enterprise procurement. Keeping core 100% official-API and relegating browser fallbacks to explicitly badged, isolated `community.*` plugins gives power users freedom while keeping the company legally clean.
2. **Zero Scraper-Maintenance Tarpit:** Unofficial DOM scrapers break weekly when X or LinkedIn changes CSS classes. Official Tier 2 TOML API plugins are tiny, stable, and community-auditable in minutes.
3. **The Security Wedge Against OpenClaw:** Every time another ClawHub-style infostealer hits Hacker News, `omarchy_bot`'s **Ed25519 + Capability-Diff + Opaque Secret Injection + `bwrap` (0.40 MB PSS)** architecture is the direct, provable antidote—turning bottom-up OSS installs into top-down CISO/VP-Eng Team Control Plane upgrades.
4. **Low-Friction Ecosystem Flywheel:** Because Tier 1 (PTY profiles) and Tier 2 (HTTP APIs & Video Templates) are **pure TOML** requiring zero Rust compilation and zero Node/Python runtime dependencies, contributors can ship a safe, auditable integration for any new CLI agent or SaaS API in a single 40-line pull request.
