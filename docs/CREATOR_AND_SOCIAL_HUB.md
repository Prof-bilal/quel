# `omarchy_bot` Creator & Social Hub Specification
### *Zero-Idle Multi-Channel Social Hub, On-Demand Image Studio & Higgsfield-Style AI Cinema + Local VA-API Hybrid Studio*

> **Status:** Product & Technical Specification (v1.0)  
> **Companion Docs:** [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md) · [PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md) · [BENCHMARK_REPORT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/bench/BENCHMARK_REPORT.md)  
> **Hardware Baseline:** 4–8 GB RAM Linux PCs (verified on AMD Ryzen 5 7430U, Vega 7 / VCN 2.2 `h264_vaapi`, 7.2 GiB usable RAM, Omarchy / Hyprland / Quickshell).  
> **Core Invariant:** **0.00 MB idle RAM** across all three creator modules (zero background Docker stacks, zero Electron studio windows, zero idle GPU VRAM holds), **< 1.0 GB peak sequential local export RAM**, **official APIs in core**, and **opaque secret injection** (zero API keys in LLM context).

---

## 1. Executive Architecture: Why One Unified Zero-Idle Creator Suite?

Today's solo founders, indie hackers, and devrel creators juggle three bloated, disconnected stacks:
1. **Social Schedulers** (Postiz / Buffer / Hootsuite) — 4–8 GB of idle Docker containers (PostgreSQL + Redis + Temporal + Node) or $30–$100/mo SaaS fees.
2. **Design & AI Image Suites** (Canva / Photoshop / ComfyUI) — 1–4 GB Chromium tabs or permanent VRAM holds.
3. **Video Editors & AI Cinema Tools** (Screen Studio / CapCut / Higgsfield / Runway) — macOS-only lock-in, cloud export minute credits, or fragmented B-roll vs. screen-recording workflows.

`omarchy_bot` collapses all three into **on-demand modules** inside the single `omarchy-botd` Rust daemon + lazy-loaded Quickshell QML drawers. Everything shares one **SQLite WAL + FTS5 + sqlite-vec** blackboard, one **Brand Kit & Voice Memory**, one **Opaque Secret Broker**, and one **Sequential VA-API + FFmpeg Media Pipeline**.

```mermaid
flowchart TD
    subgraph UI["Lazy Quickshell QML Drawers (Loader: 0.00 MB when closed)"]
        SH["SocialHubDrawer.qml<br/>Calendar • Draft Queue • Repurpose"]
        IS["ImageStudioDrawer.qml<br/>Gen/Edit • Mask Canvas • Templates"]
        CS["CinemaStudioDrawer.qml<br/>Storyboard • Camera Rig • Hybrid Timeline"]
        AC["ApprovalCard.qml<br/>Inline Avatar HITL Gate + Cost Preview"]
    end

    subgraph DAEMON["omarchy-botd (Rust/Tokio • 0.00 MB Idle via systemd.socket)"]
        AGT["Creator Bot Actors & Deferred Tool Router"]
        BB["SQLite Blackboard (WAL + FTS5 + sqlite-vec)<br/>Brand Kits • Voice Memory • Draft Queue • Shot Lists"]
        GRD["guards.rs Control Plane<br/>Platform Rate Buckets • Spend Caps • PSI Pause"]
        SEC["Secret Broker (OS Keyring / systemd-creds)<br/>Opaque Header Injection • Output Redactor"]
        HTTP["Shared reqwest HTTP/2 Pool (Tier 2 Plugins • ~0 MB)"]
    end

    subgraph LOCAL["Transient Local Pipelines (systemd-run cgroup v2 + bwrap • Sequential <1 GB)"]
        VA["VA-API Screen-Studio (Phase 4)<br/>gpu-screen-recorder → DRM zoom → auto-editor → whisper.cpp"]
        TYP["Typst / SVG Overlay Engine (~40 MB)<br/>Carousels • Thumbnails • Lower-Thirds"]
        FF["FFmpeg Hybrid Compositor (h264_vaapi)<br/>AI Cinema B-Roll + Screen A-Roll + Captions + Audio Master"]
        OPT["Optional Local GPU (Hardware-Gated)<br/>sd.cpp (Vulkan/CUDA) • ONNX RMBG"]
    end

    subgraph CLOUD["Official Cloud APIs (User BYOK / Optional Managed OAuth)"]
        SOC_API["Social Official APIs<br/>IG Graph • X v2 • LinkedIn • Threads • Bluesky • YouTube • TikTok"]
        IMG_API["Cloud Image APIs<br/>Flux • Gemini/Nano Banana • GPT-Image • Ideogram"]
        VID_API["Cloud Cinema Video APIs<br/>Veo • Kling • Runway • Luma • Wan • Higgsfield"]
    end

    SH & IS & CS & AC <-->|"NDJSON over /run/user/$UID/omarchy-bot.sock (0600, lazy)"| AGT
    AGT <--> BB
    AGT --> GRD --> SEC --> HTTP
    HTTP --> SOC_API & IMG_API & VID_API
    GRD --> VA & TYP & FF & OPT
    VA & TYP & OPT --> FF
```

---

## 2. Module 1: Social Media Hub (`actuators/social/`)

### 2.1 Multi-Channel Matrix & Verified Official API Limits (2025–2026)

Core ships **only** Tier 2 declarative HTTP/API plugins (`official.api.*`) running inside `omarchy-botd`'s shared HTTP/2 pool (**~0 MB extra RAM**). Platform gaps (e.g., LinkedIn features absent from the Posts API or IG Stories stickers) live strictly as opt-in `community.*` Tier 4 isolated-browser plugins per [PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md).

| Platform | Plugin ID (Core) | Supported Formats | Official API Rate Limits & Quotas (Verified) | `omarchy_bot` Safe Default Guard | Special Constraints / Notes |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Instagram** | `official.api.instagram` | Reels (9:16), Carousels (2–10 items), Single Image | **100 API-published posts / rolling 24h** (Business/Creator accounts; Carousels count as 1 post). Max **50 unpublished containers** simultaneously. General calls ≈ `4,800 × impressions/24h`. | **Max 4 posts/day**, min 90m spacing. Pre-flight `GET /<IG_ID>/content_publishing_limit` check. | Async 3-step container flow (`POST /media` → poll `FINISHED` → `POST /media_publish`). Hard exponential backoff on Error `9` / subcode `2207042`. |
| **X (Twitter)** | `official.api.x` | Text, Threads, Images (4), Video (h264) | **Pay-As-You-Go credit model** (old Free/Basic/Pro tiers retired). Tech cap: **100 posts / 15m** per user, **10,000 / 24h** per app. **Pricing:** `$0.015`/standard post, **`$0.200`/post containing a URL**, `$0.005`/read. | **Max 8 posts/day**, min 30m spacing, **USD spend cap** in `guards.rs`. | **URL Surcharge Guard:** `ApprovalCard` flags `$0.20` URL posts and suggests moving links to reply #2 or bio to cut cost by **13.3×**. |
| **YouTube Shorts** | `official.api.youtube` | Shorts (9:16 ≤3m), Long-form MP4, Custom Thumbnails | `videos.insert`: **1 unit** in a **dedicated bucket of 100 uploads/day** per GCP project (resets midnight PT). General pool: **10,000 units/day** (`thumbnails.set` = 50 units). | **Max 3 uploads/day**, min 120m spacing. | Resumable chunked upload (`uploadType=resumable`) so 8 GB hosts stream directly from disk without buffering entire MP4 in RAM. |
| **Threads** | `official.api.threads` | Text (500 chars, ≤5 links), Carousels, Video | **250 posts / rolling 24h**, 1,000 replies/24h, 100 deletes/24h. Carousels count as 1 post. Dynamic call cap `4,800 × impressions`. | **Max 6 posts/day**, min 45m spacing. Replies disabled by default. | Two-step container workflow (`graph.threads.net`). |
| **LinkedIn** | `official.api.linkedin` | Text, Images, Carousels (PDF doc), Native Video | App-specific limits (resets midnight UTC); self-serve member posting typically **~150 req/member/day** (`w_member_social` / Community Management API). | **Max 2 posts/day**, min 240m spacing. | Strictest anti-automation ToS; official API only in core. Carousels rendered natively as multi-page PDF via Typst! |
| **Bluesky** | `official.api.bluesky` | Text (300 graphemes), Threads, 4 Images (≤2 MB), Video (≤100 MB, 3m) | PDS write points: **5,000 pts/hr**, **35,000 pts/day** (`CREATE`=3 pts → ~1,666/hr; `UPDATE`=2; `DELETE`=1). IP cap: 3,000 req/5m; `createSession`: 30/5m. | **Max 10 posts/day**, min 20m spacing. Reuse JWT session token (never spam `createSession`). | Uses App Password (opaque secret) — never main account password. |
| **TikTok** | `official.api.tiktok` | Vertical Video (9:16), Photo Carousels | **6 req/min** per user on init/publish; **~15 posts/day** per creator (`spam_risk_too_many_posts`); status poll 30 req/min; creator info 20 req/min. | **Max 3 posts/day**, min 120m spacing. Default to `MEDIA_UPLOAD` (inbox draft) if app is unaudited. | **Audit Constraint:** Unaudited BYOK TikTok developer apps are restricted to **`SELF_ONLY`** private visibility (max 5 test users/24h). Core exposes an explicit "Push to TikTok Inbox Draft" mode so creators can still ship without a corporate audit. |
| **Opt-In Fallback** | `community.browser.*` | Unofficial gaps only | Enforced strictly in `plugin.toml` (e.g., max 2/day, min 120m spacing). | **Mandatory HITL + Red `ToS RISK` badge + CAPTCHA hard-stop.** | Tier 4 isolated Firefox WebDriver BiDi profile (`~/.local/share/omarchy-bot/isolated-profiles/<plat>`, `chmod 700`), killed immediately after post window. |

### 2.2 Content Calendar, Draft Queue & Jittered `systemd.timer` Scheduler
- **State Machine:** `DRAFT` → `PENDING_APPROVAL` → `APPROVED` → `SCHEDULED` → `PUBLISHING` → `PUBLISHED` (or `FAILED` / `STALE_SKIPPED`).
- **Idempotency & Deduplication:** Every post row carries a `content_hash` (SHA-256 of normalized text + media asset hashes + account ID) and an `idempotency_key` (UUIDv7). Duplicate content within 72 hours is blocked by `guards.rs` unless explicitly overridden.
- **Zero-Idle Jittered Scheduling (`omarchy-bot-sched.timer`):**
  - Instead of running a 24/7 cron daemon, `omarchy-bot-sched.timer` wakes `omarchy-botd` every 15 minutes (`OnCalendar=*:00/15`, `RandomizedDelaySec=180`, `Persistent=true`).
  - `omarchy-botd` queries `SELECT ... FROM social_posts WHERE status = 'SCHEDULED' AND scheduled_at <= now()`.
  - **Stale-Post Skip Policy:** If a laptop was asleep for 8 hours and 4 scheduled posts missed their window by > `max_delay_mins` (default 90 min), `omarchy-botd` marks them `STALE_SKIPPED` and raises an avatar notification rather than dumping a suspicious 4-post burst upon lid-open.
  - Once due posts finish (or if none are due), the daemon returns to **0.00 MB hibernated state** within seconds.

### 2.3 1-to-Many Auto-Repurposing Pipeline
One master video (e.g., a 2-minute VA-API screen demo or AI Cinema edit) triggers a single sequential fan-out job (`repurpose_jobs`):
1. **Transcript & Hook Extraction:** Reads the existing `whisper.cpp` word-level JSON transcript (zero re-transcription). LLM extracts 1–3 high-retention 30–60s hooks, key takeaways, and platform-native copy conditioned on **Brand Voice Memory**.
2. **Vertical 9:16 Short / Reel / TikTok:** FFmpeg `h264_vaapi` smart-crops 16:9 → 9:16 (following DRM cursor focus coordinates or subject bounding box) and burns in high-contrast `.ass` animated captions.
3. **Instagram / LinkedIn Carousel (5–8 Slides):** Feeds extracted takeaways + key video stills into a **Typst/SVG Brand-Kit Carousel Template** → renders crisp 1080×1350 PNGs (for IG) and a single multi-page PDF (for LinkedIn).
4. **X / Threads / Bluesky Thread:** Splits narrative into platform-exact character/grapheme budgets (280 / 500 / 300), attaches 1 keyframe image or short clip, and flags any URLs on X for cost awareness.
5. **Single Batch `ApprovalCard`:** All generated variants land in `PENDING_APPROVAL` grouped under one `campaign_id` so the user reviews, tweaks, or approves the entire launch in one sweep.

### 2.4 Brand Voice Memory & Ban-Safety Guards
- **Brand Voice Memory (`brand_profiles` + `brand_voice_samples`):** Stores tone sliders (concise/technical/playful), forbidden clichés (e.g., *"delve"*, *"game-changer"*, excessive emojis), hashtag policy, CTA rules, and 5–20 past high-performing posts indexed via `FTS5` + `sqlite-vec`. On draft generation, `omarchy-botd` retrieves only the **top 3 semantically relevant past posts** (~300–500 tokens), preserving voice without context bloat.
- **Deterministic Ban-Safety (`guards.rs`):**
  - Replies, DMs, auto-likes, and auto-follows are **hard-disabled by default** in `plugin.toml`.
  - Per-account atomic SQLite token buckets enforce daily caps and minimum inter-post spacing (with ±15% random jitter).
  - HTTP `429` or IG subcode `2207042` triggers automatic circuit-breaker cooldown (`account.cooldown_until`) and pauses all queued posts for that account.

---

## 3. Module 2: Image Generation & Editing Studio (`actuators/image-studio/`)

### 3.1 Architecture: Zero-Idle Cloud-First + Hardware-Gated Local `sd.cpp`
- **Cloud-First Tier 2 Plugins (~0 MB RAM):** All cloud image providers run as declarative HTTP/API plugins inside `omarchy-botd` using opaque user API keys (BYOK):
  - **`official.img.flux`** — Black Forest Labs (Flux Pro / Dev / Fill inpainting / Expand outpainting) or fal.ai/Replicate endpoint.
  - **`official.img.gemini`** — Google Gemini / Imagen ("Nano Banana" native image generation, multi-turn conversational editing, character/style reference conditioning).
  - **`official.img.openai`** — OpenAI `gpt-image-1` (generation, mask-based inpainting, transparent-background PNGs).
  - **`official.img.ideogram`** — Ideogram v2/v3 (industry-leading embedded typography & poster layouts).
- **Optional Local `sd.cpp` (`official.img.local-sdcpp`, Tier 4 Subprocess — Hardware-Gated):**
  - Wraps `stable-diffusion.cpp` (GGUF quantized weights, Vulkan / ROCm / CUDA) inside `systemd-run --user --scope` + `bwrap --unshare-net`.
  - **Strict Hardware Gate:** Before enabling local generation, `omarchy-botd` probes `/proc/meminfo` and `/sys/class/drm/card*/device/mem_info_vram_total`:
    - **≤ 8 GB RAM / Shared iGPU (e.g., 7.2 GiB Vega 7 baseline):** Local `sd.cpp` is **disabled by default** with an inline badge (*"Cloud recommended on 7.2 GiB RAM — enable tiny SD1.5/SDXL-Turbo Q4 only if desired"*).
    - **≥ 16 GB RAM or ≥ 8 GB dedicated VRAM:** Enables local Flux-Schnell / SDXL GGUF with `MemoryHigh`/`MemoryMax` caps and **immediate process exit** after image write (**0 MB idle VRAM/RAM**).
    - **PSI Guard:** If Linux `memory PSI full avg10 > 5%`, local generation pauses/aborts gracefully to protect Hyprland responsiveness.

### 3.2 Core Capabilities
1. **Text-to-Image & Variations:** Prompt builder with Brand-Kit style suffix injection, aspect-ratio presets (`1:1`, `4:5` IG Carousel, `9:16` Reel/Story, `16:9` YouTube Thumbnail), seed pinning, and pre-flight cost estimation.
2. **Inpainting & Outpainting (Zero-Bloat Masking):**
   - Lightweight brush/eraser mask painted directly on a QML `Canvas` inside `ImageStudioDrawer.qml`.
   - On submit, QML exports a compact 1-bit grayscale PNG mask to `/tmp/omarchy-bot/masks/<id>.png`, dispatches to Flux Fill / GPT-Image / Gemini Edit, and destroys the canvas buffer on close.
3. **Background Removal:**
   - Default: Cloud API (`gpt-image-1` transparent output or Remove.bg/fal BiRefNet Tier 2 plugin, ~0 MB local RAM).
   - Optional Local Offline: Transient Tier 4 ONNX Runtime CLI (`u2netp` / `RMBG-1.4` quantized, ~180–280 MB peak for 1.5s, then reaped to 0 MB).
4. **Deterministic Social Templates (Typst / SVG Overlay Engine):**
   - **Never trust diffusion models for small UI text or slide layouts.** Instead, `Image Studio` separates *background art* (AI-generated or screenshot) from *crisp vector typography* rendered via **Typst → SVG/PNG** (~40 MB transient subprocess):
     - **Instagram / LinkedIn Carousel Builder:** 1080×1350 (4:5) multi-slide deck with cover hook, numbered body slides, code/terminal snippets, brand watermark, and safe-zone margin guides.
     - **YouTube Thumbnail Builder:** 1280×720 (16:9) 3-layer composition: (1) AI/captured background, (2) background-removed subject cutout with stroke/drop-shadow, (3) bold Typst/SVG headline respecting YouTube's bottom-right timestamp safe zone.
5. **Brand-Kit Consistency (`brand_kits`):**
   - Stores primary/secondary/accent hex colors, display/body font paths (resolved from installed system/Omarchy fonts), logo SVG path, and visual mood keywords. Automatically applied to both Typst templates and cloud image prompts.

---

## 4. Module 3: AI Video Creation Studio (`actuators/cinema-studio/`)
### *Higgsfield-Style AI Cinema + Local <1 GB VA-API Screen-Studio Hybrid*

This module turns `omarchy_bot` into a **deterministic desktop film studio** that runs on an 8 GB Linux laptop by offloading heavy diffusion video synthesis to cloud cinema APIs while doing all screen capture, storyboard orchestration, captioning, motion overlays, and final compositing locally at **< 1.0 GB peak RAM**.

### 4.1 Higgsfield-Style Cinema Workflow (Mapped to `omarchy_bot`)

| Higgsfield Cinema Concept | `omarchy_bot` Implementation | Local RAM Cost |
| :--- | :--- | :---: |
| **Hero-Frame-First Philosophy** | Every AI shot starts by locking a still **Hero Frame** (and optional **End Frame** for tweening) in **Image Studio** so lighting, composition, and framing are approved *before* spending video API credits. | ~0 MB (files on disk) |
| **50+ Cinematic Camera Controls** | Structured `camera_presets.toml` library: **Dolly** (`dolly_in`, `dolly_out`, `dolly_zoom`), **Orbit** (`orbit_360`, `arc_left`), **Dynamic** (`crash_zoom`, `whip_pan`, `fpv_drone`, `crane_up`), **Rig** (`snorricam`, `handheld_doc`, `static_tripod`, `tracking_shot`), plus **Multi-Axis** combos (e.g., `dolly_in + tilt_up`). | ~0 MB |
| **Optical Stack & Director's Panel** | Structured shot metadata: **Camera/Sensor** (`modern_digital`, `35mm_film`, `8mm_vintage`, `dv_camcorder`), **Lens** (`anamorphic_40mm`, `vintage_50mm`, `wide_24mm`, `macro_85mm`), **DoF/Aperture** (`f/1.4 shallow bokeh` → `f/11 deep focus`), **Color Grade / Era**, and **Character Emotion Cue** (8-emotion wheel: joy, focus, awe, tension, etc.). | ~0 MB |
| **Character & Style Consistency (Soul-ID Style)** | Local **Reference Packs** (`cinema_ref_packs` table): store curated face/character sheets, product angles, and lighting/style references. Automatically attached as multi-image reference payloads (up to provider limit) to every shot in the project to prevent cross-shot drift. | ~0 MB (file refs) |
| **Multi-Provider Cloud Video Router** | Tier 2 declarative HTTP/API plugins (`official.vid.*`) routing each shot to **Veo (Google)**, **Kling**, **Runway**, **Luma**, **Wan / Seedance**, or **Higgsfield API** via user BYOK keys. Compiles structured camera/optical presets into each provider's native camera-motion JSON params (where supported) or calibrated motion prompt clauses. | **~0 MB** (shared HTTP/2 pool) |
| **Start/End Frame & Extension** | Supports `image-to-video` (Hero Frame), `keyframe-tween` (Start + End Frame), and `extend` (extracts last/first frame via FFmpeg `-sseof -0.1` to seamlessly extend a shot forward or backward). | ~30 MB transient FFmpeg frame grab |

### 4.2 Hybrid Local VA-API + AI Cinema Compositor Pipeline (< 1.0 GB Peak RAM)

What Higgsfield and Runway **cannot** do is record your real Linux desktop at 60 fps with cursor-tracked spring zoom and splice it seamlessly with cinematic AI B-roll. `omarchy_bot` fuses both in **strictly sequential cgroup-capped stages**:

```text
[Track A: Local VA-API Screen-Studio (Phase 4)]      [Track B: Cloud AI Cinema B-Roll]
  1. gpu-screen-recorder (h264_vaapi, ~65 MB)          1. Storyboard Shot-List (SQLite)
     + DRM cursor & click telemetry (.jsonl)           2. Image Studio Hero Frames (approved)
  2. auto-editor silence cut (~300–500 MB)             3. Cloud Router (Veo/Kling/Runway/Luma/Wan)
  3. DRM sub-pixel spring zoom/pan                        (pre-flight USD budget + HITL approval)
                                                       4. Download clips → disk cache (0 MB RAM)
                         │                                               │
                         └───────────────────────┬───────────────────────┘
                                                 ▼
                     [Stage 3: Local Captions — whisper.cpp base-q5_0 (~250–300 MB)]
                                  Word-timed .srt / styled .ass captions
                                                 │
                                                 ▼
                     [Stage 4: Sequential FFmpeg Hybrid Master (~400–800 MB peak)]
                      • Normalize AI B-roll & Screen A-roll to common fps/sar/colorspace
                      • Composite Typst/SVG lower-thirds & title cards (~40 MB)
                      • Audio Master: afftdn → 2-pass EBU R128 loudnorm + sidechain music ducking
                      • Encode final 16:9 + 9:16 deliverables via h264_vaapi (VCN 2.2)
                                                 │
                                                 ▼
                     [Stage 5: Hand-off to Social Media Hub (1-to-Many Repurpose)]
```

- **Cost & Credit Guard:** Before dispatching *any* cloud video render, `cinema_router` computes the exact estimated cost (e.g., `4 shots × 5s @ Kling Pro ≈ $1.40`), checks `guards.rs` monthly creator spend cap, and surfaces an inline `ApprovalCard.qml` if the batch exceeds the user's auto-approve threshold (default `$0.50`).

---

## 5. Lazy QML UI Wireframes & Flows (0.00 MB When Closed)

All three creator surfaces follow the exact Phase 2 rules from [omarchy_bot.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/omarchy_bot.md):
- Hosted inside **`Loader { active: activeDrawer === "..." }`** in the Quickshell plugin so closing a drawer destroys all QML objects and GPU textures immediately (**0.00 MB idle**).
- Uses **`WlrKeyboardFocus.OnDemand`** + **`HyprlandFocusGrab`** (`onCleared: closeDrawer()`) — zero full-screen transparent blockers, zero stolen clicks on tiled workspaces.
- Connects lazily to `/run/user/$UID/omarchy-bot.sock` on open and releases the socket on close so `omarchy-botd` hibernates after 5–10 min of inactivity.

### 5.1 Entry & Navigation Flow
- **Global Hotkeys / Bar Pill (`StatusPill.qml`):**
  - `Super + Shift + B` → Chat / Command Bar (`ChatPopup.qml`)
  - `Super + Shift + S` → `SocialHubDrawer.qml`
  - `Super + Shift + I` → `ImageStudioDrawer.qml`
  - `Super + Shift + V` → `CinemaStudioDrawer.qml`
- Top tab strip inside any open drawer lets the user switch between `Social`, `Image`, `Cinema`, and `Plugins` without spawning extra windows (only 1 `Loader` active at a time).

### 5.2 Wireframe A: `SocialHubDrawer.qml` (Slide-Out Right Panel, 520px wide)
```text
┌────────────────────────────────────────────────────────────────────┐
│  [ Social ]   Image    Cinema    Plugins            [ + New Post ] │
├────────────────────────────────────────────────────────────────────┤
│  ACCOUNTS:  ● IG (2/4)  ● X ($0.03)  ● LI (0/2)  ● YT (1/3)  ● BS │
│  VIEW:  [ Queue (5) ]  [ Calendar ]  [ Repurpose ]  [ Brand Voice ]│
├────────────────────────────────────────────────────────────────────┤
│  PENDING APPROVAL (2) — Campaign: "v0.2 Release Demo"              │
│  ┌──────────────────────────────────────────────────────────────┐  │
│  │ [9:16 Thumb]  IG Reel + YT Short + TikTok Inbox              │  │
│  │ "We cut idle agent RAM from 4 GB to 0.00 MB on Linux..."     │  │
│  │ Sched: Tue 14:15 (±18m jitter) • Voice Fit: 96%              │  │
│  │ [ Preview Video ]  [ Edit ]  [ Approve & Schedule ✓ ]        │  │
│  └──────────────────────────────────────────────────────────────┘  │
│  ┌──────────────────────────────────────────────────────────────┐  │
│  │ [4-Slide PDF] X Thread (4 posts) + LinkedIn Carousel         │  │
│  │ ⚠ X URL Guard: Post #4 has a link ($0.20 vs $0.015).         │  │
│  │ [ Move Link to Reply ]   [ Edit ]   [ Approve ($0.06) ✓ ]    │  │
│  └──────────────────────────────────────────────────────────────┘  │
├────────────────────────────────────────────────────────────────────┤
│  NEXT SCHEDULED (systemd.timer):  Wed 09:30 (±15m) • Bluesky       │
└────────────────────────────────────────────────────────────────────┘
```

### 5.3 Wireframe B: `ImageStudioDrawer.qml` (720px Floating Overlay)
```text
┌────────────────────────────────────────────────────────────────────┐
│  Social   [ Image ]   Cinema   Plugins    Brand: [ Omarchy Dark ▾] │
├──────────────────────────────┬─────────────────────────────────────┤
│  MODE: [Gen] [Inpaint] [Tmpl]│                                     │
│  Provider: [ Gemini Nano ▾ ] │                                     │
│  Est Cost: ~$0.04 (BYOK)     │        [ Live Image Preview ]       │
│  Ratio: [16:9] [4:5] [9:16]  │                                     │
│                              │     (Inpaint mode: QML Canvas       │
│  Prompt:                     │      brush + size slider + clear)   │
│  ┌────────────────────────┐  │                                     │
│  │ Minimalist dark Linux  │  │     (Template mode: Typst/SVG       │
│  │ workstation, rim light │  │      headline, safe-zone overlay)   │
│  └────────────────────────┘  │                                     │
│  [x] Apply Brand Palette     │                                     │
│  [ ] Remove BG (Transparent) │  [◀]  1 / 4  [▶]   [ Zoom ] [ Mask ]│
│                              │                                     │
│  [ Generate ($0.04) ]        │  [ Save Asset ] [ Send to Cinema →] │
│                              │  [ Use in Social Carousel → ]       │
└──────────────────────────────┴─────────────────────────────────────┘
```

### 5.4 Wireframe C: `CinemaStudioDrawer.qml` (780px Storyboard + Hybrid Timeline)
```text
┌────────────────────────────────────────────────────────────────────┐
│  Social   Image   [ Cinema ]   Plugins   Proj: [ Launch Trailer ▾] │
├────────────────────────────────────────────────────────────────────┤
│  SHOT LIST (Hero-Frame First)          [ + AI Shot ] [ + Rec PC ]  │
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌────────────┐ │
│  │ #1 AI Intro  │ │ #2 Screen A  │ │ #3 AI Metaph │ │ #4 Outro   │ │
│  │ [Hero Img]   │ │ [VA-API Rec] │ │ [Hero Img]   │ │ [Typst]    │ │
│  │ 5s • Kling   │ │ 28s • Local  │ │ 5s • Veo     │ │ 4s • Local │ │
│  │ Dolly In+35m │ │ Auto-Zoom    │ │ Orbit 360    │ │ Brand Card │ │
│  │ Status: DONE │ │ Status: DONE │ │ Est: $0.35   │ │ Cost: $0   │ │
│  └──────────────┘ └──────────────┘ └──────────────┘ └────────────┘ │
├────────────────────────────────────────────────────────────────────┤
│  SELECTED SHOT #3 — DIRECTOR'S PANEL                               │
│  Camera: [ Orbit 360 ▾ ] + [ Slow Tilt Up ▾ ]   Lens: [Anamorp 40] │
│  Sensor: [ 35mm Film ▾ ]   DoF: [ f/1.8 ▾ ]   Emotion: [ Awe ▾ ]   │
│  Refs:   [ SoulID: Founder ] [ Style: Neon Noir ] [ + Add Ref ]    │
│  Frames: Start [Hero #3]  End [Optional]   Router: [ Veo 3 ▾ ]     │
├────────────────────────────────────────────────────────────────────┤
│  AUDIO & CAPTIONS: [x] whisper.cpp (.ass)  [x] afftdn+loudnorm     │
│  [ Render AI Shot ($0.35) ]  [ Master Hybrid MP4 (h264_vaapi) ]    │
│                              [ Repurpose to Social Hub → ]         │
└────────────────────────────────────────────────────────────────────┘
```

---

## 6. SQLite Schema (`daemon/migrations/002_creator_hub.sql`)

All writes flow through `blackboard.rs`'s single-writer actor (`WAL` mode + `FTS5` + `sqlite-vec`). Binary media files live on disk under `~/.local/share/omarchy-bot/media/<sha256_prefix>/`; SQLite stores only metadata, file paths, and small thumbnails/embeddings.

```sql
-- 1. Brand Kits & Brand Voice Memory
CREATE TABLE brand_kits (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    primary_hex     TEXT NOT NULL,
    secondary_hex   TEXT NOT NULL,
    accent_hex      TEXT NOT NULL,
    bg_hex          TEXT NOT NULL,
    display_font    TEXT NOT NULL,
    body_font       TEXT NOT NULL,
    logo_svg_path   TEXT,
    visual_style    TEXT,                       -- Injected into image/cinema prompts
    voice_rules_json TEXT NOT NULL,             -- Tone, forbidden words, CTA & hashtag rules
    updated_at      INTEGER NOT NULL
);

CREATE TABLE brand_voice_samples (
    id              TEXT PRIMARY KEY,
    brand_id        TEXT NOT NULL REFERENCES brand_kits(id) ON DELETE CASCADE,
    platform        TEXT NOT NULL,
    sample_text     TEXT NOT NULL,
    performance_note TEXT,
    created_at      INTEGER NOT NULL
);
CREATE VIRTUAL TABLE brand_voice_fts USING fts5(
    sample_text, platform, content='brand_voice_samples', content_rowid='rowid'
);

-- 2. Social Accounts, Draft Queue & 1-to-Many Repurposing
CREATE TABLE social_accounts (
    id              TEXT PRIMARY KEY,
    platform        TEXT NOT NULL,              -- instagram|x|linkedin|threads|bluesky|youtube|tiktok
    plugin_id       TEXT NOT NULL,              -- e.g. official.api.instagram
    handle          TEXT NOT NULL,
    secret_ref      TEXT NOT NULL,              -- Keyring/systemd-creds alias (NEVER raw token)
    daily_cap       INTEGER NOT NULL,
    min_spacing_min INTEGER NOT NULL,
    cooldown_until  INTEGER DEFAULT 0,          -- Set automatically on HTTP 429 / IG 2207042
    enabled         INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE social_posts (
    id              TEXT PRIMARY KEY,
    campaign_id     TEXT,                       -- Groups 1-to-many repurposed variants
    account_id      TEXT NOT NULL REFERENCES social_accounts(id),
    brand_id        TEXT REFERENCES brand_kits(id),
    post_type       TEXT NOT NULL,              -- text|thread|reel|short|carousel|video|inbox_draft
    body_text       TEXT NOT NULL,
    thread_json     TEXT,                       -- JSON array of thread replies/slides
    media_asset_ids TEXT NOT NULL DEFAULT '[]', -- JSON array of media_assets.id
    content_hash    TEXT NOT NULL,              -- SHA-256 deduplication guard
    idempotency_key TEXT NOT NULL UNIQUE,
    status          TEXT NOT NULL,              -- DRAFT|PENDING_APPROVAL|APPROVED|SCHEDULED|PUBLISHING|PUBLISHED|FAILED|STALE_SKIPPED
    scheduled_at    INTEGER,
    max_delay_mins  INTEGER NOT NULL DEFAULT 90,-- Stale-post skip threshold after laptop sleep
    est_api_cost_usd REAL NOT NULL DEFAULT 0.0, -- Flags X $0.20 URL surcharge
    remote_post_id  TEXT,
    error_detail    TEXT,
    version         INTEGER NOT NULL DEFAULT 1, -- Optimistic Concurrency Control
    created_at      INTEGER NOT NULL,
    published_at    INTEGER
);
CREATE INDEX idx_social_sched ON social_posts(status, scheduled_at);

-- 3. Content-Addressed Media Assets & Image Studio Jobs
CREATE TABLE media_assets (
    id              TEXT PRIMARY KEY,
    sha256          TEXT NOT NULL UNIQUE,
    kind            TEXT NOT NULL,              -- image|video|audio|pdf|mask|subtitle
    file_path       TEXT NOT NULL,
    thumb_path      TEXT,                       -- Lightweight 320px JPEG for QML previews
    width           INTEGER,
    height          INTEGER,
    duration_ms     INTEGER,
    source_module   TEXT NOT NULL,              -- image_studio|screen_studio|cinema_cloud|repurpose
    metadata_json   TEXT,                       -- Prompt, seed, provider, camera preset
    created_at      INTEGER NOT NULL
);

CREATE TABLE image_jobs (
    id              TEXT PRIMARY KEY,
    brand_id        TEXT REFERENCES brand_kits(id),
    mode            TEXT NOT NULL,              -- txt2img|inpaint|outpaint|bg_remove|typst_template
    provider_plugin TEXT NOT NULL,              -- official.img.flux|gemini|openai|ideogram|local-sdcpp
    prompt          TEXT NOT NULL,
    input_asset_id  TEXT REFERENCES media_assets(id),
    mask_asset_id   TEXT REFERENCES media_assets(id),
    template_id     TEXT,                       -- e.g. ig-carousel-dark|yt-thumb-bold
    params_json     TEXT NOT NULL,
    output_asset_id TEXT REFERENCES media_assets(id),
    status          TEXT NOT NULL,              -- QUEUED|RUNNING|DONE|FAILED
    est_cost_usd    REAL NOT NULL DEFAULT 0.0,
    created_at      INTEGER NOT NULL
);

-- 4. AI Cinema Studio + Hybrid Screen-Studio Projects
CREATE TABLE cinema_ref_packs (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,       -- e.g. "Founder SoulID", "Product Dark Mode"
    ref_type        TEXT NOT NULL,              -- character|style|product
    asset_ids_json  TEXT NOT NULL,              -- JSON array of media_assets.id
    prompt_anchor   TEXT,
    created_at      INTEGER NOT NULL
);

CREATE TABLE cinema_projects (
    id              TEXT PRIMARY KEY,
    title           TEXT NOT NULL,
    brand_id        TEXT REFERENCES brand_kits(id),
    aspect_ratio    TEXT NOT NULL DEFAULT '16:9',
    fps             INTEGER NOT NULL DEFAULT 30,
    master_asset_id TEXT REFERENCES media_assets(id),
    status          TEXT NOT NULL,              -- STORYBOARD|RENDERING|COMPOSITING|DONE|FAILED
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE cinema_shots (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES cinema_projects(id) ON DELETE CASCADE,
    seq_order       INTEGER NOT NULL,
    shot_kind       TEXT NOT NULL,              -- ai_cinema|screen_recording|typst_card
    provider_plugin TEXT,                       -- official.vid.veo|kling|runway|luma|wan|higgsfield
    prompt          TEXT,
    hero_frame_id   TEXT REFERENCES media_assets(id),
    end_frame_id    TEXT REFERENCES media_assets(id),
    ref_pack_ids    TEXT NOT NULL DEFAULT '[]', -- JSON array of cinema_ref_packs.id
    camera_json     TEXT,                       -- {moves:["orbit_360"], lens:"anamorphic_40mm", sensor:"35mm", dof:"f/1.8", emotion:"awe"}
    screen_events_path TEXT,                    -- Path to recording.events.jsonl for DRM cursor zoom
    duration_ms     INTEGER NOT NULL,
    rendered_asset_id TEXT REFERENCES media_assets(id),
    est_cost_usd    REAL NOT NULL DEFAULT 0.0,
    status          TEXT NOT NULL               -- DRAFT|PENDING_APPROVAL|RENDERING|DONE|FAILED
);
CREATE INDEX idx_cinema_shots_order ON cinema_shots(project_id, seq_order);

-- 5. Unified Creator API Spend Ledger (Enforced by guards.rs)
CREATE TABLE creator_cost_ledger (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    module          TEXT NOT NULL,              -- social|image_studio|cinema_studio
    provider_plugin TEXT NOT NULL,
    ref_id          TEXT NOT NULL,              -- post_id | image_job_id | shot_id
    cost_usd        REAL NOT NULL,
    billing_month   TEXT NOT NULL,              -- YYYY-MM
    recorded_at     INTEGER NOT NULL
);
CREATE INDEX idx_cost_month ON creator_cost_ledger(billing_month, module);
```

---

## 7. RAM & Resource Budgets (Verified Against 7.2 GiB Host Baseline)

Every module adheres to the **Zero-Idle Law** and **Strict Sequential Cgroup Execution** so an 8 GB Linux laptop never swaps or stutters Hyprland.

| State / Operation | Idle RAM (PSS) | Active / Peak RAM | Execution Isolation | Notes |
| :--- | :---: | :---: | :--- | :--- |
| **All 3 Modules Closed / Daemon Hibernated** | **0.00 MB** | **0.00 MB** | `omarchy-botd.socket` | Verified in `BENCHMARK_REPORT.md` (10.16 ms cold-wake). |
| **Social Hub Active (API publish / calendar)** | **0.00 MB** | **~15–35 MB** (daemon + QML drawer) | Tier 2 shared HTTP/2 pool | Resumable disk streaming for YT/IG/TikTok MP4 uploads (constant ~4 MB buffer). |
| **Image Studio — Cloud API Gen/Edit** | **0.00 MB** | **~20–45 MB** (daemon + QML Canvas) | Tier 2 shared HTTP/2 pool | QML textures released immediately on `Loader.active = false`. |
| **Image Studio — Typst/SVG Carousel/Thumb** | **0.00 MB** | **~40–65 MB** (1–2s transient) | Tier 4 `bwrap` + `MemoryMax=192M` | Runs offline (`--unshare-net`); outputs PNG/PDF and exits. |
| **Image Studio — Local ONNX BG Removal** | **0.00 MB** | **~180–280 MB** (1.5s transient) | Tier 4 `bwrap` + `MemoryMax=512M` | Optional offline mode; reaped immediately after alpha mask write. |
| **Image Studio — Local `sd.cpp` (Opt-In)** | **0.00 MB** | **2.5–6.0 GB** *(hardware-gated)* | Tier 4 `bwrap` + PSI pause | **Auto-disabled on ≤ 8 GB hosts**; enabled only on ≥ 16 GB RAM / ≥ 8 GB VRAM. |
| **Cinema Studio — Cloud Shot Dispatch** | **0.00 MB** | **~20–40 MB** (storyboard + HTTP poll) | Tier 2 shared HTTP/2 pool | Streams finished cloud MP4s straight to disk; zero RAM buffering. |
| **Cinema Hybrid — Local Capture (Phase 4)** | **0.00 MB** | **~65 MB** (`<2%` CPU, 1080p60) | `gpu-screen-recorder` (`h264_vaapi`) | Zero-copy AMD VCN 2.2 / Intel QSV / NVENC capture. |
| **Cinema Hybrid — Sequential Master Export** | **0.00 MB** | **~400–800 MB** (**< 1.0 GB ceiling**) | `systemd-run --scope` (`MemoryMax=1024M`, `Nice=19`, `ionice -c 3`) | Stages run **strictly one-at-a-time**: `auto-editor` → `whisper.cpp` (~250–300 MB) → `FFmpeg` composite + `afftdn`/`loudnorm` (`h264_vaapi`). |

**Global Concurrency & PSI Rules (`guards.rs`):**
- Global heavy-media semaphore = **`1`** (never run `whisper.cpp`, `FFmpeg`, and `auto-editor` concurrently).
- Linux PSI watcher pauses queued local renders whenever `/proc/pressure/memory` reports `full avg10 > 5%`.

---

## 8. Agent Tool Invocation Protocol (End-to-End Autonomous Flow)

Consistent with [PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md) §3.1 (`[context] lazy_load = true`), `omarchy-botd` indexes only short tool keywords (~40 tokens/module) at boot and lazy-loads full JSON schemas only when a user prompt matches.

### 8.1 Registered Agent Tools

| Module | Tool Name | HITL Gate | Description |
| :--- | :--- | :---: | :--- |
| **Social** | `social.draft_post` | Auto | Drafts platform-formatted copy using Brand Voice Memory into `DRAFT`. |
| **Social** | `social.repurpose_video` | Auto (drafts) | Fans 1 master MP4 into 9:16 Short + Typst Carousel + Thread in `PENDING_APPROVAL`. |
| **Social** | `social.schedule_campaign` | **Required** | Triggers `ApprovalCard.qml` showing copy, media thumbs, rate-limit status, & X URL cost. |
| **Image** | `image.generate` / `image.edit` | Cost-gated | Calls selected cloud provider (or gated `sd.cpp`); returns `media_asset_id`. |
| **Image** | `image.render_template` | Auto | Compiles Typst/SVG carousel slides or YouTube thumbnail with Brand Kit. |
| **Cinema** | `cinema.create_storyboard` | Auto | Creates `cinema_projects` + `cinema_shots` with camera/optical presets & ref packs. |
| **Cinema** | `cinema.render_ai_shot` | **Required (>$0.50)** | Dispatches approved Hero Frame + camera rig to Veo/Kling/Runway/Luma/Wan. |
| **Cinema** | `cinema.master_hybrid_video` | Auto | Sequentially composites Screen A-roll + AI B-roll + `whisper.cpp` captions + audio master. |

### 8.2 Example End-to-End Agent Chain (1 Prompt → 3 Modules → 0.00 MB Idle)

**User Prompt:** *"Record my terminal demo on workspace 2, wrap it with a 5-second cinematic dark-neon intro shot using my Founder SoulID, burn captions, make a YouTube thumbnail, and queue an Instagram Reel, YouTube Short, and X thread for tomorrow morning."*

```jsonc
// 1. Capture local workspace 2 via Phase 4 VA-API Screen-Studio (~65 MB)
{"tool": "video.record_workspace", "args": {"workspace": 2, "codec": "h264_vaapi", "capture_drm_cursor": true}}

// 2. Generate Hero Frame in Image Studio (Tier 2 Gemini/Flux plugin, ~0 MB, opaque BYOK)
{"tool": "image.generate", "args": {
  "provider": "official.img.flux", "brand_id": "omarchy-dark", "aspect_ratio": "16:9",
  "prompt": "Minimalist obsidian desk, glowing amber Linux terminal, dramatic rim lighting"
}}

// 3. Create Higgsfield-style AI Cinema intro shot (triggers ApprovalCard with $0.35 cost preview)
{"tool": "cinema.render_ai_shot", "args": {
  "project_id": "proj_01J...", "provider": "official.vid.kling",
  "hero_frame_id": "asset_hero_01", "ref_pack_ids": ["ref_founder_soulid"],
  "camera": {"moves": ["dolly_in", "slow_tilt_up"], "lens": "anamorphic_40mm", "sensor": "35mm_film", "dof": "f/1.8"},
  "duration_ms": 5000
}}

// 4. Master hybrid video sequentially (< 1.0 GB peak RAM: auto-editor -> whisper.cpp -> FFmpeg h264_vaapi)
{"tool": "cinema.master_hybrid_video", "args": {
  "project_id": "proj_01J...", "captions": "whisper_base_q5", "audio_master": "afftdn_loudnorm_r128"
}}

// 5. Render YouTube Thumbnail via Typst/SVG + Brand Kit (~40 MB transient)
{"tool": "image.render_template", "args": {
  "template_id": "yt-thumb-bold", "brand_id": "omarchy-dark",
  "bg_asset_id": "asset_hero_01", "headline": "0.00 MB IDLE AI AGENTS"
}}

// 6. Auto-repurpose to IG Reel + YT Short + X Thread & surface single HITL ApprovalCard
{"tool": "social.repurpose_video", "args": {
  "master_asset_id": "asset_master_mp4", "thumb_asset_id": "asset_yt_thumb",
  "targets": ["instagram_reel", "youtube_short", "x_thread"],
  "schedule_window": "tomorrow 09:00-10:00"
}}
// -> User clicks [ Approve & Schedule ✓ ] on floating ApprovalCard.qml
// -> omarchy-botd persists SCHEDULED rows, arms systemd.timer, and hibernates to 0.00 MB PSS.
```
