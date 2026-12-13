# Quel desktop preview

Phase 1 brings the web demo onto the desktop. The desktop UI runs offline. Plugin approval can open a local page in your browser. Chat replies, activity, provider usage and plugin connections are simulated. No external commands are executed by the agents.

## UI screenshots

| Team chat | Agent bar |
|---|---|
| <img src="screenshots/team-chat.png" alt="Quel team chat" width="320"> | <img src="screenshots/agent-bar.png" alt="Quel agent bar" width="320"> |

| Plugins | Skills |
|---|---|
| <img src="screenshots/plugins.png" alt="Quel plugins screen" width="320"> | <img src="screenshots/skills.png" alt="Quel skills screen" width="320"> |

| Providers and quota | Social Hub |
|---|---|
| <img src="screenshots/providers-and-quota.png" alt="Quel providers and quota screen" width="320"> | <img src="screenshots/social-hub.png" alt="Quel Social Hub" width="440"> |

| Org Board | Channels |
|---|---|
| <img src="screenshots/org-board.png" alt="Quel Org Board" width="440"> | <img src="screenshots/channels.png" alt="Quel channels screen" width="440"> |

| Mind & Taste | Settings |
|---|---|
| <img src="screenshots/mind-and-taste.png" alt="Quel Mind and Taste screen" width="440"> | <img src="screenshots/settings.png" alt="Quel settings screen" width="440"> |

| About | Desktop overlay |
|---|---|
| <img src="screenshots/about.png" alt="Quel About screen" width="320"> | <img src="screenshots/desktop-overlay.png" alt="Quel desktop mascot overlay" width="220"> |

## Build and install on Omarchy

Use stable Rust with a C linker and the system Wayland, EGL/OpenGL and xkbcommon libraries. From this directory run

```sh
cargo build --locked --release
./scripts/install.sh
quel-ui
```

The installer points ~/.local/bin/quel-ui at target/release/quel-ui. Keep the build in place. Rebuild after moving the checkout. The launcher requires ~/.local/bin in the desktop session PATH. No autostart or Hyprland configuration changes are made.

Run `quel-ui --windowed` for the eframe window instead. Quit the overlay before opening that window to avoid concurrent saves. The native implementation targets Wayland compositors supporting wlr-layer-shell. X11, Windows and macOS use the windowed path and have not been validated here.

## Try it

- Open Plugins and choose Connect on GitHub or Calendar. Generate a demo code, copy it, then open the approval page. Enter the code and approve within five minutes. Keep Plugins open until approval. Cancel or leave the panel to stop the local session. The page listens only on 127.0.0.1. Local files uses a sample folder confirmation. These previews save only the connection status and never request provider credentials.

- Select the robot icon, then **New agent**. Use Profile for the name, role, model, skill and instructions. Appearance has visual presets, colors and individual parts. Drag the preview to rotate in Alive mode. Changes carry across tabs until you save or cancel.
- Open Skills and select Create skill. Enter a unique name and optionally add a description and instructions. Choose the saved skill on an agent card to assign it. The demo shows the skill description in replies. Instructions are saved locally for future use.
- Hover a desktop mascot or its name to show Chat, Knowledge graph, Skills, Provider and Model. Move outside the ring to dismiss it. Chat opens a small task bar beside the mascot. Press Enter to send a simulated task and Escape to close the bar. Skills and Model apply to that agent. Provider opens workspace defaults and simulated quota. The graph shows the agent’s role, skill, model and direct message count.
- Click a mascot to chat. Drag it to reposition it, or right-click to edit. Hide and restore individuals from the Agent bar. Custom agents can be removed from their editor.
- Click the model name at the bottom of Team Chat or a direct chat. Choose a provider on the left, search its sample models, set effort, and select a model. Team Chat saves its own choice. Direct chat changes the agent’s model. Task activity records the simulated settings. The picker does not connect to providers.
- In Team Chat, direct chat, or the small mascot bar, type @ and choose an agent with a click or the arrow keys and Tab or Enter. The draft shows each mentioned mascot. Explicit mentions direct the task to those agents in all three views. Without mentions, direct and small chats use the selected agent. The status list shows who is working, waiting, done or in error. Try @Scout /error to simulate a failure. Enter sends and Shift+Enter inserts a newline. Unaddressed team messages go to everyone. Try a Friday launch question, or send /error to simulate a failed request.
- Toggle a panel by clicking its icon again. Escape closes the editor or panel when Quel has keyboard focus. Settings controls motion, visibility, reset and quit. Launch Quel again to reveal a hidden overlay.
- Use `./scripts/uninstall.sh` after quitting to remove matching launcher files. Saved data is retained.

## Implementation

The native host in src/wayland.rs uses a single transparent EGL layer with input regions around the controls and each mascot. It reserves no space. The compositor selects one output. Positions are relative to its available area. The layer covers the output, so animated frames still incur full-surface GPU work. A compositor blur rule is not required. The desktop panel uses translucent fills.

The GL 3.3 shader intersects rays with procedural 3D parts, using a shared renderer for the preview, roster and desktop. Rail masks are derived from the web demo SVG paths. Inter and the JetBrains Mono Latin subset are distributed with their licenses in assets.

The state module owns identities, settings, conversations and the mock reply interface. A future queld adapter will need asynchronous IPC and streaming events. Local state uses a single atomically replaced file at `$XDG_DATA_HOME/quel/ui-v1.json` (default `~/.local/share/quel/ui-v1.json`) with up to 200 messages per thread. This preview stores plain text. Do not enter secrets. Invalid data is renamed with an invalid-PID suffix on recovery.

## Verification

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
python3 scripts/benchmark.py
```

Quit Quel first. The optional Python measurement harness runs the release binary in an isolated in-memory demo for 40 seconds. It writes benchmarks/PHASE_1.md from Linux procfs. The app itself does not require Python. PSS includes a proportional share of mapped graphics libraries and varies with other active processes. The startup timing stops at first UI evaluation, before presentation.

## Later phases

2. Expand the preview panels into provider setup, plugins, skill authoring, terminal simulation and command search.
3. Add document ingestion, vector indexes and a larger node-based workflow workspace.
4. Add sharing, import, publishing and full settings.
5. Connect queld, approval cards and secure credential handling.
6. Implement native overlays beyond Wayland and verify packaging and performance per platform.
