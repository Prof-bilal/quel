# Local Hardware, Tooling & `@codebuff/sdk` Readiness Spike

**Date:** 2026-12-11  
**Scope:** Read-only local hardware/tooling audit + web verification of `@codebuff/sdk` for `omarchy_bot` Phase 1B (`freebuff`), Phase 3 (Wayland PC Control), and Phase 4 (Video Studio).

---

## 1. Hardware Profile & Live VAAPI Verification

| Subsystem | Measured Value | Phase 3–4 Implication |
| --- | --- | --- |
| **CPU** | AMD Ryzen 5 7430U with Radeon Graphics (6C / 12T) | Plenty of threads for CPU `whisper-cpp` (`-t 6..8`), `typst`, and `auto-editor`. |
| **Memory** | `7500380 kB` (~7.15 GiB usable RAM; 8 GB physical minus iGPU carve-out) + `7504876 kB` (~7.15 GiB swap); `~2.54 GiB` available at probe time | **Tight RAM budget.** Keep Whisper models small (`ggml-base.en-q5_0` or `ggml-small.en-q5_0`, never `large-v3`), cap concurrent `melt`/`ffmpeg`/agent workers, and avoid heavy Electron/browser tabs during renders. |
| **GPU / VCN** | `03:00.0 VGA` — AMD/ATI **Barcelo** `[1002:15e7]` (rev c2, Vega iGPU / VCN 2.x) | Hardware H.264 & HEVC encode supported; **no hardware AV1 encode** (VCN 2.x predates AV1 encode). |
| **DRM Nodes** | `/dev/dri/card1` (`crw-rw----+`), `/dev/dri/renderD128` (`crw-rw-rw-`) | `renderD128` is directly accessible for VAAPI without root. |
| **VAAPI Drivers** | `libva 2.24.1-1`, `mesa 1:26.3.1-3`, `vulkan-radeon 1:26.3.1-3` | Already installed; `vainfo` (`libva-utils`) is not yet installed. |

### Live FFmpeg VAAPI Hardware Encode Smoke Test (`/dev/dri/renderD128`, 1280×720@30fps, 1s `testsrc` → `/dev/null`)

`ffmpeg -encoders | grep vaapi` lists 7 VAAPI encoders (`av1_vaapi`, `h264_vaapi`, `hevc_vaapi`, `mjpeg_vaapi`, `mpeg2_vaapi`, `vp8_vaapi`, `vp9_vaapi`), but actual hardware capability on Barcelo is:

- **`h264_vaapi`**: **PASS** — use as the default Video Studio hardware encoder.
- **`hevc_vaapi`**: **PASS** — viable alternative for smaller archival renders.
- **`av1_vaapi`**: **FAIL** (`No usable encoding profile found`) — expected on Barcelo VCN 2.x. Do **not** configure `av1_vaapi` in Phase 4 pipelines.

---

## 2. Installed Binaries & Tooling Matrix

### Requested Tools

| Binary | Status | Path / Version | Phase | Arch / Omarchy Package |
| --- | --- | --- | --- | --- |
| `gpu-screen-recorder` | **Installed** | `/usr/bin/gpu-screen-recorder` (`6.1.7`) | Phase 4 | `gpu-screen-recorder` (installed) |
| `ffmpeg` | **Installed** | `/usr/bin/ffmpeg` (`n9.1`, VAAPI enabled) | Phase 4 | `ffmpeg` (installed) |
| `melt` (MLT) | **Installed** | `/usr/bin/melt` (`7.42.0`) | Phase 4 | `mlt` (installed) |
| `quickshell` / `qs` | **Installed** | `/usr/bin/quickshell`, `/usr/bin/qs` (`0.3.2`, Omarchy build) | Phase 3/4 UI | `quickshell` (installed) |
| `hyprctl` | **Installed** | `/usr/bin/hyprctl` (`hyprland 0.57.2-2`; socket blocked inside sandbox as expected) | Phase 3 | `hyprland` (installed) |
| `wtype` | **Installed** | `/usr/bin/wtype` (`0.4-2`) | Phase 3 | `wtype` (installed) |
| `grim` | **Installed** | `/usr/bin/grim` (`1.5.0-2`) | Phase 3 | `grim` (installed) |
| `foot` | **Installed** | `/usr/bin/foot` (`1.28.0`) | Phase 1B/3 | `foot` (installed) |
| `bwrap` | **Installed** | `/usr/bin/bwrap` (`bubblewrap 0.13.1`) | Core / Sandbox | `bubblewrap` (installed) |
| `sqlite3` | **Installed** | `/usr/bin/sqlite3` (`3.54.1`) | Core / State | `sqlite` (installed) |
| `freebuff` | **Installed** | `~/.config/nvm/versions/node/v24.22.1/bin/freebuff` | Phase 1B | npm global (`freebuff`) |
| `vainfo` | **Missing** | — | Phase 4 (diag) | **`extra/libva-utils`** (`2.24.0-1`) |
| `typst` | **Missing** | — | Phase 4 (overlays/docs) | **`extra/typst`** (`1:0.15.1-3`) |
| `whisper-cli` / `whisper` | **Missing** | — | Phase 4 (captions/STT) | **`extra/whisper-cpp`** (`1.9.5-2`) |
| `ydotool` | **Missing** | — | Phase 3 (fallback input) | **`extra/ydotool`** (`1.0.4-3`) |
| `trash-put` / `trash` | **Missing** | — | Core (safe delete) | **`extra/trash-cli`** (`0.24.5.26-3`) |
| `wlrctl` | **Missing** | — | Phase 3 (pointer/window) | **AUR: `wlrctl`** |
| `auto-editor` | **Missing** | — | Phase 4 (silence cut) | **AUR: `auto-editor-bin`** (precompiled Nim binary; avoids Nim build deps) |

### Relevant Pre-Installed Supporting Tools

- **Wayland helpers:** `slurp 1.5.0-2`, `wl-clipboard 1:2.3.0-1` (already installed).
- **Package/Runtime managers:** `yay` (`/usr/bin/yay`), `uv` (`~/.local/bin/uv`), `bun` (`~/.bun/bin/bun`), `node` (`v24.22.1`), `python3` (`/usr/bin/python3`). (`paru` and `pipx` are not installed.)

---

## 3. `@codebuff/sdk` vs. PTY Driving of `freebuff` (Phase 1B)

### Findings

1. **Does `@codebuff/sdk` exist?**  
   **Yes.** `@codebuff/sdk` is an official npm package from CodebuffAI exposing `CodebuffClient` (`client.run({ agent, prompt, handleEvent })`) for programmatic TypeScript execution with structured event streaming (assistant messages, tool calls, telemetry).
2. **Is `@codebuff/sdk` free/ad-supported like `freebuff`, or paid/API-key gated?**  
   **Paid / API-key gated (or BYOK/OpenRouter).** `CodebuffClient` requires either an explicit `apiKey` constructor option or `CODEBUFF_API_KEY` in the environment (backed by Codebuff paid plans starting ~$100/mo or pay-as-you-go credits at ~$0.01/credit, or BYOK provider keys). **Freebuff**, by contrast, is the ad-supported free surface (no subscription, no credit card, no API key) funded by in-interface ads. Programmatic/headless access to free ad-supported accounts via the SDK is restricted/gated rather than a drop-in free API.
3. **Does `freebuff` CLI have a native headless/print mode?**  
   **No.** `freebuff --help` only exposes:
   - `freebuff [login]`
   - `-v, --version`, `--continue [conversation-id]`, `--cwd`, `-h, --help`  
   It intentionally omits `--headless` / `--print` / inline prompt flags (tracked upstream in community requests like Issue #947). Piping stdin without a TTY hangs waiting for an interactive TUI.
4. **Local Sandbox Caveat Discovered During Probe:**  
   Running `freebuff --version` inside the read-only sandbox failed with:  
   `ENOENT: no such file or directory, mkdir '/home/abullah/.config/manicode'`  
   `freebuff` checks/self-updates its binary and stores device-OAuth credentials under `~/.config/manicode`. When wrapping `freebuff` inside `bwrap` for `omarchy_bot`, **`~/.config/manicode` must be explicitly bind-mounted** (read-write if self-update/token refresh is needed, or read-only once pre-authenticated if update checks can be disabled/tolerated).

### Recommendation for Phase 1B

- **Keep PTY driving of `freebuff`** (e.g., via `foot` or a Node/Python PTY wrapper) as the **primary zero-cost Phase 1B path** — `@codebuff/sdk` **cannot replace** PTY driving if the goal is staying on the free, ad-supported tier.
- **Use `@codebuff/sdk` only as an optional paid/BYOK upgrade adapter** behind the same internal `omarchy_bot` worker interface (if/when structured JSON event streaming or higher reliability justifies paying for `CODEBUFF_API_KEY` or OpenRouter credits).
- Note that `freebuff --continue [conversation-id]` and `--cwd` *are* supported natively and can be leveraged by the PTY driver for session resumption and workspace scoping.

---

## 4. Exact Arch / Omarchy Install Commands (Zero Phase 3–4 Surprises)

All 5 official missing packages come straight from Arch `extra`; only 2 tools require AUR (`yay`):

```bash
# 1. Official Arch extra packages (Phase 3, Phase 4, and safe-delete)
sudo pacman -S --needed libva-utils typst whisper-cpp ydotool trash-cli

# 2. AUR packages (Phase 3 Wayland pointer/window control + Phase 4 silence cutting)
yay -S --needed wlrctl auto-editor-bin
```

### Post-Install Operational Checklist (Before Phase 3 & 4 Coding)

1. **`ydotool` daemon (Phase 3):** If `ydotool` is used as a fallback when `wlrctl`/`wtype` cannot reach a surface (e.g., XWayland or raw pointer), enable its user/system daemon (`ydotoold`) and verify `/dev/uinput` permissions. Prefer `hyprctl dispatch` + `wlrctl` + `wtype` first since they require no `/dev/uinput` privileges.
2. **Whisper model download (Phase 4):** `extra/whisper-cpp` installs the binary (`whisper-cli`), not the model weights. Pre-fetch a quantized English model suited for 7.15 GiB RAM (e.g., `ggml-base.en-q5_0.bin` ~57 MB or `ggml-small.en-q5_0.bin` ~181 MB) into a known cache directory.
3. **VAAPI profile lock (Phase 4):** Hardcode `h264_vaapi` (with `hevc_vaapi` optional) and `-vaapi_device /dev/dri/renderD128` in Video Studio presets; explicitly disallow `av1_vaapi` on this Barcelo host.
4. **`bwrap` + `freebuff` (Phase 1B):** Ensure the `bwrap` profile binds `~/.config/manicode` (plus the nvm Node `v24.22.1` path) when launching `freebuff`.
