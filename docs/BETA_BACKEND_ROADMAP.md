# Quel beta backend implementation plan

Planning baseline • 13 December 2026 • Linux desktop • design only; backend source is currently removed.

The backend crates and their UI integrations were removed from the working tree on 13 December 2026 at the user's request. The source snapshot is preserved in `../quel-backend-backup-2026-12-13.tar.gz`. This document is a proposed architecture and roadmap, not a description of code currently present. The linked verification ledger records historical results from that archived implementation.

## Release decision

Ship a local workspace first. Open Social Hub directly on a fresh install. Show “Connect a model” when generation is requested without a ready provider. Preserve the draft and return to it after setup. Let people write, arrange and approve drafts without a network or a Quel account. Distinguish local storage from local inference. Selecting a remote model sends the submitted context to that provider.

Keep the centered email flow for an optional Quel account when a real hosted feature requires identity. Keep provider login and social network authorization independent. If the beta must be invitation-only, move the account milestone before distribution and enforce access on the server for hosted features. A desktop prompt cannot enforce access to locally installed code.

**First useful release test** — open the overlay on a clean profile, enter a voice guide, repurpose text for LinkedIn, review the team prompt, send it to one selected model, save a completed answer as a draft, edit it, assign Friday, approve, restart offline and find the same approved version. There should be one generation and zero external posts.

This replaces the beta sequencing in [the original backend proposal](BACKEND_PHASE_PLAN.md). Its B1 combines a runtime fork, IPC, isolation, MCP, performance research and storage. B2 combines explicit user preferences with speculative autonomous work. B3–4 target screens outside this beta. B5 combines messaging, terminals and media. B6–7 cover commercial distribution and learned optimization. Keep the useful boundaries, build Quel's own Rust runtime, and require measurements before adopting resource claims. No ZeroClaw, cloud dependency, browser pool, ML scheduler or Lab work in the critical path.

## Findings and integration map

This table records the initial planning baseline, not current implementation status. Paths below are relative to [the UI source](../ui/src/); API names in the table are proposals. The verification ledger is historical evidence for the archived backend source, not a claim about the current workspace.

| Surface | Current behavior | Owning operation and milestone |
|---|---|---|
| First run, Settings, About, setup replay | app.rs gates startup on an email string. login.rs accepts demo codes. Onboarding is replayable. | Local startup, settings and profile preferences in P0. Optional account in P12. Remove simulated copy from live paths. |
| Overlay, mascots, radial menu, theme, Alive/Low, windowed mode | Real UI state and renderer handoff. Both Wayland renderers can sleep indefinitely. | UI owns presentation. runs.snapshot and wake notifications in P1–2. Preserve placement and panel on reconnect. |
| Agent editor, roster, model picker | Core, Scout and Builder seeded. Models and skills use indices. | agents.save, models.list, skills.save in P2–4. Keep starter profiles editable. |
| Direct, quick and team chat, mentions, activity | send_draft pushes a message, consumes Vault context, then sets model and effort after Mock answers. Timed queue, /error and custom skill demo can rewrite output. | runs.start, runs.cancel, runs.get, run.delta and run.ended in P3–4. Use one dispatch path for every composer. |
| Providers, PC scan, custom endpoints | Four brands, 16 static models, simulated percentages. Endpoint key and header are skipped by serde. | providers.probe, models.list, credentials.set, usage.read in P3/P6. Separate installed, reachable, authorized, ready and unavailable. |
| Queue and Calendar | SocialPost has body, channel, weekday and approved flag. No stable ID, account, date or delivery receipt. | posts.save, posts.plan, posts.approve in P5. publishing.send in P11 only. |
| Repurpose, Brand voice and Community | social.rs appends source/template and voice to the existing team draft. Community is three bundled templates. | Preserve editable preview, add posts.from_message and provenance in P5. Keep templates local. |
| Board | Sample tickets and local stage/assignment logic | tickets.move, tickets.run and tickets.review in P8. |
| Channels | Internal rooms, generated bridge messages and simulated approvals | channels.append, tickets.from_message in P8. connectors.sync and outbound.approve in P10. |
| Mind & Taste, Stack & Docs | Local rules/goals, sample monitoring, keyword attachments and mock research | context.preview, context.commit and sources.refresh in P9. Preserve explicit project scope. |
| Skills and Plugins | Custom skill editor works. Three plugin flags and local browser approval demo confer no external access. | Prompt-only skills in P4. grants, revoke and typed tool calls in P9–10. |
| Freebuff | Installed separately, absent from the beta provider catalog | Manual terminal entry in P7. Never select for team generation or automatic retries. |
| Dashboard, demo, benchmarks | main.rs selects a separate dashboard. Startup replay writes a canned team exchange when thread 0 is absent. | Keep fixtures in isolated demo/test profiles. Exclude dashboard from production navigation. REA, AgentTube and Lab stay out. |

## Rust architecture and contracts

Use two local processes because a live request must survive a renderer restart. Keep one small protocol library. Add the account server only at P12.

- **ui/** keeps egui, rendering, draft editing, optimistic views and a bounded background client. No provider HTTP or SQLite on the paint thread.
- **protocol/src/** contains versioned serde types in lib.rs, commands.rs, events.rs and error.rs. No egui, database or runtime dependencies.
- **daemon/src/** builds queld. Start with main.rs, ipc.rs, store.rs, runs.rs and providers/ollama.rs. Add social.rs, context.rs, board.rs, connectors/ and policy.rs as milestones need them. Keep migrations in daemon/migrations and black-box fixtures in daemon/tests.
- **cloud/** later hosts Quel accounts on infrastructure you control. It never receives local conversations, provider keys or project files as part of login.

Prefer Tokio with a small bounded worker pool, serde_json, one reused reqwest client with rustls, and rusqlite on a dedicated single writer thread. Keep transactions short and never hold them across HTTP. Use OS credential storage for durable secrets. Offer session-only use when it is locked. Add libraries incrementally. Keep the UI build independent of server dependencies.

### Local connection

Use a private directory under XDG_RUNTIME_DIR (0700) and a 0600 Unix socket. Verify peer UID, avoid following stale symlinks, and prevent a second writer. Same-user applications remain part of the trust boundary. Start on demand, reconnect after renderer handoff and exit after an idle grace period with no clients, jobs or scheduled work. Add systemd user activation only if packaging needs it. No localhost web API for desktop commands.

Use newline-delimited JSON with a negotiated major version, maximum 256 KiB per frame initially, bounded queues and paged history. Example exchange, with a shortened result body:

~~~json
{"v":1,"id":"c1","op":"runs.start","key":"submission-42","args":{"thread":"team","targets":["agent-1"],"model":"local/model-a","effort":"default","text":"Draft a launch post","context_rev":7}}
{"v":1,"id":"c1","ok":true,"run":"r42","message":"m42"}
{"v":1,"event":"run.delta","run":"r42","seq":1,"agent":"agent-1","text":"Meet"}
{"v":1,"event":"run.ended","run":"r42","seq":2,"state":"completed","message":"m43"}
~~~

1. hello negotiates features. Subscribe before reading the snapshot and reconcile by sequence. UI sends stable IDs and a client submission key. The daemon validates the destination, model, permissions, size and expected revision.
2. Persist the user message, immutable execution settings, context reference and queued run atomically before acknowledgment. Same key and payload returns the original receipt. Reuse with changed payload returns conflict. Resolve a lost acknowledgment by key before retrying.
3. Stream display text in coalesced batches. Keep partial state bounded, checkpoint periodically and commit the final message before notification. A sequence gap triggers runs.get with current text and sequence. A slow client can reconnect without restarting inference.
4. Queued → running → completed, failed, cancelled or interrupted. Add waiting_for_approval only for authorized tools. Exactly one terminal transition per run. Cancel stops local consumption, and remote billing may still occur. On daemon restart mark abandoned requests interrupted. Never replay a potentially billed request automatically.
5. Errors include code, safe explanation, retryability and request ID. Distinguish unavailable, auth_required, unsupported, rate_limited, busy, stale_revision, invalid_input and storage_full. Preserve unsent text on rejection. Log identifiers, timings, queue depth and outcomes without prompt bodies, keys or raw provider errors.

### Storage and recovery

SQLite WAL under XDG_DATA_HOME/quel with restricted directory permissions. Use foreign keys, migration versions, unique submission keys, indexed thread history and a single instance lock. Store agents, skills, provider profiles and model IDs, threads, messages and runs first. Add posts, post revisions, voice, tickets, rooms, source links, grants, outbound attempts and receipts by feature. Use unique remote IDs scoped by connector/account. UI preferences, mascot positions and handoff remain local. Explicitly separate UI-only drafts from submitted messages.

Import ui-v1.json from original bytes before State::load_from can silently substitute defaults. Back up first. Freeze the legacy model-index mapping, preserve IDs, custom skill references, drafts and attachments, and flag unresolved models for selection. Never interpret a saved email, plugin boolean, sample approval or legacy usage as authorization. Preserve ambiguous old data as local history with external actions disabled. One owner per migrated domain. Stop legacy writes to migrated fields. Validate counts and relationships in a transaction, record the import fingerprint, and rerun safely. Keep the original intact on corruption, disk-full or unsupported versions. Restore into a separate profile for rollback tests. Export newer work before downgrading.

## Implementation order and verification

Work on one milestone at a time. Each depends on the previous foundation unless indicated. Keep each change independently reviewable. Record the revision, exact commands, fixtures, result, failure evidence and rollback in a per-phase test report. A skipped live check remains outstanding.

### P0 · Honest local first run

Change app.rs, app/login.rs, onboarding.rs, settings.rs, about.rs, state.rs and main.rs. Remove automatic demo sign-in from normal startup, fence replay and fake activity behind explicit demo mode, and prevent live sends from succeeding until a provider exists. Keep the existing overlay and optional setup replay. Keep existing profiles intact.

**Pass** — fresh offline startup reaches Social Hub with no email, synthetic posts, tickets or messages. Existing profiles retain drafts. No provider means a recoverable setup action. Demo still exercises the original samples. Update the login regression to cover both modes.

### P1 · Workspace, IPC and sleeping UI

Add root Cargo workspace, protocol, daemon, ui/src/backend.rs and a wake source in wayland.rs. Move release profile settings to workspace root and preserve existing launcher/benchmark binary paths or update all consumers together. Implement hello, ping, subscribe, disconnect and reconnect. Add eventfd or a pipe to both native poll loops and mark the frame dirty. Use request_repaint for eframe.

**Pass** — fragmented frames, invalid versions, oversized input and a second daemon are handled deterministically. An event wakes an idle SHM and GL overlay without mouse input. Windowed mode works. No periodic idle poll added. Killing the daemon shows disconnected, never demo output.

### P2 · Durable workspace and run ledger

Implement store.rs, migrations, legacy importer, profiles and runs in daemon. Move chat history and agent settings first. Retain unmigrated slices behind the legacy reader. Test the run lifecycle using a deterministic test-only adapter.

**Pass** — import twice yields identical counts. A corrupt fixture is preserved. Simulate a crash before and after acknowledgment, cancel during streaming, duplicate a submission and reconnect after Alive/Low switching. Verify one user message and one terminal outcome per accepted run. Test a full disk and stale edit.

### P3 · First real provider and direct chat

Implement providers/ollama.rs, app/providers.rs, model_picker.rs, chat.rs and activity.rs. Probe the configured local origin with [GET /api/tags](https://docs.ollama.com/api/tags). Use [POST /api/chat](https://docs.ollama.com/api/chat) and its streamed completion marker. Normalize the existing /v1 preset explicitly for the native adapter. Do not rewrite arbitrary custom endpoints. Resolve the selected model before dispatch. Start with one concurrent generation and finite connect, stall and overall deadlines.

**Pass** — test split UTF-8, an error mid-stream, EOF without completion, empty model list, connection refused, cancellation and successful restart. Verify one actual local model response in the overlay, recorded with model ID and no canned suffix. If Ollama is unavailable keep that check open. Do not pull models silently.

### P4 · Agent behavior, team chat and skills

Unify send_draft, quick_chat.rs, mentions.rs, editor.rs and skills.rs. Resolve direct destination or unique explicit mentions, then team selection. Preserve existing team targeting with visible recipient count and estimated number of calls before a fan-out. Allow a single recipient for Social tasks. Apply explicit request override, thread override, agent preference and workspace default in that order. Reject disabled or missing models. Snapshot role, prompt, custom skill instructions, supported effort, bounded history and approved context. Use per-agent child runs under one submission.

**Pass** — overlapping names, duplicate mentions, three recipients, one failing recipient, retry of only the failed child, model changes mid-run and cancelled tasks all yield correct attribution. A custom skill reaches the provider once and cannot replace its response. No tools or command execution.

### P5 · Social Hub release candidate

Move app/social.rs data into social.rs and posts tables. Preserve append-to-draft behavior for Repurpose and Community. Add an explicit save-answer action with source message, selected platform and voice revision. Use stable IDs and optimistic revision checks. Keep weekdays as planning labels. Any material edit creates a new unapproved revision. Approval records the reviewed revision only.

**Pass** — run the first useful release test above. Verify all five platform choices, existing team drafts, duplicate save clicks, conflicting edits, empty voice, cancellation, offline edits and reopening. Network capture shows no social publishing request. This is the first private beta checkpoint.

### P6 · Additional model providers

Add OpenAI-compatible streaming first for compatible custom endpoints and llama.cpp. Then add each native provider independently with its own documented model IDs, auth, usage and error handling. Validate OmniRoute and FreeLLM per configured endpoint. Distinguish Claude, Codex and Gemini CLI installations from API access. Registry capabilities include chat, streaming, tools, effort and usage. Show unknown when costs or quotas are unavailable. Never substitute a paid remote provider for a failed local one.

**Pass** — each enabled adapter passes recorded stream fixtures and one opt-in live probe. Test 401, 429, timeout, incompatible endpoint, revoked key and keyring unavailable. Reject insecure remote HTTP by default, block cross-origin credential redirects and redact headers. No keys in DB, exports, crash logs or UI state.

### P7 · Human-operated terminals

Independent after P1. Add a separate “Terminal tools” area to providers.rs. Show Freebuff installation and instructions to open the official CLI in the user's terminal. A user may copy a draft explicitly and manually bring an answer back as user-supplied text. Keep the full official interface visible. No automatic submission, screen scraping, session takeover, quota extraction, ad filtering, hidden background sessions or automatic ticket completion.

On this machine freebuff -v returned 0.2.39. Its help lists login, doctor, /import, --continue, --cwd and --trust-agents, with no documented JSON or print mode. [Freebuff terms](https://freebuff.com/terms-of-service) restrict automation, third-party inference access and relaying, and require human initiation and presence. Obtain written permission before offering an automated integration. Historical PTY experiments are not a supported API.

**2 MiB experiment** — use an existing terminal first. For an embedded terminal benchmark use a benign local fixture and a permitted CLI. Compare a bounded Rust PTY plus VT parser rendered in existing egui against opening an external terminal. Start at 120×40, bounded scrollback, no transcript persistence, no automatic clipboard escapes. Measure warm UI + daemon baseline, then terminal-only delta with the same idle fixture, then the child process tree separately. Sample Linux smaps_rollup PSS over 30 seconds for ten runs per mode. Report median, p95 and peak, including any new terminal process. Target p95 incremental terminal overhead ≤2 MiB (2,048 KiB). Record cold start and memory after close separately. Do not claim a 2 MiB total. The [older benchmark](../bench/BENCHMARK_REPORT.md) reports 154.18 MB idle PSS direct and 213.03 MB via npm. These figures are historical, not fresh measurements.

**Pass** — no agent can dispatch to Freebuff. Missing CLI has a clear state. Closing a manual task never marks it successful. Test resize, Unicode, backpressure and cleanup with the fixture. If the budget fails, keep external terminal instructions and publish the measured result.

### P8 · Board and internal channels

Migrate board.rs and channels.rs with stable ticket, source message and room IDs. Persist assignments and guarded stage transitions. Make Run explicit. Acquire one lease per ticket revision, link progress and results, return completed work to Review, and require an explicit decision for Done. Keep discussion separate from execution.

**Pass** — two clicks or clients produce one run. Duplicate source conversion creates one ticket. Restart recovers interrupted work. Removing an assignee, rejecting a result or moving a card never starts a second generation.

### P9 · Context and local permissions

Migrate taste.rs and vault.rs rules, goals, project bindings, pinned URLs and attachments. Preview exact context before sending. Consume one-use attachments only on accepted submissions. Separate user instructions from fetched evidence with source, version and retrieval date. Start with manual refresh. Limit size and redirects, reject private network destinations for public document fetches and treat fetched material as untrusted. Add read-only Local files access to explicitly selected folders with revocable grants. No generic shell or unrestricted MCP.

**Pass** — wrong project, symlink escape, revoked access, stale evidence and hostile document instructions cannot expand access. A rejected send preserves the attachment. No background monitoring or upload without opt-in.

### P10 · Real plugins and external inbox

Replace the loopback demo in app/plugins/approval.rs with provider-supported authorization per connector. Start with GitHub read-only issues, then Calendar reads. Reuse grants and account selection for Channels. Add Slack, Discord, Telegram, Email, YouTube and Instagram one at a time only after validating scopes and transport. Keep unavailable bridges disabled. Store cursors and deduplicate by external ID. Default to read-only. Draft-and-approve requires an exact destination and content revision.

**Pass** — replayed events, missed pages, expired grants, wrong account, denied approval and reconnect do not duplicate tickets or send messages. Run a provider sandbox test before enabling each connector. Disable automatic outbound policy until separately reviewed.

### P11 · Optional publishing

Requires P5 and connector authorization. Start with one supported network and a controlled test account. Add account, absolute timestamp, timezone, approved revision, durable outbox and remote receipt. Confirm each outbound action. Treat unknown delivery as needing reconciliation. Never blindly retry a timeout. Support missed schedules only with a defined wake mechanism and explicit user policy. Add other platforms separately after validating their API access.

**Pass** — test DST boundaries, offline deadlines, revocation, edits after approval, duplicate callbacks and crash after remote acceptance. No post without current approval. Verify publication only in an authorized sandbox. Keep manual export when no supported API exists.

### P12 · Optional Quel cloud account

Requires a named cloud feature. Reuse the centered login card from Settings. Own the Rust axum service and database. [Brevo transactional email](https://developers.brevo.com/docs/send-a-transactional-email) can deliver messages via POST /v3/smtp/email. Keep its key server-side. A message ID means accepted for delivery, never verified identity.

Use POST /v1/auth/challenges → opaque challenge ID and resend time, POST /v1/auth/verify → scoped session, refresh rotation and logout/revocation. Generate random single-use codes, store a keyed digest bound to challenge and purpose, expire after five minutes, limit verification attempts and throttle sends by address and IP. Use uniform responses and redact addresses and codes. Keep refresh secrets in OS storage. Follow [NIST guidance on email limitations](https://pages.nist.gov/800-63-4/sp800-63b.html) and require stronger authentication such as passkeys before sensitive hosted actions. Local data stays accessible on logout.

**Pass** — simulated mail transport in CI, then a controlled delivery test. Exercise expired, replayed, concurrent and wrong codes, resend invalidation, delivery outage and revoked sessions. No Brevo key in desktop binaries. A legacy login string cannot establish a session.

### P13 · Distribution gate

Run before each public release for the enabled subset. Optional milestones never block the local beta while disabled. Verify locked builds, migration and restore on a clean profile and a realistic upgrade. Test both renderers, both themes, low-memory conditions and an offline machine. Keep an export path and rollback instructions. Document local data locations, remote transfers and limitations.

**Pass** — run cargo fmt --all -- --check, cargo clippy --workspace --all-targets --locked, cargo test --workspace --locked and cargo build --workspace --release --locked after workspace creation. Exercise the release overlay with isolated XDG paths. Compare idle CPU, PSS, first visible token, cancellation latency and reconnect time against recorded baselines. Block release on data loss, hidden remote fallback, duplicate external action, missed wake or leaked secrets.

## Baseline and next step

The existing UI passed 47 tests with cargo test --locked --manifest-path ui/Cargo.toml. Ollama is installed but 127.0.0.1:11434 refused the readiness probe during planning. No live generation, email delivery, terminal memory measurement or external post was performed. Begin with P0, then P1. The first end-to-end generation gate is P3 and the first complete Social Hub gate is P5.
