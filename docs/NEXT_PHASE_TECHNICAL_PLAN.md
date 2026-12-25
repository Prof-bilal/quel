# Quel Next Phase — Technical Plan

Status: draft for review. No implementation yet.

## 0. Purpose and constraints

Quel is a local-first Rust terminal multi-agent runtime. It runs on a 7.2 GiB RAM Arch Linux / Hyprland laptop. It uses Warden for sandboxing and `agent-lean` cgroup v2 memory reclaim.

This plan covers five new capabilities plus the shared foundations they need.

Rules for every module:

- Keep RAM low. Measure before and after.
- Keep Warden as the security boundary.
- Keep licenses clean. No non-commercial models. No consumer-UI scraping. No self-bots.
- Ship one small vertical slice at a time.
- Do not build a monolith. Use small modules and clear adapters.
- Keep AGPL-3.0 compliance. Keep third-party NOTICE files with any distributed binary.

## 1. Current baseline from the repo scan

| Area | Exists | Missing |
|---|---|---|
| Placement gate | `exec/offload.rs` has `OffloadPolicy`, `PlacementRequest`, `PlacementDecision`, `route_placement()`. `quel-mux` has `MemoryPressure::read_host()` and `is_high_pressure()`. | `route_placement()` has no real caller. No job ledger. No decision log. No spill wiring for studio, browser, or ONNX jobs. |
| Job ledger | SQLite has `scheduled_jobs`. Store has versioned migrations up to v3. | No `jobs` table. No job status, placement, or decision history. |
| Brand and SVG | `StudioBible` has palette, fonts, safe zones, anchors, voice profile. `ThumbnailSpec` and `generate_brand_svg()` exist. `svg_render.rs` uses `resvg`. `LocalBrandSvg` provider exists. | No `BrandKit`. No layer stack. No background removal. No stock or icon API adapters. No asset license metadata. |
| Browser | Playwright exists only as an MCP catalog entry. | No Obscura module. No CDP client. No browser tool. No per-job browser network policy. |
| Video studio | `storyboard.rs`, `runner.rs` (FFmpeg args, ASS captions, VHS tape, dual export), `project.rs`, `media_powers.rs`. | No `VideoJob` manifest. No capture adapter layer. No timeline export. No local caption model manager. |
| Channel DNA and social | `growth` module and `lessons` module exist. | No Channel DNA pipeline. No social connector layer. No queue-drip scheduler for posts. No quota guard. |

## 2. Shared foundations

These foundations serve all five modules. Build them first.

### 2.1 Job ledger

Add a `jobs` table in the next SQLite migration (v4).

Suggested schema:

```sql
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    project_path TEXT,
    bot_handle TEXT,
    status TEXT NOT NULL,
    placement TEXT,
    policy TEXT,
    reason TEXT,
    input_json TEXT,
    output_json TEXT,
    error TEXT,
    remote_host TEXT,
    pid INTEGER,
    mem_available_pct REAL,
    mem_available_mib REAL,
    psi_some_avg10 REAL,
    psi_full_avg10 REAL,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    finished_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status);
CREATE INDEX IF NOT EXISTS idx_jobs_created_at ON jobs(created_at);
CREATE INDEX IF NOT EXISTS idx_jobs_project_path ON jobs(project_path);
```

Status values: `queued`, `running`, `done`, `failed`, `cancelled`, `spilled`.

Placement values: `local`, `quel_box`, `colab`.

Policy values: `local_only`, `prefer_local_spill_remote`, `always_remote`.

Store methods:

- `create_job(record) -> id`
- `update_job_status(id, status, placement, reason)`
- `finish_job(id, status, output_json, error)`
- `list_jobs(limit, project_path)`
- `cancel_job(id)`

Keep `input_json` and `output_json` small. Store file paths, not file bodies.

### 2.2 Placement gate

Keep `route_placement()` pure. Add a `PlacementGate` around it. The gate reads memory, applies hysteresis, writes the job record, and returns a decision.

Suggested Rust shape:

```rust
pub struct PlacementGate {
    store: Option<QuelStore>,
}

impl PlacementGate {
    pub fn decide(
        &self,
        req: &PlacementRequest,
        job: &NewJob,
    ) -> Result<(PlacementDecision, String)>;
}
```

The gate must not spawn jobs. It only decides and records. The caller runs the job.

### 2.3 License and provenance registry

Add a small manifest for every external asset:

- model weights: name, source URL, license, checksum, size
- fonts: name, license, source
- icons: set name, license, source
- stock images: provider, asset id, license, attribution text
- generated output: model, prompt hash, input asset ids, license notes

Start as JSON files in the project studio folder. Add a SQLite table later if needed.

### 2.4 Local model manager

One module for local models: ONNX, Whisper, background removal, and future local LLMs.

Responsibilities:

- download with checksum check
- store under `~/.local/share/quel/models/`
- record license and size
- report RAM estimate
- refuse models with unclear or non-commercial licenses

### 2.5 Unified TUI job center

Add one screen or modal for jobs. It reads the `jobs` table.

Show:

- status
- kind
- placement
- reason
- start and finish time
- cancel action
- error text

Add a top bar badge: `[LOCAL]`, `[SPILL → host]`, or `[BURST → colab]`.

Add `/placement` to show policy and recent decisions.

### 2.6 Golden media fixtures

Keep small fixture inputs and expected outputs for:

- SVG brand cards
- thumbnails
- ASS captions
- FFmpeg argument builders
- contact sheets

Use hash checks for text outputs. Use perceptual diff for images. Keep fixtures small.

## 3. Module 1: RAM-aware placement gate and job ledger

### Goal

Protect the laptop. Every heavy job gets one placement decision and one SQLite record.

### Scope

- `jobs` table and store methods
- `PlacementGate` with hysteresis
- decision log
- top bar badge and `/placement`
- wire into one studio job first: `render_dual_exports`
- then wire browser and ONNX jobs

### Non-goals

- No new scheduler.
- No new memory sampler. Use `MemoryPressure::read_host()`.
- No automatic remote setup.

### Thresholds

Read `MemoryPressure::read_host()` every 2 seconds while jobs are queued or running.

Spill when any of these is true for 5 seconds:

- `mem_available_pct < 15%`
- `mem_available_mib < 1536`
- `psi_some_avg10 > 12%`
- `psi_full_avg10 > 2%`

Return to local when all of these are true for 30 seconds:

- `mem_available_pct > 25%`
- `mem_available_mib > 2048`
- `psi_some_avg10 < 8%`
- `psi_full_avg10 < 1%`

Use a 60-second cooldown after a spill decision. This stops spill and return loops.

If no remote backend is ready, keep the job local but queue it and lower concurrency. Show a clear badge.

### Default policy

Default for new projects is `LocalOnly`. This is the privacy-safe choice.

The user can switch a project to `PreferLocalSpillRemote` after a remote backend is configured. `AlwaysRemote` is explicit only.

Browser jobs default to `LocalOnly`. Public scrape jobs can opt into spill. Private pages, logged-in pages, and local-only models must stay local.

### Studio integration

`HostStudioRunner` calls `PlacementGate::decide()` before:

- `render_dual_exports`
- `run_vhs_tape`
- `synthesize_beat_tts`
- ONNX background removal

Build a `PlacementRequest`:

- `requires_gpu = true` for GPU video or diffusion jobs
- `heavy_burst = true` for video, ONNX, and long renders
- `local_hot_full` from the heavy semaphore
- `quel_box_available` and `colab_available` from existing probes

If the decision is `Local`, run through `WardenLocal`. If it is `SpillToQuelBox`, use `SshQuelBox`. If it is `BurstToColab`, use `ColabBurst`.

Update the job row on start, finish, fail, or cancel.

### Browser integration

Before an Obscura job, call the same gate with `requires_gpu = false` and `heavy_burst = true`.

Pass `must_stay_local = true` for private or logged-in pages. The gate records the decision and applies the same RAM cap and timeout. If spilled, the remote job must use the same host allowlist as the local job.

### Tests

- `route_placement()` unit tests stay pure.
- Hysteresis test: high pressure for 5s spills; low pressure for 30s returns local.
- Cooldown test: no spill/return loop inside 60s.
- Default policy test: new project is `LocalOnly`.
- Studio test: `render_dual_exports` writes a job row and uses the decision.
- Browser test: private page stays local even under pressure.
- Store test: job create, update, finish, list, cancel.

### Milestones

1. Add migration v4 and store methods.
2. Add `PlacementGate` with hysteresis and decision logging.
3. Wire into `render_dual_exports`.
4. Add top bar badge and `/placement`.
5. Wire browser and ONNX jobs.

### Kill numbers

- Kill automatic spill if it oscillates more than once per 10 minutes.
- Kill a spill path if it fails without a clear error and job row update.
- Kill the gate if it adds more than 5 MiB idle RAM.

## 4. Module 2: BrandKit and SVG designer

### Goal

Make studio-grade graphics with low RAM and clean licenses.

### Scope

- `BrandKit` manifest
- layer-based SVG renderer
- templates for YouTube thumbnail, social card, product graphic
- optional local background removal
- stock and icon adapters with license metadata

### Data model

`BrandKit`:

- name
- palette: list of hex colors
- fonts: list of font names and files
- logo paths
- safe zones for 16:9, 9:16, 1:1
- default templates
- license notes

`Layer` types:

- `Background` (solid, gradient, image)
- `Image` (path, crop, opacity)
- `Cutout` (image with alpha)
- `Text` (text, font, size, color, position, max width)
- `Logo` (path, position, max size)
- `Badge` (shape, text, color)

`Template`:

- name
- aspect ratio
- ordered layers
- variable slots

### Renderer

Use `resvg` through `svg_render.rs`. Build SVG from layers. Render to PNG.

Rules:

- Text must fit inside safe zones.
- Fonts must be loaded from local files or system fonts.
- No network calls during render.
- Output goes inside the studio jail.

### Integration with StudioBible

Do not create a second brand schema. Make `BrandKit` the source. `StudioBible` reads palette, fonts, and safe zones from `BrandKit`. Keep old fields for compatibility.

### Background removal

Optional. Use the local model manager.

Candidate models: `u2netp`, `MODNet`, `BiRefNet-lite`.

Rules:

- Verify weight license and training-data terms.
- Refuse non-commercial models such as `RMBG-2.0` and `bria-rmbg`.
- Cap RAM at 300 MiB.
- Cap CPU time at 2 seconds per image for v1.
- Run through the placement gate.

### Stock and icon APIs

Adapters:

- Pixabay
- Unsplash
- Lucide
- Iconify

Rules:

- Store license and attribution text with every asset.
- Cache assets locally.
- Respect rate limits.
- Do not use assets without a recorded license.

### Tests

- BrandKit JSON round-trip.
- Layer render for each layer type.
- Safe-zone test for 16:9, 9:16, 1:1.
- Golden image test for 3 templates.
- License guard test: non-commercial model is rejected.
- Stock adapter test with mocked HTTP.

### Milestones

1. `BrandKit` manifest and `StudioBible` bridge.
2. SVG layer renderer and 3 templates.
3. Studio UI for template selection and preview.
4. Optional background removal through model manager.
5. Stock and icon adapters with license metadata.

### Kill numbers

- Kill local background removal for v1 if license is unclear, RAM is over 300 MiB, or CPU time is over 2s per image.
- Kill a template if it cannot render at 1080p in under 1 second.
- Kill stock integration if it cannot store attribution and license per asset.

## 5. Module 3: Obscura browser layer

### Goal

Give agents real browser use without a Chromium RAM tax.

### Scope

- run Obscura as a sandboxed child process
- CDP over loopback with a per-job token
- tools: open, screenshot, extract text, click, type, close
- per-job Warden network allowlist
- RAM cap and timeout
- optional live preview later

### License and NOTICE

Verify the Obscura license and API before implementation.

If Quel spawns the Obscura binary, keep its license and NOTICE file with the distribution. If Quel links a crate, include the license and NOTICE in the distribution. Do not copy code without the required notice.

### Process model

- One Obscura process per job.
- CDP listens on `127.0.0.1` only.
- Use a random per-job token.
- Set a RAM cap, for example 512 MiB.
- Set a timeout, for example 60 seconds.
- Kill the process on idle or cancel.
- Do not expose CDP to agents directly. Agents call Quel tools.

### Warden policy

- Allow loopback only for the CDP port.
- Allow only the hosts needed for the job.
- Use a per-job host allowlist.
- Do not open the whole network.
- Record blocked hosts as Warden events.

### Tool API

- `browser_open(url) -> page_id`
- `browser_screenshot(page_id) -> path`
- `browser_text(page_id) -> text`
- `browser_click(page_id, selector)`
- `browser_type(page_id, selector, text)`
- `browser_close(page_id)`

### RAM budget

V8 still uses RAM. Measure RSS per page. Do not claim zero RAM.

### Tests

- Fake CDP server test for tool calls.
- Warden policy test: loopback allowed, other hosts blocked.
- RAM cap test: process killed when over cap.
- Timeout test: process killed after 60s.
- License file presence test.

### Milestones

1. Obscura process wrapper and CDP client.
2. Warden policy builder and per-job allowlist.
3. `browser_open`, `browser_screenshot`, `browser_text`.
4. `browser_click`, `browser_type`, `browser_close`.
5. Placement gate integration.
6. Optional live preview.

### Kill numbers

- Kill v1 if one page uses more than 300 MiB.
- Kill v1 if Warden cannot enforce loopback plus per-job host allowlist.
- Kill live preview if frame streaming is over 10 fps or over 200 MiB.

## 6. Module 4: Freefall and cross-platform video studio

### Goal

Record demos and make motion graphics without a monolith.

### Scope

- `VideoJob` manifest
- adapters for capture, TTS, FFmpeg, and timeline export
- local captions with `whisper.cpp`
- one capture path and one export path in v1

### VideoJob manifest

Fields:

- id, title, slug
- scenes: list of scene records
- assets: paths to video, image, audio
- captions: path or generated beats
- output specs: 16:9, 9:16, resolution, fps
- budget: estimated cost and approval state
- license notes

### Adapters

- Capture: VHS tape, Obscura session, `wl-screenrec`, `wf-recorder`
- TTS: existing `kokoro-tts` or `edge-tts`
- Captions: `whisper.cpp` tiny or base, then ASS
- Assembly: FFmpeg through existing `runner.rs`
- Motion graphics: Motion Canvas optional
- Timeline export: OTIO or FCPXML first, then Kdenlive or CapCut

### Rules

- Wayland capture needs portal permission. Test this first.
- Warden must allow capture devices only when the user approves.
- Do not add Motion Canvas if it needs more than 300 MiB or Chromium.
- Do not add all timeline formats at once.
- Keep `runner.rs` as the FFmpeg core.

### Tests

- `VideoJob` JSON round-trip.
- Adapter contract tests with fake commands.
- ASS caption test with 9:16 safe zone.
- FFmpeg argument tests.
- Timeline export round-trip test for the first format.

### Milestones

1. `VideoJob` manifest and adapter trait.
2. VHS capture adapter.
3. FFmpeg export with ASS captions.
4. `whisper.cpp` caption adapter.
5. Obscura capture adapter.
6. One timeline export format.
7. Motion Canvas only if RAM budget passes.

### Kill numbers

- Kill Motion Canvas for v1 if it needs more than 300 MiB or Chromium.
- Kill timeline export if it cannot round-trip cleanly.
- Kill Wayland capture if portal permission cannot be handled safely.

## 7. Module 5: AITube Channel DNA, social connectors, and queue-drip

### Goal

Analyze a channel and schedule posts with official APIs and manual approval.

### Scope

- read-only Channel DNA
- local SQLite queue
- `systemd --user` timer
- official API connectors
- manual approval before posting

### Channel DNA pipeline

1. Read channel RSS.
2. Read official YouTube Data API metadata.
3. Download captions only through allowed methods. Check terms first.
4. Run local color and face analysis.
5. Build one contact sheet.
6. Run one VLM pass on the contact sheet.
7. Save a Channel DNA JSON report.

### Quota guard

One module checks quota and cost before a job starts:

- YouTube Data API quota
- Buffer limits
- paid image and video API budget

### Queue-drip

- SQLite table for posts: id, channel, text, media paths, schedule time, status, approval state.
- `systemd --user` timer runs one-shot `quel --run-post <id>`.
- Every post waits for manual approval in v1.
- No auto-post in v1.

### Connectors

- YouTube Data API v3
- Buffer Public GraphQL API (verify official status and limits)
- Discord Bot API
- LinkedIn official API
- Instagram official API

Rules:

- Official APIs only.
- No consumer-UI scraping.
- No self-bots.
- Store token refresh state in the OS keychain.
- Record quota use per connector.

### Tests

- Channel DNA JSON round-trip.
- Quota guard test: block when quota is low.
- Queue test: approve, schedule, run, mark done.
- Connector tests with mocked HTTP.
- Terms guard test: reject `yt-dlp` caption path if terms check fails.

### Milestones

1. Channel DNA read-only pipeline.
2. Quota guard.
3. SQLite post queue and `systemd --user` timer.
4. One connector: YouTube.
5. Manual approval UI.
6. Buffer connector.
7. Discord, LinkedIn, Instagram later.

### Kill numbers

- Kill a connector if it needs consumer login, self-bot behavior, or more than the free quota for one channel.
- Kill `yt-dlp` caption path if terms check fails.
- Kill auto-post if approval state is missing.

## 8. Build order

| Phase | Module | Exit criteria |
|---|---|---|
| 1 | Job ledger + placement gate | `render_dual_exports` writes a job row and follows the gate decision. Hysteresis tests pass. |
| 2 | BrandKit + SVG designer | 3 templates render to PNG with safe zones and license metadata. |
| 3 | Obscura browser v1 | One page returns text and screenshot inside Warden with a 512 MiB cap. |
| 4 | Video Studio v1 | One `VideoJob` records a VHS tape and exports 16:9 and 9:16 MP4 with captions. |
| 5 | Channel DNA + queue-drip | Read-only report and one approved YouTube post through the queue. |

## 9. Risks and open questions

Risks:

- V8 RAM is not zero. Measure Obscura RSS per page.
- Warden network rules for browser jobs are hard. Start with loopback and a small allowlist.
- Model weight licenses need checking, not just code licenses.
- Stock and icon APIs have attribution and rate rules.
- Wayland capture needs portal permission.
- YouTube quota is small. `yt-dlp` captions may violate terms.
- Buffer Public GraphQL API status and limits need verification.
- Motion Canvas adds Node RAM.

Open questions:

1. Should the default placement policy be `LocalOnly` or `PreferLocalSpillRemote`?
2. Should browser jobs ever spill, or stay local always?
3. Do we start BrandKit with deterministic SVG only, or include background removal?
4. Which timeline export format comes first: OTIO or FCPXML?
5. Which social connector comes first: YouTube or Buffer?

## 10. Non-goals

- No bundled Chromium.
- No consumer-UI scraping.
- No self-bots.
- No non-commercial models.
- No giant monolith.
- No automatic posting without approval.
