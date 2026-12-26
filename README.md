# Quel

![Status: Under Development](https://img.shields.io/badge/status-under%20development-orange)
![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-blue)

**A local-first terminal multi-agent studio written in Rust (`ratatui`).**<br>
**Designed to run 10+ AI coding, research, and growth agents on an 8 GB Linux laptop.**<br>
**Every agent runs inside Warden, while agent-lean keeps memory use low.**

> **Under development:** Quel is an early preview (`0.1.0`). Commands, screens, storage formats, and provider integrations can change. Test it in a workspace you can recover before using it on important work.

![Quel TUI demo: Team Chat with streaming bot replies, an inline approval card, and a diff preview](docs/assets/quel-tui-preview.png)

*Quel demo mode (`cargo run -p quel-tui -- --demo`): Team Chat with streaming bot replies, an inline approval card, and a diff preview.*

## Why Quel is different

| Common approach | Quel's difference |
|---|---|
| Cloud-only agent platforms and SaaS workspaces | Local-first terminal app. Your repository, files, SQLite state, and keys stay on your machine. No telemetry and no required cloud control plane. |
| Electron / Node multi-agent desktop apps | Written in Rust with `ratatui`. One small terminal binary, no bundled browser or JavaScript runtime. |
| Single-agent CLI wrappers | One workspace with Team Chat, per-bot direct chats, workspace threads, parallel bot turns, artifacts, and inline approvals. |
| Scripts that run coding CLIs with permissions skipped | Warden runs each agent fail-closed inside an allowlist sandbox. Filesystem and secret isolation stay strict. Files like `.ssh`, `.gnupg`, `.aws`, and `.env` are blocked or masked. |
| Separate chat, image, and media tools | Built-in Studio commands share prompts, reference images, aspect ratios, artifacts, and approval rules with the rest of the workspace. |
| Tools that ignore small-memory machines | Worker pool state tracking, idle reclaim hooks, Warden memory/time limits, and local-model support target 8 GB laptops. |

Quel is built for developers, researchers, and solo creators who want several agents on one machine without giving up control of their files or API keys.

## Current implementation

### Terminal workspace

- **Team Chat and direct bot chats** with workspace threads: `/thread new`, `/thread list`, `/thread switch`, `/thread rename`.
- **Parallel bot turns** in one thread using `@bot` mentions. Each turn streams independently and can be cancelled with `Esc` or `Ctrl+C`.
- **Streaming activity header** with live phase status. Press `t` to expand or collapse thinking and tool details.
- **Inline approval cards** with diff previews and shell commands. Use `↑`/`↓` + `Enter`, `1`/`2`/`3`, or `Esc` to resolve.
- **Permission modes:** Plan, Manual, Auto-Accept Edits, and Full Access. `Shift+Tab` cycles modes. `y`, `n`, and `d` approve, reject, or open the diff when an approval is ready.
- **Readable Markdown output:** width-capped wrapping, hanging indents for bullets and numbered lists, white bold headings, cool inline code chips, `*italic*`, and wrapped code blocks.
- **Ask-question cards**, inline Warden egress-block cards, and per-thread image artifacts.
- **Model and provider controls:** `@model`, `@provider`, `@effort`, and masked API-key prompts with OS keychain storage.
- **Slash commands:** `/help` shows the live command list. Main commands include `/create-bot`, `/spawn`, `/delete-bot`, `/clear`, `/reset`, `/chat`, `/thread`, `/team`, `/approve`, `/pty`, `/providers`, `/settings`, `/sandbox`, `/image`, `/raw-img`, `/imagegen`, `/videogen`, `/videocreator`, `/dev-studio`, `/lab`, `/skills`, `/create-skill`, `/workflows`, `/schedule`, `/connect`, `/lessons`, `/board`, `/vault`, `/plugins`, `/market-yourself`, and `/home`.

Some secondary screens are early versions of planned modules. See [Roadmap](#under-development-and-roadmap).

### Agents, runtimes, and storage

- **Bot roles:** Coding Builder, Reviewer, Research/REA, Growth Bot, and Custom.
- **Bot creation wizard** via `/create-bot` with role, avatar, runtime, permissions, and worktree settings.
- **Local CLI runtime adapters:** Claude Code, Codex, Gemini, Kiro, OpenCode, Ollama, and related local/ACP runtimes. Models can be synced from local config or provider APIs.
- **Per-bot Warden policy:** Coding bots can edit inside their worktree only when enabled. Reviewer and Plan modes stay read-only. Research and Growth roles get narrow write paths.
- **SQLite WAL store:** `$XDG_DATA_HOME/quel/quel.db` (usually `~/.local/share/quel/quel.db`). The folder is created with mode `0700` and the database with mode `0600`.
- **Scheduling helpers:** generate `systemd --user` units for scheduled bots and run jobs with `quel --run-job <id>`.
- **Compute helpers:** `quel box cloud-init` prints an Oracle/VPS cloud-init helper. Colab GPU burst probe and bootstrap helpers are included.
- **Skills and MCP catalog:** local skill scanning, skill creation with SHA-256 lockfile verification, and a shared MCP catalog with progressive-disclosure tools.

### Warden sandbox

Quel refuses to launch CLI agent turns without Warden unless the user explicitly opts out with `--allow-unsandboxed` or `QUEL_ALLOW_UNSANDBOXED=1`.

- **Fail-closed by default:** missing or unready Warden blocks agent launch.
- **Allowlist filesystem policy:** mounts and write paths are canonicalized and sanitized. Parent traversal, sensitive filenames, and symlinks to secret targets are rejected.
- **Worktree secret scan:** sensitive files such as `.env`, private keys, and credential files block launch. Existing secret files are masked from the sandbox.
- **Strict secret boundary:** `~/.ssh`, `~/.gnupg`, `~/.aws`, browser data, and other host secret paths are never mounted.
- **Network modes:** `Dev` is the default and allows standard package registries, VCS, and common LLM/media HTTPS hosts while keeping filesystem isolation strict. `Strict` is opt-in with `/sandbox strict` and allows only the active runtime's hosts plus saved workspace overrides.
- **Workspace egress controls:** `/sandbox hosts` lists saved hosts. `/sandbox clear` removes them.
- **Limits:** default per-turn timeout is 3600 seconds; per-policy memory limits default to 2048 MB (3072 MB for video-enabled bots).
- **No stealth bypass:** unsandboxed mode shows a clear warning in the UI.

### Local and cloud providers

- **CLI agents:** local CLI tools through their own authentication, scoped by Warden.
- **Local models:** Ollama and other local endpoints, including Tier-1 HTTP support.
- **Cloud LLM keys:** stored in the OS keychain through `KeychainSecretStore`, with a RAM-only fallback session store when keychain access is unavailable. Keys are entered through masked prompts and never written to logs.
- **Image generation providers (pluggable BYOK adapters, no silent fallbacks):** keys are read from the environment or the OS keychain (aliases below). A missing key fails with the exact variable name and keychain alias. `.env.example` at the repo root lists every variable.
  - **Local SVG** (`local_svg`): offline `resvg` raster, `$0`, no key. Also renders raw SVG prompts and exact vector templates.
  - **Cloudflare Workers AI** (`cloudflare_workers_ai`, alias `cloudflare_flux`): `CLOUDFLARE_ACCOUNT_ID` + `CLOUDFLARE_API_TOKEN` (keychain `cloudflare_account_id`, `cloudflare_api_token`).
  - **Hugging Face Inference** (`huggingface_inference`, alias `huggingface_flux`): `HUGGINGFACE_API_TOKEN` or `HF_TOKEN` (keychain `hf_token`); model override `QUEL_HF_IMAGE_MODEL`.
  - **Gemini Nano Banana 3** (`gemini_nano_banana_3`, model `gemini-nano-banana-3`): `GEMINI_API_KEY` or `GOOGLE_API_KEY` (keychain `gemini_api_key`).
  - **OpenAI GPT Image** (`openai_gpt_image`, model `gpt-image-2.6`): `OPENAI_API_KEY` (keychain `openai_api_key`).
  - **Optional BYOK slots:** fal.ai (`fal_ai`: `FAL_API_KEY`, `QUEL_FAL_IMAGE_MODEL`), OpenRouter (`openrouter_image`: `OPENROUTER_API_KEY`, `QUEL_OPENROUTER_IMAGE_MODEL`).
  - **Manual Shots** (`manual_shots`, `$0`): copies the directed prompt to the clipboard, writes a pack note, and auto-imports images dropped into `.quel/media_inbox/` or clips dropped into `shots/`. Optional `QUEL_WEB_PACK_URL` opens a web tool after the copy (no browser auto-paste, no scraping).
  - **Video narration TTS (BYOK, optional):** `OPENAI_API_KEY` or `ELEVENLABS_API_KEY`; `tts.provider=local_wav` needs no key.
  - **Video engine:** `quel video render <storyboard.json> --mode marketing|technical|presenter` builds `product_context.json`, routes each scene to a product-grounded `visual_type` (`captured_video_zoom`, `captured_ui_zoom`, `live_tui_mockup`, `product_diagram`, `metric_chart`, max 1–2 style-locked `editorial_art`), runs a Playwright pre-encode QA linter (zero text overlap, zero contain gaps/pillarboxing, >=70% grounded scenes), and encodes 1080p MP4 with phrase-aware word-synced captions. `quel video capture <plan.json> [--approve] [--manual-guided]` records real app footage through approval-gated Web (Playwright), Terminal (controlled PTY), or Desktop (window-scoped Hyprland/Wayland first) drivers with a Ctrl+C/Esc kill switch. In the TUI, `/videogen:<marketing|technical|presenter> <prompt|storyboard.json>` builds a grounded storyboard from a prompt (or uses your storyboard file) and renders into `.quel/media/videos`; `/capture <plan.json>` opens the exact plan in Dev Studio for `y`/`m`/`n` approval.
- **Reference-image editing:** composer image attachments are forwarded as reference images when the provider supports multimodal input. Prompts can reuse recent thread image artifacts. Gemini Nano Banana receives `inlineData` reference parts, and Cloudflare FLUX.2 sends multipart reference images.
- **Aspect ratios:** `16:9`, `9:16`, and `1:1` are resolved from prompt intent. Thumbnail prompts default to `16:9`; vertical and square prompts override it.
- **Prompt director:** `/image` writes directed prompts with style archetypes (`auto`, `technical`, `informative`, `diagram`, `editorial`, `ui-mockup`, `photo`, and thumbnail detection). `/raw-img` bypasses the director.

### Custom providers and agents

Define extra API providers in `~/.config/quel/providers.toml` (override the path with `QUEL_PROVIDERS_TOML`) and custom agent CLIs in `~/.config/quel/agents.toml` (override with `QUEL_AGENTS_TOML`). Both files accept repeated TOML tables; invalid entries are skipped with a warning instead of crashing Quel. API key values are never stored in these files: providers read the key from `api_key_env`, or from the OS keychain alias `custom_provider:<id>`.

`providers.toml` schema: `id` (required, letters/digits/`.`/`_`/`-`), `name` (optional), `api_format` (required: `openai_compat`, `anthropic`, or `gemini`), `base_url` (required `http://` or `https://`), `api_key_env` (optional env var name), `default_model` (optional), `models` (optional static model list), and `models_endpoint` (optional URL, defaults to `{base_url}/models`).

<!-- docs:providers.toml -->
```toml
[[provider]]
id = "groq"
name = "Groq"
api_format = "openai_compat"
base_url = "https://api.groq.com/openai/v1"
api_key_env = "GROQ_API_KEY"
default_model = "llama-3.3-70b-versatile"
models = ["llama-3.3-70b-versatile", "qwen-qwq-32b"]

[[provider]]
id = "lmstudio"
name = "LM Studio"
api_format = "openai_compat"
base_url = "http://127.0.0.1:1234/v1"
models = ["local-model-1", "local-model-2"]

[[provider]]
id = "anthropic-direct"
name = "Anthropic direct"
api_format = "anthropic"
base_url = "https://api.anthropic.com/v1"
api_key_env = "ANTHROPIC_API_KEY"
default_model = "claude-sonnet-4-6"
models = ["claude-sonnet-4-6"]
```

`agents.toml` schema: `id` (required), `name` (optional), `binary` (required path or name on `PATH`), `args` (optional; defaults to `["{{prompt}}"]`), `resume_args` (optional; used when resuming a session), `models_cmd` (optional argv for live model sync), `output_mode` (optional: `text`, `ndjson`, or `acp`; defaults to `text`), `allow_hosts` (optional host/wildcard list added to the Warden allowlist), and `config_dirs` (optional list of paths such as `~/.aider`, mounted read/write inside Warden). Placeholders `{{prompt}}`, `{{model}}`, `{{cwd}}`, and `{{session_id}}` are replaced literally inside each argv element; no shell is used. Custom agents receive no extra environment variables, and Warden still blocks `~/.ssh`, `~/.gnupg`, `~/.aws`, and `.env` files.

<!-- docs:agents.toml -->
```toml
[[agent]]
id = "aider"
name = "Aider"
binary = "aider"
args = ["--message", "{{prompt}}", "--model", "{{model}}", "--cwd", "{{cwd}}"]
resume_args = ["--resume", "{{session_id}}", "--message", "{{prompt}}"]
models_cmd = ["aider", "--list-models"]
output_mode = "ndjson"
allow_hosts = ["api.openai.com", "*.openrouter.ai"]
config_dirs = ["~/.aider", "~/.config/aider"]
```

### Benchmarks

Current TUI measurements are recorded in [docs/BENCHMARK_REPORT.md](docs/BENCHMARK_REPORT.md), measured on Linux x86_64 with a stripped release binary (`6.17 MiB`):

| Metric | Measured |
|---|---:|
| Cold startup (`--render-check`, 20 runs median) | **6.45 ms** |
| Idle memory (`smaps_rollup` PSS) | **3.76 MiB** (6.23 MiB RSS) |
| Idle CPU | **0.0%** |
| Omarchy JSON status (`quel status --json`) | Valid JSON output |

### Grant-reviewer verification (no paid API keys)

One copy-pasteable path on Linux. Demo mode needs no keys. Benchmarks need only a local release build. Warden safety checks need the MIT [Warden](https://github.com/Prof-bilal/Warden) binary on `PATH` plus Bubblewrap / cgroup v2 (standard on modern Linux).

```bash
# 0) deps (Debian/Ubuntu)
sudo apt-get update && sudo apt-get install -y libdbus-1-dev pkg-config bubblewrap ffmpeg curl
# optional: install Warden from GitHub Releases (linux-amd64 example)
mkdir -p "$HOME/.local/bin"
curl -fsSL -o "$HOME/.local/bin/warden" \
  "https://github.com/Prof-bilal/Warden/releases/download/v0.2.0-beta.13/warden-linux-amd64"
chmod +x "$HOME/.local/bin/warden"
export PATH="$HOME/.local/bin:$PATH"
warden doctor

# 1) demo TUI (no API keys)
cargo run -p quel-tui -- --demo

# 2) reproducible TUI memory/startup benchmarks
cargo build --release --workspace
python3 scripts/benchmark-tui.py --binary target/release/quel --runs 20 --idle-secs 10.0 --output docs/BENCHMARK_REPORT.md

# 3) tests + Warden safety canaries (T1–T5)
bash scripts/verify.sh
```

Earlier `omarchy_botd` proof-of-concept daemon measurements are in [bench/BENCHMARK_REPORT.md](bench/BENCHMARK_REPORT.md). They are not full-TUI measurements.

## Under development and roadmap

Quel is a working early implementation, not a finished product. The following areas are planned or partial. Treat the linked design documents as design goals, not shipped features.

| Area | Status | Design notes |
|---|---|---|
| Org kernel, Kanban tickets, role packs | Early UI / planned | [docs/QUEL_V2_DIFFERENTIATION_BLUEPRINT.md](docs/QUEL_V2_DIFFERENTIATION_BLUEPRINT.md) |
| AgentTube `.qlesson` compilation and replay | Starter library and UI entry exist; compiler/replay workflow is still developing | [docs/QUEL_V2_DIFFERENTIATION_BLUEPRINT.md](docs/QUEL_V2_DIFFERENTIATION_BLUEPRINT.md) |
| Experimental Lab A/B scoreboard | Early screen and model-check helpers; full arena workflow is planned | [docs/QUEL_V4_QUALITY_AND_SECURITY_LABS.md](docs/QUEL_V4_QUALITY_AND_SECURITY_LABS.md) |
| REA reverse-engineering tab | `quel-rea` crate and Lab entry exist; guided app/web workflows are planned | [docs/REA_STUDIO_PLAN.md](docs/REA_STUDIO_PLAN.md) |
| Proactive Taste Graph and Morning Brief | Planned | [docs/QUEL_V3_MOAT_AND_ARCHITECTURE.md](docs/QUEL_V3_MOAT_AND_ARCHITECTURE.md) |
| Dual-mode low-memory native UI | Planned; current UI is the `ratatui` terminal app | [docs/QUEL_V3_MOAT_AND_ARCHITECTURE.md](docs/QUEL_V3_MOAT_AND_ARCHITECTURE.md) |
| Full social publishing integrations | Planned / partial | [docs/CREATOR_AND_SOCIAL_HUB.md](docs/CREATOR_AND_SOCIAL_HUB.md) |

## Architecture

| Crate | Role |
|---|---|
| `quel-tui` | `ratatui` terminal UI and the `quel` binary |
| `quel-core` | Bots, orchestrator, runtimes, Warden policy, SQLite store, auth, Studio, skills, scheduling |
| `quel-mux` | PTY/process multiplexing, ring buffers, ACP support, worker pool and memory governor |
| `quel-rea` | Reverse-engineering and analysis tooling |

Related repositories:

- [quel-web](https://github.com/Prof-bilal/quel-web): Next.js landing site for Quel.
- [quel-studio](https://github.com/Prof-bilal/quel-studio): on-demand media, video, and marketing studio companion.

## Requirements

- Linux is the primary target. Warden uses Linux sandboxing and the UI targets a modern terminal.
- Rust stable toolchain with Rust 2024 edition support.
- `pkg-config` and `libdbus-1-dev` on Debian/Ubuntu for keyring/D-Bus support. `ffmpeg` and `bubblewrap` are needed for media tests and the Warden safety suite:
  ```bash
  sudo apt-get update && sudo apt-get install -y libdbus-1-dev pkg-config ffmpeg bubblewrap curl
  ```
- A [Warden](https://github.com/Prof-bilal/Warden) binary on `PATH` for live agent turns and safety checks. Check readiness with `warden doctor`.

## Quickstart

```bash
git clone https://github.com/Prof-bilal/quel && cd quel
cargo run -p quel-tui -- --demo    # demo mode, no keys needed
cargo run -p quel-tui              # live mode with local SQLite state
```

Other CLI entry points from the current binary:

```bash
cargo run -p quel-tui -- --render-check          # headless render smoke check
cargo run -p quel-tui -- status --json           # Omarchy/Waybar status JSON
cargo run -p quel-tui -- box cloud-init          # Oracle/VPS cloud-init helper
cargo run -p quel-tui -- --run-job <job-id>      # one-shot scheduled job runner
```

`--allow-unsandboxed` and `QUEL_ALLOW_UNSANDBOXED=1` exist only as explicit escape hatches when Warden is unavailable. Do not use them for normal work.

### Useful controls

| Key / command | Action |
|---|---|
| `?` | Open help with keyboard shortcuts and slash commands |
| `/` | Open the slash-command palette |
| `@` | Pick a bot, model, provider, or effort |
| `$` | Attach a skill |
| `t` | Expand or collapse thinking and tool details |
| `Shift+Tab` | Cycle permission modes |
| `y` / `n` / `d` | Approve, reject, or view a diff |
| `Esc` | Cancel the active turn or close a popup |
| `Ctrl+B` | Toggle the sidebar |
| `Ctrl+P` | Toggle the split PTY pane |
| `Ctrl+I` | Attach a saved image |
| `G` / `End` | Follow the chat from the bottom |
| `F2` | Select and copy text from the main pane |

## Development and docs

- [CONTRIBUTING.md](CONTRIBUTING.md): local setup, project layout, checks, and pull request rules.
- [SECURITY.md](SECURITY.md): vulnerability reporting and the Warden/secret security model.
- [docs/](docs/): design notes, research, benchmarks, and historical plans. Some documents describe future work.

## License

| Component | License | What it covers |
|---|---|---|
| **Quel** (this repository: TUI, core runtime, orchestration, tests) | **AGPL-3.0-only** | See [LICENSE](LICENSE) |
| **[Warden](https://github.com/Prof-bilal/Warden)** (sandbox companion) | **MIT** | Separate repository; deny-by-default agent sandbox |

**Open-source guarantee for funders:** all core runtime, TUI, sandboxing integration, and testing features in this repository are fully open source. There is no paywalled core functionality.

**Optional commercial license:** available only as an enterprise exception for organizations that cannot comply with AGPL-3.0 (for example, some proprietary product distributions). It does not replace or shrink the AGPL open-source edition, and it does not unlock otherwise closed core features.
