# Task for Quel: render the 60-second Quel launch video

You are working in the `Prof-bilal/quel` repository. Build and render a 60-second, 1920x1080, 30fps marketing launch video for Quel in `mode: marketing`, modeled after xAI's Grok Bot general-release film: crisp high-contrast editorial framing, rapid 4–8 second scene cadence, macro UI camera zooms, animated cursor interactions, kinetic typography, and zero unrelated stock photos. Do not push or merge.

The repo already has the video engine and capture drivers:

- `quel video capture <plan.json> [--approve] [--manual-guided]` — approval-gated Web (Playwright), Terminal (controlled PTY), and Desktop capture into `shots/` + `shots/manifest.json`.
- `quel video render <storyboard.json> --mode marketing --out <dir> --project . --embed-subs --keep-frames` — builds `product_context.json`, `brand_kit.json`, `timeline.json`, runs Playwright DOM QA, encodes MP4 with FFmpeg.
- Renderer: `crates/quel-core/assets/studio/renderer/quel_renderer.mjs` (layouts: `full_bleed_hero`, `split_feature`, `centered_ui_showcase`, `three_card_bento`, `metric_spotlight`, `kinetic_cta`).
- Voice/TTS: `crates/quel-core/src/video/tts.rs` (currently supports local WAV files, OpenAI, ElevenLabs). Add the local CPU TTS support required below.

## 1. Product grounding and real capture (no generic stock photos)

Ground every visual in `Prof-bilal/quel`: Rust `ratatui` local-first terminal multi-agent studio, early preview `0.1.0`, license AGPL-3.0, designed to run 10+ AI coding, research, and growth agents on an 8 GB Linux laptop inside Warden sandboxing.

Capture real product footage first with `TerminalDriver` / PTY capture running `cargo run -p quel-tui -- --demo` at 1080p. Write a capture plan and record:

1. Team Chat with streaming parallel bot turns.
2. `/thread new` and `/thread switch`.
3. An inline approval card with a real diff preview.
4. The memory/workspace status bar.

Save the clips, keyframe screenshots, and focus bounding boxes to `shots/manifest.json`.

Hard-ban generic AI stock images: no random laptops on desks, no DSLR cameras, no blue sci-fi server hallways, no coffee mugs. At least 80% of runtime must show real captured Quel TUI footage, vector HTML/CSS UI zoom cards, or animated SVG charts. Every media slot must use `width: 100%; height: 100%; object-fit: cover` with subtle Ken Burns or focus-rect zoom, and zero letterboxed square gaps. Do not use `editorial_art` for this video.

## 2. Scene-by-scene storyboard (rotate layouts; never repeat consecutive templates)

Palette: dark-graphite canvas `#0A0B0E`, high-contrast white type, coral accent `#E14B5A`. Add a `split_diagram` layout and a horizontal-bar chart variant to the renderer as needed. Create `storyboard.json` with these exact scenes and timings:

1. **Scene 1 (0–6s, `full_bleed_hero`)**: Clean dark-graphite canvas (`#0A0B0E`). Kinetic headline: "Ten agents. One terminal. Eight gigs of RAM." Subtle coral accent pulse (`#E14B5A`). Do NOT repeat the headline verbatim in the bottom caption bar. Use real captured Quel TUI footage as the background with a strong dark scrim and gentle Ken Burns motion.
2. **Scene 2 (6–15s, `split_diagram`)**: Left: crisp headline "Stop juggling five browser tabs and Electron apps." Right: animated SVG diagram showing five disconnected SaaS tabs plus heavy 2 GB Electron bloat collapsing into one single native Rust binary node.
3. **Scene 3 (15–28s, `centered_ui_showcase`)**: Full-width sleek bezel framing the real captured `quel-tui --demo` clip. Smooth macro camera zoom (`1.0x -> 1.45x`) into Team Chat showing parallel bot replies streaming side by side, with a subtle floating pill callout: "One workspace · Shared SQLite memory · Zero cloud control plane." Use real `focus_rects` from the capture manifest for the zoom target.
4. **Scene 4 (28–39s, `live_tui_mockup` with cursor zoom)**: Close-up animated Quel inline approval card (`[Approve] [Deny]`) with red/green diff lines and a Warden fail-closed badge showing `.env`, `~/.ssh`, and `~/.aws` are locked out. Animated cursor moves over `[Approve]` and clicks with a clean highlight ripple. Use real captured approval-card footage or a vector HTML/CSS mockup grounded in the actual TUI.
5. **Scene 5 (39–51s, `metric_spotlight`)**: Animated SVG horizontal bar chart using verified early preview benchmarks on a 7.2 GiB Linux laptop, explicitly labeled "Early preview results":
   - OpenCode 5-agent PSS: 1,953 MiB → 503 MiB (-74.3%)
   - 10 agents: 3,300 MiB → 609 MiB (-81.5%), zero swap
6. **Scene 6 (51–60s, `kinetic_cta`)**: Clean full-bleed closing card: "Quel. Local-first multi-agent studio." High-contrast white-on-coral button ("Explore Quel") with crisp padding and a clean muted pill directly underneath: "Currently under development · Early preview 0.1.0".

Total duration: 60 seconds. Scenes 4–8s except the 15s showcase at 13s and end card. Layouts must not repeat consecutively. Add staggered entrance animations synced to voiceover so no frame sits frozen.

## 3. Local model voiceover and phrase-aware captions

Generate narration 100% locally on CPU using a local neural TTS model:

- Prefer **Kokoro-82M ONNX** (calm, confident modern founder voice, ~1.03x pacing), or **Piper TTS** (`en_US-lessac-medium` or `en_US-ryan-high`).
- Never call paid cloud TTS APIs.
- Keep RAM under 600 MB during synthesis and free the TTS process before the FFmpeg encode.
- Write narration scripts per scene in the storyboard (about 130–150 spoken words total for 60s; no line that repeats the Scene 1 headline verbatim).

Align word/phrase timestamps locally (TTS phoneme timing or local `whisper.cpp` tiny/base) to drive phrase-aware karaoke captions:

- 4–7 words per chunk, minimum 2 words (zero 1-word orphans).
- Never end a chunk on a dangling article/conjunction/preposition (`a`, `an`, `the`, `or`, `and`, `in`, `to`, `of`).
- Render captions in a clean borderless translucent dark scrim (`rgba(10,11,14,0.72)`) at the bottom safe zone with the active spoken word highlighted.

Add local TTS + alignment to `crates/quel-core/src/video/tts.rs` (or a sibling module) and wire it into the storyboard TTS provider enum. Add tests for caption chunking and local TTS provider selection.

## 4. Verification and output

1. Run `cargo test -p quel-core` and `cargo test -p quel-tui`. All tests must pass.
2. Confirm the removed image provider has zero references left in the codebase or generated assets.
3. Capture the real `quel-tui --demo` footage through the approved TerminalDriver plan into `shots/` with `manifest.json`.
4. Render with:
   `cargo run -p quel-tui -- video render examples/video/quel_launch_60s/storyboard.json --mode marketing --project . --out out --embed-subs --keep-frames`
   or the equivalent debug binary command.
5. Run the Playwright DOM QA linter before encoding: verify zero text overlaps, zero empty SVG fallback cards, zero `object-fit: contain` gaps, and at least 80% real-product runtime.
6. Inspect keyframe PNGs from every scene and fix any visual defects (truncated labels, collisions, clipped windows, flat bars).
7. Export the final file to `out/quel-marketing-60s.mp4` (1920x1080, 30fps, 60 seconds, H.264 video with AAC audio and embedded captions) and verify it with `ffprobe`.

Report the exact files changed, test results, QA report path, keyframe paths, and the final `out/quel-marketing-60s.mp4` path. Do not merge or push.
