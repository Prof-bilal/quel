# Quel — Commercialization Research Notes (Historical)

> **Status for grant reviewers:** this file is **historical research / planning notes**.
> It is **not** Quel's current license policy.
>
> **Current licensing (authoritative):**
> - **Quel** (this repo: runtime, TUI, orchestration, tests) is **AGPL-3.0-only**.
> - **[Warden](https://github.com/Prof-bilal/Warden)** is **MIT**.
> - All core runtime, TUI, sandboxing integration, and testing features are open source with **no paywalled core**.
> - Any commercial license is an **optional enterprise AGPL exception** for organizations that cannot comply with AGPL-3.0 — it does not unlock closed core features.
>
> See the License section in [README.md](../README.md).

> **Synthesis of 2 Deep-Research Tracks** (Open-Source Base Repo & License Audit · One-Time Payment Pricing & 2026 Market Viability). Kept for internal planning context only.

---

## 1. Historical note: permissive base-repo research

### Legal Reality Check (research context only)
Permissive licenses such as **MIT** and **Apache-2.0** legally permit forking and commercial redistribution under their terms. **Quel itself is AGPL-3.0-only**; do not treat the tables below as Quel's license. If redistributing third-party MIT/Apache code you must still:
1. Preserve upstream copyright + `LICENSE` text (and any `NOTICE` file for Apache-2.0) in distributed artifacts.
2. Mark modified Apache-2.0 files (brief header/changelog note).
3. Never use upstream trademarks/logos to imply endorsement.

### License & Bloat Traps to AVOID
| Repo | Why Disqualified |
|---|---|
| **Cherry Studio** (`CherryHQ/cherry-studio`) | **AGPL-3.0 copyleft** (forbids closed-source commercial derivatives) + Electron bloat (150–400 MB) |
| **Khoj** (`khoj-ai/khoj`) | **AGPL-3.0 copyleft** + heavy Python/Django stack |
| **LobeChat** (`lobehub/lobe-chat`) | **LobeHub Community License** (non-OSI; restricts commercial derivative products) |
| **OpenFang** (`RightNow-AI/openfang`) | **Archived / read-only** (community migrated to ZeroClaw) |
| **OpenClaw / Paperclip / AnythingLLM / LibreChat** | MIT, **but** Node/Electron/Postgres/Docker stack (150 MB–2 GB+ idle) destroys Quel's 8 GB laptop & native UI moat |

### Top Permissive Rust Candidates Compared
| Repo | Verified License | Stars / Health | RAM / Binary | Verdict |
|---|---|---|---|---|
| **[`zeroclaw-labs/zeroclaw`](https://github.com/zeroclaw-labs/zeroclaw)** | **MIT OR Apache-2.0** | ~33.8k+ · Very active | `<5 MB` RAM · `3.4–8.8 MB` bin · `<10 ms` boot | **#1 WINNER (Best Daemon Foundation).** Modular Rust workspace (`zeroclaw-api` traits), 30–70+ LLM providers, 10+ chat channels, SQLite, **Linux `bwrap` sandbox**, approval gates, SubAgents, encrypted secrets, WASM plugins. |
| **[`nearai/ironclaw`](https://github.com/nearai/ironclaw)** | **MIT OR Apache-2.0** | ~12.7k+ · Active | `~7.5 MB` RAM · `~4.4 MB` bin | **Best Security Reference.** Cherry-pick its AES-256-GCM zero-exposure credential proxy & DLP leak scanner. |
| **[`0xPlaygrounds/rig`](https://github.com/0xPlaygrounds/rig)** (`rig-core`) | **MIT** | ~9.4k+ · Very active | Library (`+2–5 MB`) | **Best Pure-Crate Fallback** if MVP v0.1 skips 10+ chat channels and wants zero inherited runtime code. |
| **[`aaif-goose/goose`](https://github.com/aaif-goose/goose)** | **Apache-2.0** | ~34k–57k+ · Active | Rust core lean / Electron UI 150–300+ MB | Good MCP reference, but Electron UI is wrong for Quel. |

### Decisive #1 Starting Strategy (Hybrid)
1. **Daemon / Runtime Core:** Fork/vendor **`zeroclaw-labs/zeroclaw`** (choose **Apache-2.0** for the explicit patent grant) and implement Quel's proprietary moats (`quel-mind`, `quel-vault`, `quel-qlesson`, `quel-security-lab`, `quel-rea`) as **separate private Rust crates** against `zeroclaw-api` traits.
2. **UI Layer:** **Do NOT fork any Electron/Web UI.** Keep your existing native Rust `egui` UI in [`quel/ui`](file:///home/abullah/Documents/agent-lean/quel/ui) (with `Alive` / `Low` `execve` dual-mode architecture → `15–22 MiB` Low Mode).
3. **Supporting MIT/Apache-2.0 Crates:** `rmcp` ([`modelcontextprotocol/rust-sdk`](https://github.com/modelcontextprotocol/rust-sdk)), `portable-pty`, `tree-sitter`, `ed25519-dalek`.

---

## 2. One-Time Payment Commercialization Strategy ($10 / $20 vs. $49–$99)

### Verified 2024–2026 Indie One-Time / BYOK Revenue Benchmarks
| Product | Model | Reported Scale |
|---|---|---|
| **TypingMind** (Tony Dinh) | $19 early bird → $39–$79 one-time individual + later B2B Teams | **$1.6M+ ARR** (~$130K–$160K/mo) |
| **BoltAI** (Daniel Nguyen) | **$79 / $99 / $199** perpetual + 1 yr updates (optional ~40%-off renewal) | **$15K–$30K/mo solo** (7,000+ paid users) |
| **Screen Studio** | Launched **$89–$229** one-time + 1 yr updates | Peaked **~$100K/mo** during one-time phase |
| **TablePlus** | Free tier (2-tab cap) + **$99 / $129** perpetual + 1 yr updates | **100,000+ active devs** |

### Why $10–$20 One-Time Is a Trap
1. **Cheap-Wrapper Signal:** In developer tooling, `$10–$15` signals an abandoned weekend wrapper. Senior devs trust `$49–$89` *more* because it signals ongoing maintenance.
2. **Fee Erosion:** On Polar.sh / Paddle (`5% + $0.50`), fees eat **10%–11.5%** at `$10` vs. **5.6%–7.5%** at `$49–$79`.
3. **Brutal Volume Math for $10K/mo:** At `$10` (`~$8.90` net), you need **1,124 brand-new buyers every month** (13,488/yr). At `$59–$89` blended (`~$60–$81` net), you need only **125–167 buyers/month** (~4–6/day).
4. **How to Capture $19–$24 Buyers Without Breaking Your Anchor:** Keep Tier-1 pricing (US/EU/UK/AU/JP) at `$49–$89`, and enable **auto-PPP via ParityDeals** (40–65% off in India, LATAM, SEA, Eastern Europe → `$19–$24`).

### Recommended Launch Pricing Table ("Pay Once, Own Forever + 1 Year of Updates")
| Tier | Early Bird (First 200) | Standard (Tier-1) | Auto-PPP (Emerging) | Included |
|---|---:|---:|---:|---|
| **Free / OSS Core** | **$0** | **$0** | **$0** | AGPL-3.0-only Quel core (TUI/runtime/tests) + MIT Warden sandbox, BYOK |
| **Personal** (1–2 Devices) | **$29** | **$49** | **$19–$24** | Native macOS/Win/Linux app (`Alive`/`Low`), unlimited `.qlesson`s, Quel Mind, Docs Vault, 1 yr updates (optional `$24/yr` renewal) |
| **Pro** (3 Devices) | **$59** | **$89** | **$35–$45** | Everything in Personal + REA Tab, Adversarial Security Lab, UI/Backend Rater, Video Studio, 1 yr updates (optional `$39/yr` renewal) |
| **Founder Lifetime** | **$149** *(100 cap)* | **$199** | **$79–$99** | Pro + **lifetime updates** + 5 devices *(anchors `$49/$89` + early cash injection)* |
| **Team Pack** (5 Seats) | — | **$299** | — | 5 Pro seats + shared org `.qlesson` repo + commercial invoice |

### Revenue Milestones (at 2.5% Landing-Page Conversion, ~$60–$80 Net ARPU)
- **$1,000 (Validation):** **13–17 sales** (~520–680 targeted visitors) — achievable Launch Week 1.
- **$10,000:** **125–167 sales** (~5,000–6,700 visitors) — Show HN front page + Product Hunt + 2–3 dev YouTubers.
- **$50,000:** **625–834 sales** (~25k–33k visitors) — macOS + Windows live + 30% affiliate program + Setapp + Team packs.

### Payments & Offline-Friendly Licensing Stack (2026)
- **Merchant of Record:** Use **[Polar.sh](https://polar.sh)** (`5% + 50¢`, dev-first, native license keys) for launch, or **Paddle** for B2B/Team invoicing. **DO NOT use Lemon Squeezy** (acquired by Stripe, closed to new stores, shutting down March 31, 2027) and avoid Gumroad (`~13%+` effective fees).
- **Zero-DRM Offline Licensing (`ed25519-dalek`):** Sign license JSON (`{license_id, email, tier, max_devices, updates_until}`) with Ed25519 on purchase webhook; verify 100% offline in Rust (`<1 ms`). Check `BINARY_BUILD_DATE <= license.updates_until` (embedded via `build.rs`) so versions built within their 1-year window work **forever offline** and cannot be spoofed by system clock changes.

---

## 3. Brutally Honest Verdict: Can You Sell It in This Crowded 2026 Market?

**YES — if you sell an ROI Machine; NO — if you sell a chat wrapper or launch Linux-only.**

- **Why It Can Win:** 2026 developers are drowning in **$80–$150/mo AI Subscription Fatigue** (Claude + ChatGPT + Cursor + Raycast + Lindy). Pitching *"Pay $49 once → bring your own DeepSeek/Claude/Ollama key → compile repeated agent tasks into `$0.004` `.qlesson`s + `$0.03` security/UI checks → pays for itself in Week 1"* is a direct anti-subscription wedge.
- **The 3 Fatal Killers to Avoid:**
  1. **Launching Linux-Only:** 85%+ of indie buyers who pay `$49–$99` one-time are on **macOS** (and Windows). Linux is your hacker credibility + OSS funnel; **ship a notarized macOS `.dmg` before your paid launch** (your Rust core is ~75–82% shared).
  2. **No 60-Second Split-Screen Shock Demo:** Show real API cost + RAM side-by-side (*Generic Agent: 45s, 800 MB, `$0.42`* vs. *Quel compiled `.qlesson` + Taste Graph: 1.4s, `<25 MB` Low Mode, `$0.004`*).
  3. **Marketing as a "ChatGPT / OpenClaw UI":** TypingMind/BoltAI already own BYOK chat. Market Quel strictly as **"The Self-Compiling Local Agent That Learns Your Taste & Works While You Sleep — Pay Once, Own Forever."**
