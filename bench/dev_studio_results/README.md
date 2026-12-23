# Quel `/dev-studio` Media Pipeline Benchmark — 22 Dec 2026

Honest, reproducible audit of `/dev-studio` image generation, preview and video creation on a 7.2 GiB RAM Linux laptop (12 logical CPUs, 19 GiB swap). No mocked or fabricated outputs. Every run used the real binary and real network/provider paths. Provider calls that failed, rate-limited, or were silently rerouted are marked **FAIL** or **FALLBACK**.

## Run metadata

- Host: `linux/amd64`, 7.2 GiB usable RAM, 12 CPUs, ffmpeg/ffprobe `n9.1` (`/usr/bin`), Node `v26.12.0`, npm/npx `11.20.0`, Warden `v0.2.0-beta.12-25-g651257d` READY (bwrap namespace ready).
- Quel: git HEAD `3ba8720613564ae9cce6af6f8e40344aba115c55` (`3ba8720-dirty`; 82 modified paths already present), crate version `0.1.0`, binary `target/release/quel`. `--version/--help` without a TTY exits with `Error: No such device or address (os error 6)`.
- Model for `/imagegen`, `/videocreator`, `/videogen`: **devin `swe-2-flash-medium`** (devin CLI `3000.17.27`) active through bot `@builder` (`CodingBuilder`, writable worktree, shell-enabled) in an isolated state dir `work/.audit-state` with a symlink for `~/.local/share/devin`. The user’s real `~/.local/share/quel/quel.db` was not modified.
- Workdir / outputs: isolated `work/` with `.quel/media`; curated outputs in `images/`, `videos/`, `logs/`, `scripts/`. Exact prompts are in `prompts.json`.
- Auth check (boolean only, never printed): `cloudflare_api_token` PRESENT (keychain), `cloudflare_account_id` PRESENT (keychain), `agnes_api_key` PRESENT (keychain); `hf_token`, `gemini_api_key`, `fal_api_key`, `replicate_api_token`, `higgsfield_api_key`, `openrouter_api_key` ABSENT (keychain and env); Veo/Kling/Wan/Seedance/GCP env and keychain aliases ABSENT.
- Missing tools: `hyperframes` not installed (`npx --no-install hyperframes --version` → npm missing package `hyperframes@0.10.60`), no Remotion skill, no `vhs`, no `edge-tts`, `kokoro-tts`, `piper`, `gcloud`, `remotion`. FFmpeg and Node are present.

## Provider Readiness Table

| Provider / engine | Status | Auth configured (boolean) | Observed behavior / notes |
|---|---|---|---|
| `LocalBrandSvg` (`local_svg`) | **ZERO-KEY / LIVE** | not required | $0 offline pure-Rust resvg. Works for raw SVG (`/raw-img`) and devin-authored SVG via `/imagegen` (`[[QUEL_RENDER_SVG]]`). Plain prompts go to generic card generator. |
| `CloudflareFluxFree` (`cloudflare_flux`) | **LIVE** (free tier) | token `true`, account `true` (keychain; env unset) | Real `@cf/black-forest-labs/flux-1-schnell` calls succeeded cold/warm (1.7–2.1 s, 1024×1024). Returns **JPEG bytes saved as `.png`**; labels text garbled. |
| `AgnesImage21Flash` (`agnes_21_flash`) | **FAILED** (paid key present) | `agnes_api_key` `true` (keychain) | API returned success path but wrote **0-byte `.png`** and TUI reported “Generated real raster image (0.0 KiB)”. No error surfaced. Estimated ~$0.02 paid; billing unknown. |
| `AgnesImage20Flash` (`agnes_20_flash`) | **FAILED** (paid key present) | same key `true` | Same 0-byte `.png` defect; no error surfaced. Estimated ~$0.02 paid; billing unknown. |
| `HuggingFaceFluxFree` (FLUX.1-schnell) | **DEFERRED (no key configured)** | `hf_token` `false` | Not run; no mock output. |
| `NanoBananaFlash` (`gemini-3.1-flash-image`) | **DEFERRED (no key configured)** | `gemini_api_key` `false` | Not run; no mock output. |
| `NanoBananaLite` (`gemini-3.1-flash-lite-image`) | **DEFERRED (no key configured)** | `gemini_api_key` `false` | Not run; no mock output. |
| `NanoBananaPro` (`gemini-3-pro-image`) | **DEFERRED (no key configured)** | `gemini_api_key` `false` | Not run; no mock output. |
| `FluxKontext` | **DEFERRED (no key configured)** | no FluxKontext/fal key | Not run; no mock output. |
| Video: HyperFrames (`hyperframes`) | **FAILED / MISSING locally** | zero-key, but CLI absent | `npx --no-install hyperframes` fails (missing package). TUI `/videocreator` cannot build/render. |
| Video: Remotion (`remotion`) | **DEFERRED / absent** | not installed | Not bundled; no optional Remotion skill detected. |
| Video: Google Veo (`google_veo`) | **DEFERRED (no key configured)** | absent | Selected in UI works only as a label/cost; `/videogen` does not call Veo and did not show a missing-key error. |
| Video: Kling / Seedance/Wan | **DEFERRED (no key configured)** | absent | Not called by `/videogen`; UI shows label/cost only. |
| Local FFmpeg (`ffmpeg`/`ffprobe`) | **LIVE ($0)** | not required | Used by offline harness for valid MP4 renders. FFmpeg n9.1. |

## Image Benchmark Table


| Concept / run | Audience | Command / archetype | Actual backend / model | Status | Wall time (s) | Peak / post PSS (MiB) | Output (path, format, dimensions, bytes) | Visual defect notes | `/dev-studio` preview | Cost |
|---|---|---|---|---|---|---|---|---|---|---|
| C1 mascot: Art-Director via devin | shared dev + marketing | `/imagegen` + mascot prompt | `local/resvg-svg` ($0 offline); SVG authored by devin | **DONE** | 12.571 (single/cold devin turn) | 198.74 / 175.24 | `images/concept1_localbrandsvg_imagegen_devin_16x9.png` 2560×1440 PNG 43,539 B; SVG 1,557 B (16:9 viewBox 1600×900) | Clean geometric shield badge + bot head, flat vector, no text, no gradients, crisp. Emblem is centered in a 16:9 canvas (brand mark itself is 1:1; cropped for icon tests). | Half-block truecolor preview for PNG; SVG gets text-box preview only (not rasterized) | $0 |
| C1 mascot: raw SVG direct | shared dev + marketing | `/raw-img <derived 1:1 SVG>` | `local/resvg-svg` | **DONE** | 0.912 | 200.01 / 167.89 | `images/concept1_localbrandsvg_raw_svg_1x1.png` 2048×2048 PNG 60,900 B + `.svg` 1,375 B; `images/concept1_mascot_64.png` 64×64 2,097 B; `images/concept1_mascot_1024.png` 1024×1024 34,409 B | Zero raster artifacts and crisp at 64×64 and 1024×1024 on light/dark composites. Minor: outer indigo ring has low contrast on `#0B0F17`; white bot / cyan antenna still legible. Derived 1:1 viewBox `-336 -246 672 672` from devin SVG (same paths/colors). | Half-block for PNG; SVG text box only | $0 |
| C2 dev architecture diagram — cold | dev-technical | `/image --type diagram` | **Cloudflare `cloudflare/flux-1-schnell`** | **DONE** | 1.716 (cold process) | 14.07 / 14.07 | `images/concept2_cloudflare_diagram_cold.png` — actually **JPEG** 1024×1024, 238,905 B (mislabeled `.png`) | 10 glowing bot nodes inside cutaway chamber and blue barrier slab; background is light gray/white despite dark-mode prompt; all labels garbled (“POST AIOTK”, “ACTID CHAMBER”, “BATIO”, “DONOIN”); “~/.ssh” key/egress labels not legible; Warden wall abstract. | **No raster preview** — metadata/text card only (JPEG bytes inside `.png` fail `image::open` path) | $0 free neurons |
| C2 dev architecture diagram — warm | dev-technical | `/image --type diagram` (same prompt) | Cloudflare `cloudflare/flux-1-schnell` | **DONE** | 2.119 (warm process) | 14.11 / 14.11 | `images/concept2_cloudflare_diagram_warm.png` — **JPEG** 1024×1024, 230,366 B | Same defects; different seed, same composition. White/light background; garbled labels; no readable `~/.ssh`. | No raster preview (text card) | $0 free neurons |
| C2 optional UI mockup | dev-technical | `/image --type ui-mockup` (prompt without “typography”) | Cloudflare `cloudflare/flux-1-schnell` | **DONE** | 1.717 | 16.72 / 16.72 | `images/concept2_cloudflare_uimockup.png` — **JPEG** 1024×1024, 436,797 B | Good dark dashboard silhouette, shield badge, green status accents; **all UI text garbled/unreadable** (“Peh I Astellic”, “Smmal Indlinobrs”); ~7 sidebar indicators not 10; background gray rather than charcoal. | No raster preview (text card) | $0 free neurons |
| Probe: trigger-word redirect (`/image --type diagram` with “architecture diagram” words) | dev-technical | `/image --type diagram` (provider set to Cloudflare) | **Silently rerouted to `local/resvg-svg`** | **FALLBACK (unexpected)** | 0.311 | 44.35 / 16.02 | `images/concept2_cloudflare_trigger_redirect_local_svg.png` 2560×1440 PNG 93,521 B | Generic **BENCHMARK card** with fabricated nonsense metrics (“1px vs 60A”, “3B vs 10B”, “no plastic”, “3D”), not a system diagram. No warning that selected provider was overridden. | Half-block truecolor preview | $0 |
| Probe: false-positive trigger (`/image --type ui-mockup` with “typography”) | dev-technical | `/image --type ui-mockup` (provider set to Cloudflare) | **Silently rerouted to `local/resvg-svg`** because `"graph"` matches `"typography"` | **FALLBACK (unexpected)** | 1.917 | 44.24 / 15.88 | `images/concept2_cloudflare_uimockup_auto_redirect_local_svg.png` 2560×1440 PNG 90,101 B | Same nonsense BENCHMARK card; not UI mockup. Silent provider override confirmed. | Half-block truecolor preview | $0 |
| Extra configured paid probe: Agnes 2.1 Flash | marketer-nontechnical | `/raw-img` + hero prompt | `agnes-ai/agnes-image-2.1-flash` | **FAIL (empty output)** | 12.775 | 13.75 / 13.75 | 0-byte `.png` at `work/.quel/media/images/isometric-studio-visual-of-a-tiny-br-ab043e.png` (not copied to deliverables) | TUI reported success “(0.0 KiB)” and saved an empty file; no error, no image. | Text metadata card only (0-byte) | ~$0.02 est. paid |
| Extra configured paid probe: Agnes 2.0 Flash | marketer-nontechnical | `/raw-img` + hero prompt | `agnes-ai/agnes-image-2.0-flash` | **FAIL (empty output)** | 10.566 | 13.89 / 13.89 | 0-byte `.png` at `work/.quel/media/images/isometric-studio-visual-of-a-tiny-br-19bccc.png` | Same empty-payload success bug. | Text metadata card only (0-byte) | ~$0.02 est. paid |

### Image preview finding

`StudioPreviewCache::load_capped` (`crates/quel-tui/src/app/mod.rs:61–81`) hardcodes `Picker::halfblocks()` and accepts only `png/jpg/jpeg`; SVG returns `None` and falls back to a text metadata card. A raw PTY run with `TERM=xterm-kitty TERM_PROGRAM=kitty COLORTERM=truecolor` produced **0 Kitty APC escapes (`\x1b_G`)**, 297 upper-half and 234 lower-half block cells, and 1096 truecolor SGR sequences. Conclusion: `/dev-studio` always uses half-block fallback, never Kitty graphics. Cloudflare JPEG-in-`.png` files and 0-byte Agnes files get text-only preview; real PNG/JPG get half-block preview (with a layout defect where the image overlays the Path line).

## Video Pipeline Table

### Local tool/key probe

- Present: `ffmpeg`/`ffprobe` `/usr/bin` n9.1, `node` v26.12.0, `npm`/`npx` 11.20.0, `warden` READY.
- Missing: `hyperframes` (`npx --no-install` fails: npm canceled due to missing package `hyperframes@0.10.60`), Remotion skill, `vhs`, `edge-tts`, `kokoro-tts`, `piper`, `gcloud`.
- Clip API keys (`Veo`, `Kling`, `Wan`, `Seedance`, `fal`, GCP) all absent in keychain and env.

### TUI `/videocreator` and `/videogen` runs

| Product type | Command / engine | Backend actually used | Status / stall flags | Wall time (s) | Peak / post PSS (MiB) | Output / ffprobe | Tone-fit / accuracy notes |
|---|---|---|---|---|---|---|---|
| non-technical-marketing (15 s, 9:16 Hush) | `/videocreator` + Hush prompt; HyperFrames selected | Devin creative director; **no render backend** (shell skipped; no TTS) | **FAIL / BLOCKED** — no MP4, no files; asked user to approve shell commands | 9.959 | 190.82 / 187.47 | No MP4; no files. | Good tone adaptation: plain-language brief (warm cream/ink/sage/amber palette, calm hero bot in glass cube, simple end card, “Start calm today — hush.local”), no RAM/syscall/process/CLI/sandbox jargon in the user-facing direction. It did not produce captions/voiceover or captions timing because it stopped at shell approval. |
| external clip probe (Google Veo selected, key absent) | `/videogen` + Hush prompt; `studio_video_provider=google_veo` | Devin creative director; **no Veo/Kling/Wan API call attempted** | **STALL/TIMEOUT → BLOCKED** — `run_command` timed out at 120.095 s; devin turn completed at **144.115 s** with approval request. No hang/crash, but **no clean actionable missing-key error**. | 120.095 timeout (turn 144.115) | 311.67 / 240.24 | No MP4; no files. Devin reported `fs/write_text_file is not supported`, shell calls skipped, no MCP image/TTS servers. | Prepared plain-language 4-beat 15 s timing plan and voiceover script (“Your tools shouldn’t feel like a second job…”); no jargon leak. Fails the requirement to fail cleanly with an actionable Veo/key error. |
| `/dev-studio` `[p]` plan draft (any product) | `/dev-studio` → `p` | Hardcoded `build_videocreator_plan` | **FAIL / FAKE ASSET** — no clip file created; `.quel/media/clips` empty | ~1.2 s UI action | not separately sampled | Asset `videocreator: Quel Launch Reel`, path `.quel/media/clips/quel-launch-reel.mp4` (absent), 4 scenes 3+5+5+2 = 15 s, 1080×1920, ~$0.35 (Google Veo selected). | Hardcoded developer captions leak into every product context: “3.76 MiB idle RAM · 0.0% idle CPU · Warden sandboxed”, “Local + VPS + Colab GPU burst in one binary”, “Try Quel today — MIT/Apache-2.0”. No tone adaptation; mislabeled “Remotion + Typst + FFmpeg” protocol.

### Offline FFmpeg harness renders (using Quel’s shipped helpers; NOT triggered by TUI)

Important honesty note: the TUI has no working hook that invokes `HostStudioRunner`/FFmpeg for video. To measure the shipped local video helper quality and give valid playable files, `scripts/video_bench.rs` calls Quel’s actual shipped functions (`quel_core::studio::storyboard::{build_ken_burns_ffmpeg_args, build_final_assembly_ffmpeg_args}`, `quel_core::compile_karaoke_ass`, `quel_core::render_svg_string_to_png`, `quel_core::detect_best_tts_engine`) and runs ffmpeg. It is labeled as an offline harness, not as `/videocreator` TUI output.

| Product type | Engine | Render duration (s) | Peak PSS (MiB) | `ffprobe` metadata | Output / bytes | Tone-fit / technical accuracy / audio notes | Stall/error |
|---|---|---|---|---|---|---|---|
| technical-dev (20 s, 16:9 Quel + Warden) | FFmpeg n9.1 via `video_bench` (Ken Burns + ASS karaoke/assembly) | 16.835 final run (first cold pass 20.939; stills 0.400 + clips 8.703 [2.699/3.244/2.759] + final assembly 7.699) | 1007.93 (first pass 993.98) | `h264`, `1920×1080`, `30/1 fps`, `yuv420p`, duration `20.000000 s`, bitrate `1,136,772 bps`, format MP4 (`mov,mp4,m4a,3gp,3g2,mj2`), **faststart true** (`moov` before `mdat`). **Video-only; no audio stream.** | `videos/tech/tech-launch.mp4` 2,841,931 B; contact sheet `videos/tech/contact.png`; 3 stills + 3 scene clips; `captions.ass` | 3 scenes 6/8/6 s. Numbers match brief exactly: ~3,300 MiB / 48 processes vs ~609 MiB / 10 processes; Warden 5/5 blocked vs 0/5 base; 5.4× derived. Captions are ASS karaoke with per-word timing and fit inside 1920×1080. **No TTS installed** (`detect_best_tts_engine` → HyperFrames TTS, CLI missing) so **silent**; caption/audio sync not testable. Visual: dark terminal cards, clear hierarchy, LocalBrandSvg shield-bot emblem on proof scene. | exit 0 |

## Auxiliary checks

- **`/watch on` auto-import**: watcher toast “Downloads watcher ON (monitoring ~/Downloads & .quel/inbox)”; dropped `watch-test-mascot.png` into `.quel/inbox` → copied to `.quel/attachments/watch-test-mascot.png`; toast “New image in Downloads: watch-test-mascot.png — press Ctrl+I to attach”. `/dev-studio` did **not** index it from inbox/attachments (`has_watch=False`). After copying into `.quel/media/images/`, `/dev-studio` indexed it cleanly as `PNG (33.6 KiB) · Image` (`has_watch=True`). Logs: `logs/watch-check.json`, `logs/watch-*pane.txt`.
- **Logs**: all run JSON, pane captures, PSS TSVs, DB message dumps (`qa4-all-messages.json`, `qa5-messages-after-marketer.json`, `qa6-messages-*.json`), kitty PTY raw/summary, and video render JSONs are in `logs/`.
- **Scripts**: `scripts/audit_lib.py` (isolated TUI harness), `scripts/pss_tree.py`, `scripts/video_bench.rs`, `scripts/video_render_runner.py`.

## Defects and capability gaps (observed)

1. **Silent provider override / false-positive SVG routing** — `/image` checks `is_svg_vector_request` before the selected provider. Substrings `diagram`, `architecture`, `graph`, `benchmark`, etc. force `LocalBrandSvg` without warning; `"graph"` also matches `"typography"`, so a UI mockup request with normal English word “typography” silently became a LocalBrandSvg card. The card generator then invents nonsensical metrics (“1px vs 60A”, “3B vs 10B”) for diagram/UI prompts. This is a correctness and trust defect.
2. **Cloudflare MIME/extension mismatch + unreadable text** — FLUX responses are JPEG bytes written with `.png`; UI says PNG; `/dev-studio` cannot raster-preview them. Text is garbled across diagrams and UI mockups. Save `.jpg` or sniff magic bytes.
3. **Agnes paid providers report success on empty payload** — both 2.1 and 2.0 Flash wrote 0-byte `.png` and displayed “Generated real raster image (0.0 KiB)” with no error. Validate non-empty bytes and fail loudly.
6. **Preview is half-block only; SVG never rasterized** — hardcoded `Picker::halfblocks()`; raw PTY under `TERM=xterm-kitty` contains 0 Kitty graphics escapes. SVG gets source/text box; JPEG-in-.png and 0-byte PNG get text box; half-block image overlaps the `Path` text in preview pane.
7. **`/watch` import not visible in `/dev-studio`** — inbox attachments are copied to `.quel/attachments` and flagged for Ctrl+I, but `/dev-studio` only scans `.quel/media/` / `studio/`; user must manually move/copy files to see them.
8. **Video pipeline is a prompt wrapper, not a renderer** — TUI `/videocreator`/`/videogen` only send a Creative Director prompt to devin; there is no direct Rust video provider dispatch, and no TUI hook calls `HostStudioRunner`/FFmpeg. `/dev-studio` `r`/`R` only save manifests / check budget; `p` adds a fake StudioAsset path that does not exist and hardcodes technical captions for every product. HyperFrames, Remotion, TTS are absent; devin reports shell skipped / file writes unsupported and stalls at approval (9.9–26.6 s for `/videocreator`; `/videogen` 144 s with no missing-key error).
9. **Silent-video TTS detection** — `detect_best_tts_engine()` returns HyperFramesTts with no binary check; local videos are silent. The marketing video still demonstrates clean tone when captions/assets are supplied, but caption/audio sync cannot be tested until a TTS engine exists.
10. **`compile_karaoke_ass` WrapStyle 2** — long 9:16 captions clip at edges; evidence saved. Short captions fit.
11. **Video key-status UI** — video engine shows label and estimated cost but no key status/warning (unlike Image line); `/videogen` does not error on missing Veo/Kling/Wan keys.

## Deferred Future Matrix (ready-to-run checklist)

Use `prompts.json` for exact strings and keep this host/setup. Verify secrets with booleans only (`secret-tool lookup service dev.quel.secrets username <alias> >/dev/null`), never print values.

| Provider / model | Key needed (keychain alias / env) | Readiness status | Parity commands (exact prompts in `prompts.json`) | What to verify |
|---|---|---|---|---|
| `HuggingFaceFluxFree` / `black-forest-labs/FLUX.1-schnell` | `hf_token` / `HF_TOKEN` | **DEFERRED** | `image_provider=huggingface_flux`; `/image --type diagram` C2 prompt; `/raw-img` C3 hero prompt; `/imagegen` C1 mascot | HTTP status (HF router), model, actual image bytes/dimensions, wall time, peak/post PSS, preview, cost $0; compare text garbling, dark-mode adherence, watermark absence. |
| `NanoBananaFlash` / `gemini-3.1-flash-image` | `gemini_api_key` / `GEMINI_API_KEY` | **DEFERRED** | `image_provider=nano_banana_flash`; run C1–C3 prompts; also `/raw-img` with hero prompt | Multimodal quality, 1024/1:1 and aspect support, text rendering, latency/peak PSS, cost; confirm `/dev-studio` preview. |
| `NanoBananaLite` / `gemini-3.1-flash-lite-image` | `gemini_api_key` | **DEFERRED** | `image_provider=nano_banana_lite`; same C2/C3 prompts | Latency/cost/quality delta vs Flash; verify no fallback to LocalBrandSvg. |
| `FluxKontext` | configured FluxKontext/fal key (currently absent) | **DEFERRED** | `image_provider=flux_kontext`; C3 hero + optional reference-image edit test | Verify reference-image lock behavior, HTTP status, output format/dimensions, preview. |
| `AgnesImage21Flash` / `AgnesImage20Flash` | `agnes_api_key` (already PRESENT) | **FAILED** in this run (0-byte output) | Re-run `/raw-img` C3 hero after fix; check file size >0 and `/dev-studio` preview | Confirm non-empty PNG/JPEG, HTTP status, billing estimate (~$0.02), and that empty payload now returns an error. |
| Video HyperFrames / Remotion / TTS | install HyperFrames CLI or Remotion skill, install `edge-tts`/`kokoro-tts`/`piper`; optionally Veo/Kling/Wan keys | **MISSING / DEFERRED** | `/videocreator` tech and marketer prompts from `prompts.json`; verify MP4 appears in `.quel/media/clips/`; run ffprobe; check tone/jargon and audio sync | Must fix shell/file permissions and missing-key errors before parity; verify silent-video issue is resolved (`audio` stream present), captions wrap on 9:16, and numbers stay exact (3,300 MiB/48 procs vs 609 MiB/10 procs; 5/5 vs 0/5). |
