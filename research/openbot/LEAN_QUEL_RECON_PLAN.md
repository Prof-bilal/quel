# Lean Quel dashboard reconstruction plan

Date: 2026-12-12

## Reconnaissance result

OpenBot on this machine is version 0.88.0, distributed as `/home/abullah/Applications/OpenBot-0.88.0-x86_64.AppImage`. Its desktop entry launches an Electron application. The observed process command line reports Electron 45.3.4, Chromium renderer, GPU process, utility processes and the OpenBot profile under `~/.config/OpenBot`.

The installed copy did not expose a normal dashboard window during this capture. The desktop compositor continued to show the existing terminal/X windows while OpenBot started its Electron processes. The three captures are retained as desktop-level observations. They are not claimed as screenshots of OpenBot's dashboard.

- `openbot-first-run.png` records the desktop after the installed launch command.
- `openbot-observed-desktop.png` records the desktop state while the OpenBot launch was being inspected.
- `openbot-isolated-launch.png` records the desktop during a launch with a temporary profile.

The isolated Electron process tree measured approximately 306 MiB PSS after four seconds, across the main process and child processes. This is a comparison observation, not a target for Lean Quel.

The local OpenBot source is a stronger UI reference for the complete inventory. It uses SolidJS and Electron and contains the following shell model.

```text
server rail → page rail → resizable sidebar → agent/channel conversation
                         ↘ full-page overlays and modal surfaces
```

The source confirms these primary pages and flows.

- Agents and direct conversations
- Team channels and direct messages
- Dashboard
- Workflows and workflow builder
- Tasks and schedules
- Usage and credits
- Library and files
- Email, companies and CRM
- Marketplace and skills
- Providers and server settings
- Personal settings, shortcuts and integrations
- Global search, notifications, approvals and agent dock
- First-run language, account, provider and first-agent setup

The Storybook inventory contains dedicated examples for `AgentDock`, `AgentActivity`, `AgentInstructions`, `AgentMemories`, `AgentRoutines`, `AgentSkills`, `AgentThreads`, `FirstAgentSetup`, `ProviderPicker`, `CustomProviderDialog`, `Dashboard`, `Workflows`, `SettingsModal`, `GlobalSearch`, `Marketplace`, `Library`, `TaskList`, `Schedule`, `ApprovalCard`, `AgentUsage`, `FilesStorage`, `DirectConversation` and `ChannelConversation`. These stories are the screen-state catalogue for the mock.

Important visual behaviour to preserve from the source is a dark canvas, translucent raised surfaces, Inter typography, a persistent narrow page rail, a 280 px default left panel that can collapse to 88 px, resizable conversation panes, stacked modal surfaces, search and keyboard navigation, activity badges, unread state, agent avatars and a bottom composer.

## One-phase delivery

Everything below is one implementation phase. The workstreams are ordered for implementation and verification, not separate product releases.

### 1. Lean Quel foundation

- Keep the native Rust application in `ui/` and rename the product-facing binary and launcher to `lean-quel`.
- Keep the current `egui` and Wayland layer-shell foundation as the desktop host.
- Add a windowed `eframe` fallback for X11 and unsupported compositors.
- Use one process, one graphics context and one state store.
- Keep the backend behind a trait so the mock remains replaceable by `queld` NDJSON IPC.
- Add a `ResourceBudget` service that samples `/proc/self/smaps_rollup`, process CPU time and render state.

### 2. Complete dashboard shell

Implement the complete OpenBot-inspired shell with mock data.

- Server and workspace rail
- Page rail with agents, dashboard, workflows, tasks, schedule, usage, library, marketplace, providers, settings and help
- Resizable/collapsible sidebar
- Conversation workspace with agent, channel and direct-message modes
- Overlay host for settings, provider dialogs, search, approvals and confirmations
- Status badges, unread counts, activity states and keyboard shortcuts
- Layout persistence and monitor-safe position recovery

### 3. Agent workspace

- Agent list, folders, pinning, hidden agents and agent ordering
- Agent chat with streaming mock messages, tool activity, task threads and side threads
- Team channels and direct people conversations
- Composer with attachments, slash commands, mentions, draft persistence and send states
- Agent dock for active work, approvals, waiting states and completion
- Agent setup and editor with instructions, provider/model, skills, schedules, memories, voice and appearance
- Agent import, duplicate, delete and undo flows

### 4. Dashboard and work surfaces

- Dashboard cards for agent activity, usage, pending actions and recent work
- Workflow list, workflow canvas, node palette, connections, run/debug state and history
- Task list and schedule calendar
- Usage, credits and provider quota views
- Library/files browser with folders, search and file previews
- Email, companies and CRM mock views
- Marketplace and skill preview/import flows

### 5. Settings and integration surfaces

- Personal settings, appearance, language, shortcuts, sounds, chat colour and motion
- Server settings, provider picker, model picker, custom provider form and OAuth/code-login mock flows
- MCP, browser, GitHub, Slack, Discord, Telegram, WhatsApp and storage connector panels
- Vault and API-secret surfaces with masked mock values
- Account, update, license, billing, credits and remote-server flows
- Global search across agents, messages, pages, settings, workflows and files

### 6. Mock backend and persistence

- Seed realistic agents, channels, messages, workflows, files, usage and provider states.
- Make every button, modal, selector, drag action, search result and form work without a running daemon.
- Model long-running work as deterministic events so the agent dock and approval cards can be tested.
- Persist versioned local state under `$XDG_STATE_HOME/lean-quel` with atomic writes.
- Keep secrets out of the mock store and reject secret-looking values in test fixtures.
- Add a future-compatible NDJSON command/event boundary for agent, conversation, workflow, provider and resource events.

## Memory and performance design

The target is 45–70 MiB PSS for the idle dashboard on this machine. The current Quel overlay measured 62.72 MiB PSS with three idle mascots, which fits the upper bound but misses the earlier 45 MiB stretch target. The benchmark also showed LLVM and Mesa mappings as the largest contributors.

Lean Quel will enforce the upper bound as a release acceptance criterion.

- Render at adaptive 15 FPS while visible and stop repainting when unchanged.
- Use one texture atlas, one font set and shared mascot geometry.
- Keep the 3D mascot renderer optional and suspend it when agents are hidden or the dashboard is idle.
- Use a 2D avatar fallback for low-memory mode and for lists.
- Virtualize long agent, message, file, workflow and marketplace lists.
- Bound chat history and keep only the visible message window in egui layout.
- Avoid WebView, Electron, browser processes, embedded terminals and per-agent subprocesses.
- Do not load provider SDKs in the UI process.
- Measure cold launch, idle, dashboard, chat, workflow canvas, creator, six-agent and ten-agent states.
- Record PSS/RSS, CPU, frame cadence, texture memory and process count in `ui/benchmarks/LEAN_QUEL_PHASE_1.md`.

Acceptance bands are PSS ≤70 MiB for normal idle dashboard, PSS ≤70 MiB for three agents, PSS ≤85 MiB during creator/workflow interaction, CPU ≤1% while idle and zero extra processes created by the UI.

## Verification matrix

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo build --locked --release
desktop-file-validate assets/LeanQuel.desktop
```

Run deterministic interaction tests for navigation, resizing, agent creation, editing, mentions, direct and team chat, approvals, workflow runs, provider selection, search, settings persistence and recovery from malformed state.

Run a Hyprland smoke pass that opens the overlay, captures each major surface, drags an agent, opens the creator, sends a chat message, opens search, runs a mock workflow, hides the overlay and relaunches it. Save screenshots under `research/openbot/screens/` with a state name and timestamp.

## Explicit limitations from this reconnaissance

- The installed OpenBot dashboard was not reachable as a normal visible window during the bounded launch capture. The first-run/login surface and local source/stories are therefore the evidence base.
- OpenBot is Electron and its process model is not a memory target for Lean Quel. Its interaction and information architecture are the reference.
- The REA skill is installed and Codex registration is aligned. The REA doctor reports the host Node runtime is outside its preferred patch range when invoked through the default Node path. Setup succeeded when run with the already-installed Node 24.22.1 runtime.
- The 45 MiB target is a stretch goal. The practical first acceptance gate is 70 MiB PSS with no Electron/WebView child processes.
