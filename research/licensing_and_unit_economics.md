# `omarchy_bot` — Open-Core Licensing, Legal Liability & SaaS Unit Economics

> **Purpose:** Blueprint the exact open-core license split, marketplace legal/liability boundaries, and SaaS pricing & unit economics for `omarchy_bot` (*"`systemd` + Tailscale for local AI agents"*).  
> **Companion Docs:** [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md) · [PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md)  
> **Data Hygiene:** Verified market prices, licenses, and legal rulings are cited inline. Modeled infrastructure costs, conversion rates, and blended COGS assumptions are explicitly tagged **`[ESTIMATE]`**.

---

## Executive Summary (TL;DR Decisions)

1. **License Split (The Tailscale Model, Upgraded):**
   - **`omarchy-botd` core daemon, CLI, socket protocol, UI adapters, & `official.*` plugins:** **Apache-2.0** (OSI-approved permissive + explicit patent grant; zero friction for bottom-up developer adoption and corporate legal teams).
   - **Team/Enterprise Control Plane (`omarchy-cloud`) & Managed OAuth Relay:** **Proprietary Closed-Source SaaS** (with an optional commercially licensed self-hosted binary for air-gapped enterprises).
   - **Why hyperscalers cannot strip-mine it:** `omarchy-botd` runs locally on the user's laptop (`bwrap`/Landlock/cgroups), not in a cloud data center. AWS/GCP cannot resell a local desktop daemon as a managed cloud service; the monetizable moat is the multi-tenant **Fleet Control Plane** (policy-as-code, kill-switch, private registry, SSO/SCIM, compliance audit logs).
2. **Marketplace Legal Shield:**
   - **Hard Core/Community Wall:** Core (`official.*`) ships **100% Official APIs only** — zero scrapers, zero cookie-hijackers, zero CAPTCHA bypasses. Community plugins (`community.*`) are **disabled by default**, contractually excluded from "Omarchy Bot Software" under strict "AS-IS" terms, require explicit `--allow-unverified` / UI risk consent, and are backed by a **DMCA § 512 Agent + Ed25519 Revocation List (`revocations.json.sig`)**.
   - **EU Cyber Resilience Act (CRA) Readiness:** Commercial open-core vendors are **not** exempt from CRA obligations on monetized offerings (vulnerability reporting starts Sept 2026; full compliance Dec 11, 2027). Automated SBOMs, reproducible builds, and the `revocations.json.sig` kill-switch turn CRA compliance into a moat against OpenClaw.
3. **Pricing & Unit Economics:**
   - **Free OSS Local Runtime:** **$0/mo** (~$0.00 COGS; BYOK / `freebuff`).
   - **Pro Creator Tier:** **$19/mo** ($15/mo annual) — Managed OAuth Relay + Pro Local VA-API Video Templates → **~87% Gross Margin** *only if* X API pay-per-use costs (**$0.015/post, $0.20/link-post** after X discontinued its free tier) are capped/BYOK and cloud video APIs (Veo/Kling/Flux at $0.05–$0.75/sec) are strictly **prepaid credit pass-throughs**, never bundled unlimited.
   - **Team & Enterprise Control Plane:** **$18/seat/mo (Team)** and **$30/seat/mo (Enterprise)** — because execution stays local on developer laptops, Control Plane COGS is only **~$1.80–$2.40/seat/mo** `[ESTIMATE]`, yielding **89%–92% Gross Margin** and a clean path to **$1M ARR** (~3,225 B2B seats + 500 Pro) and **$10M ARR** (~30,750 B2B seats + 3,000 Pro).

---

## 1. Open-Core Licensing Comparison & Recommended Split

### 1.1 Real-World Precedents Compared

| License / Model | Real Precedents | OSI Open Source? | Corporate Legal Friction | Hyperscaler Strip-Mine Protection | Developer Contribution Friendliness | Fit for `omarchy_bot` |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- |
| **MIT** | React, VS Code (OSS), many CLIs | Yes | Very Low | None (anyone can fork & sell) | Very High | Good for small plugins/SDKs, lacks explicit patent grant for enterprise core. |
| **Apache-2.0** | Kubernetes, Rust crates, Kafka | Yes | Very Low | None by itself (requires proprietary Control Plane separation) | Very High | **Best for `omarchy-botd` core & `official.*` plugins** (explicit patent grant + retaliation clause). |
| **BSD-3 + Proprietary Control Plane** | **Tailscale** (`tailscaled` client = BSD-3; coordination server = proprietary SaaS) | Client: Yes<br>Server: No | Very Low (client runs freely on corp laptops) | **Very High** (cloud giants can't clone the closed control plane; community Headscale serves homelabs without hurting enterprise ARR) | High (client & integrations) | **Exact structural blueprint for `omarchy_bot`.** |
| **AGPL-3.0** | **Postiz** (`gitroomhq/postiz-app`), **Grafana** (switched from Apache-2.0 + Enterprise dual license) | Yes (Strong Copyleft) | **High** (Google, Meta, and many F500s ban AGPL binaries on employee laptops) | High for *server-side SaaS* (forces network modifiers to open-source), **weak for local desktop daemons** | Medium (deters corporate contributors & commercial embeds) | **Poor for local daemon** — kills bottom-up enterprise adoption on dev laptops without adding meaningful protection. |
| **BSL 1.1** | **HashiCorp / IBM** (Terraform, Vault — switched from MPL-2.0 in Aug 2023; remained BSL 1.1 after IBM's $6.4B acquisition in Feb 2025) | No (Source-Available; converts after 4 yrs) | High (legal review required; triggered CNCF **OpenTofu** fork) | High for server infrastructure | **Low** (heavy community backlash & fork risk) | **Avoid for core** — unnecessary community friction for a local runtime. |
| **FSL 1.1** | **Sentry** (Functional Source License; converts to Apache-2.0/MIT after 2 yrs via DOSP) | No ("Fair Source" / Source-Available) | Medium (clearer than BSL, still requires legal sign-off) | High for hosted SaaS | Medium | **Optional fallback ONLY** if self-hosted Enterprise Control Plane buyers demand source visibility. |
| **Sustainable Use License (SUL)** | **n8n** (permanent source-available; forbids selling as hosted workflow SaaS) | No (never converts to OSI) | Medium-High | High for hosted workflow engines | Medium-Low | **Avoid for core** — permanent non-OSI restrictions hurt dev adoption for a local hypervisor. |

### 1.2 Why `omarchy_bot` Matches Tailscale (Not Postiz, Grafana, or HashiCorp)

A common founder mistake is copying AGPL-3.0 (Grafana/Postiz) or BSL/SUL (HashiCorp/n8n) onto a **local client daemon**. Those licenses were invented to defend **server-side data-center software** (databases, workflow servers, monitoring backends) that AWS could wrap into an RDS/Managed-Service clone overnight.

`omarchy-botd` is fundamentally different:
1. **The runtime lives on the developer's endpoint**, just like `tailscaled` (WireGuard mesh daemon) or Docker Engine. AWS cannot sell "Amazon Managed `omarchy-botd` on your laptop."
2. **Bottom-up adoption requires zero legal friction.** If a senior engineer wants to install `omarchy-botd` on their corporate MacBook or Linux workstation to sandbox Claude Code / `freebuff`, an **Apache-2.0** binary passes automated enterprise license scanners (FOSSA, Snyk, Black Duck) instantly. An AGPL-3.0 or BSL binary triggers a 6-week legal review and gets rejected.
3. **The monetizable value is multi-tenant fleet governance**, not single-user execution. Enterprises do not pay for `bwrap` sandboxing on one laptop — they pay for **centralized policy enforcement, SSO/SCIM, instant fleet kill-switches, private org plugin registries, and tamper-evident compliance audit logs** across 50 to 5,000 developer laptops.
4. **The "Headscale" Effect is a feature, not a bug:** Even if the open-source community eventually builds a clean-room self-hosted control plane (as Headscale did for Tailscale), Tailscale proved that homelab hobbyists self-hosting Headscale were never going to buy a $18–$30/seat/mo enterprise SLA anyway — while the permissive client license drove massive enterprise awareness.

### 1.3 Recommended Exact License Split for `omarchy_bot`

| Component | Repository | Recommended License | Strategic Rationale |
| :--- | :--- | :--- | :--- |
| **`omarchy-botd` Core Daemon, CLI, NDJSON Socket Protocol, & UI Adapters** (Quickshell, GTK4, macOS SwiftUI) | `omarchy-bot/omarchy-bot` (Public) | **Apache-2.0** | Permissive OSI license + explicit patent grant & retaliation clause. Zero corporate friction; maximizes GitHub stars, Linux distro packaging (Arch/AUR, Nix, Fedora), and enterprise laptop installs. |
| **Official First-Party Plugins (`official.*`) & Plugin SDK / WIT Interfaces** | `omarchy-bot/plugins` (Public) | **Apache-2.0** (or **MIT OR Apache-2.0** dual) | Matches Rust ecosystem norms. Lets developers contribute 40-line Tier 1 PTY profiles & Tier 2 HTTP API plugins with zero legal hesitation. |
| **Team & Enterprise Control Plane (`omarchy-cloud`)** — Policy-as-Code Engine, Private Org Registry, Real-Time Kill-Switch Push, Signed Audit Log Aggregator, SSO/SCIM, Vault Broker | `omarchy-bot/control-plane` (Private) | **Proprietary Commercial SaaS** *(optional air-gapped binary under Commercial License, or FSL-1.1-Apache-2.0 if source auditability is demanded)* | Prevents hyperscalers and competitors from cloning the B2B revenue engine. Cleanly separated into a private repo so there is zero license-mixing ambiguity. |
| **Managed OAuth Relay & Pro Video Studio Template Packs** | `omarchy-bot/pro-services` (Private) | **Proprietary / Commercial** | Protects registered OAuth client credentials and monetizes convenience (zero-config OAuth + designer Typst motion packs). |
| **Trademarks & Root Signing Keys** (`omarchy_bot` brand, `VERIFIED` badge, Root Ed25519 registry keys) | Brand Policy | **All Rights Reserved (Trademark Policy)** | Anyone can fork the Apache-2.0 code, but forks cannot use the `omarchy_bot` trademark or sign packages as `official.*` / `VERIFIED` (same model as Mozilla Firefox & Tailscale). |
| **Contributor Governance** | Public Repos | **DCO (Developer Certificate of Origin)** (`Signed-off-by:`) | Avoids CLA friction that deters OSS contributors. Because commercial code lives in a completely separate private repo, you do **not** need a broad CLA to relicense community PRs. |

---

## 2. Legal & Platform Liability Boundaries (Plugin Marketplace)

OpenClaw's 2026 **ClawHavoc** disaster (>1,000 malicious skills on ClawHub deploying infostealers like AMOS/NovaStealer, alongside Snyk's *ToxicSkills* findings and `CVE-2026-25253` *ClawBleed*) proved that an AI agent marketplace without hard architectural and legal walls creates existential enterprise and legal exposure.

### 2.1 Separating Official Verified vs. Community Unverified Plugins

Following the proven legal patterns of **Obsidian** (Restricted Mode + GitHub-manifest indexing + strict exclusion of third-party plugins from "Software") and **Microsoft VS Code Marketplace** (explicitly not a party to third-party publisher licenses + strict "AS-IS" disclaimers), `omarchy_bot` must enforce a **4-layer legal & technical firewall**:

| Legal / Operational Layer | Official Verified (`official.*`) & Verified Partner (`partner.*`) | Community Unverified (`community.*`) & Local Dev (`local.*`) |
| :--- | :--- | :--- |
| **Contractual Status in ToS** | Covered as part of the official Omarchy Bot ecosystem (under Apache-2.0 "AS-IS" warranty disclaimer for OSS; covered by SLA only under paid Enterprise contracts). | **Explicitly excluded** from the definition of "Omarchy Bot Software." Licensed directly between the third-party publisher and the end user. |
| **Default Runtime State** | Enabled by default; standard least-privilege sandbox (`bwrap` + Landlock + Opaque Secret Injection). | **Disabled by default** (Obsidian "Restricted Mode" pattern). Requires explicit `--allow-unverified` CLI flag or unchecked UI risk-acceptance checkbox. |
| **Hosting & Distribution** | Signed `.obpkg` built reproducibly in Omarchy CI and hosted on first-party CDN. | **Index-only or pass-through mirror** with mandatory publisher Ed25519 signature; zero install-time hooks (`postinstall` banned). |
| **Intermediary Liability Shields (US)** | First-party code (no § 230 shield — therefore strictly audited & 100% official APIs only). | Protected by **CDA Section 230** (do not author, edit, or endorse community plugin code) and **DMCA Section 512 Safe Harbor** (register DMCA Agent with U.S. Copyright Office for $6 + enforce expeditious takedown via `revocations.json.sig`). |
| **Publisher Agreement** | Internal security review / Partner Audit Agreement. | Mandatory Publisher Terms banning malware, obfuscated code, hidden prompt injections, unauthorized telemetry, self-updating mechanisms, and CAPTCHA bypassing — granting Omarchy unilateral right to revoke keys via `revocations.json.sig`. |

### 2.2 Navigating X / LinkedIn Terms of Service & CFAA Precedents

Recent landmark U.S. court rulings draw a **razor-sharp legal line** that directly dictates what `omarchy_bot` can and cannot ship:

1. **Logged-Out Public Scraping (Narrow CFAA Shield):**
   - *hiQ Labs v. LinkedIn* (9th Cir., 2022) and *Van Buren v. United States* (SCOTUS, 2021) established that violating a website's Terms of Service alone is **not** a federal CFAA hacking crime when accessing public pages without bypassing authentication barriers.
   - *Meta Platforms, Inc. v. Bright Data Ltd.* (N.D. Cal., Jan 2024) granted summary judgment for Bright Data, ruling that Meta's ToS bound active logged-in users and **did not bar logged-out scraping** of public data; Meta subsequently dropped the suit.
   - *X Corp. v. Bright Data Ltd.* (N.D. Cal., 2024–2026) saw X's initial complaint dismissed in May 2024 on copyright preemption grounds, though X amended claims and litigation continued into 2025–2026.
2. **Logged-In Browser Automation (HIGH LEGAL & BAN RISK):**
   - **Critical Distinction:** Social posting, DMing, and authenticated scraping happen **behind a login wall** using an active user account bound by X's and LinkedIn's Terms of Service.
   - Courts have **not** immunized logged-in browser automation from **state-law breach of contract** (against the user), **account suspension**, or **tortious interference with contract** (against a commercial vendor that builds, markets, or profits from tools designed to induce users to breach platform ToS).

**Mandatory Legal Rules for `omarchy_bot`:**
- **Rule 1 (Zero Scrapers in Core):** `official.*` plugins MUST use **100% official documented APIs** (X Official API, LinkedIn Official Posts API, Bluesky ATProto, Mastodon, GitHub, Slack, Notion). Never ship DOM scrapers, session-cookie stealers, or headless browser posters in `official.*` or Pro marketing.
- **Rule 2 (Strict Community Isolation for Browser Fallbacks):** If independent community contributors publish opt-in browser fallbacks (e.g., `community.browser.linkedin-fallback`), they must:
  - Carry `tos_risk = "user-accepted-automation"` triggering a red `ToS RISK` badge and unchecked user acknowledgment.
  - Enforce `hard_stop_on_captcha = true` (never auto-solve CAPTCHAs or anti-bot challenges, which also avoids DMCA § 1201 anti-circumvention claims).
  - Run in isolated dedicated profiles (never touching the user's real `~/.mozilla` or Chrome cookies) with mandatory HITL approval on every action (`require_approval_for = ["*"]`).
- **Rule 3 (1-Click Enterprise Block):** The Team/Enterprise Control Plane lets CISOs enforce `allow_tiers = ["official", "org"]` and `allow_tos_risk = "none"`, guaranteeing zero shadow-IT ToS exposure on corporate fleets.

### 2.3 EU Cyber Resilience Act (CRA) & Supply-Chain Liability (2026–2027)

The **EU Cyber Resilience Act (Regulation (EU) 2024/2847)** entered into force Dec 10, 2024, with **mandatory 24-hour actively-exploited vulnerability reporting beginning September 2026** and **full compliance on December 11, 2027** (fines up to €15M or 2.5% of global turnover).
- **The Open-Core Trap:** While non-monetized volunteer FOSS is exempt, European Commission guidance clarifies that **commercial open-core companies are NOT exempt** for monetized products (and commercialized editions carry full manufacturer compliance duties: SBOMs, vulnerability handling, timely security patches).
- **Turning CRA into a Moat:** `omarchy_bot`'s existing security architecture ([PLUGIN_MARKETPLACE.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/docs/PLUGIN_MARKETPLACE.md)) already solves the hardest CRA requirements out of the box:
  1. Generate CycloneDX/SPDX SBOMs automatically in Rust CI (`cargo-auditable`).
  2. Maintain a documented CVD (Coordinated Vulnerability Disclosure) policy (`SECURITY.md`).
  3. Use the **Ed25519 Signed Revocation List (`revocations.json.sig`)** as an instant kill-switch for compromised binaries or plugins — something OpenClaw and unmanaged MCP ecosystems lack entirely.
  4. Explicitly document in ToS/EULA that user-installed `community.*` plugins are independent third-party software outside Omarchy's "product with digital elements."

---

## 3. Pricing & SaaS Unit Economics

### 3.1 Verified Real-World API & SaaS Benchmarks (2026)

#### A. Media & Social API Costs (Relevant to Pro Creator Tier)

| API Provider / Service | Verified 2026 Pricing | Unit Economics Impact on `omarchy_bot` |
| :--- | :--- | :--- |
| **X (Twitter) API** *(Pay-Per-Use; Free/Basic/Pro discontinued for new devs)* | • Plain post: **$0.015 / post**<br>• **Post with URL/link: $0.20 / post**<br>• Post read: **$0.005 / read**<br>• Owned read: **$0.001 / read** | **Major COGS trap if uncapped.** 200 link-posts/mo = **$40/mo** in raw X API fees alone. Must cap included X quota on Managed OAuth Relay or allow BYOK X credits. |
| **LinkedIn / Bluesky / Mastodon / GitHub / Slack / Notion APIs** | **$0.00** per standard post/API call (official OAuth rate limits apply) | **Zero marginal COGS** for Managed OAuth Relay. |
| **Google Veo 3.1 API** (Vertex AI / Gemini API) | • Lite: **$0.05/s (720p)**, **$0.08/s (1080p)**<br>• Fast: **$0.10/s (720p)**, **$0.12/s (1080p)**, **$0.30/s (4K)**<br>• Standard Quality: **$0.40–$0.75/sec** ($3.20–$6.00 per 8s clip) | **Never bundle unlimited.** Must be BYOK or prepaid credit pass-through. |
| **Kling AI API** (2.5 Turbo / 3.0) | • 2.5 Turbo: **~$0.06–$0.07/sec** (~$0.31–$0.35 per 5s)<br>• 3.0 Standard: **$0.084/s** (silent) – **$0.126/s** (audio)<br>• 3.0 Pro: **$0.112/s** (silent) – **$0.168/s** (audio)<br>• Master: **$0.34–$0.55+/sec** | Same: strictly BYOK or prepaid credit pass-through. |
| **Black Forest Labs (FLUX)** | • Image Fast/Klein: **$0.008–$0.015 / img**<br>• Image Pro/Ultra: **$0.11–$0.17 / img**<br>• FLUX 3/3.1 Video (FHD): **$0.11–$0.24 / sec** | Low cost for thumbnails/images; high cost for video. Pass-through or small capped thumbnail quota. |
| **Whisper Speech-to-Text** | • Local `whisper.cpp` (default in `omarchy_bot`): **$0.00 / hr**<br>• Groq Whisper Large v3 / Turbo: **$0.04 / audio hr** ($0.00066/min)<br>• OpenAI `whisper-1`: **$0.36 / audio hr** ($0.006/min) | Local `whisper.cpp` = $0 COGS; Groq cloud fallback is negligible ($0.20 for 5 hrs/mo). |

#### B. B2B Developer Infrastructure & Governance Benchmarks (Relevant to Team/Enterprise Tier)

| Competitor / Comp | Verified Pricing Model (2026) | Positioning Parallel to `omarchy_bot` |
| :--- | :--- | :--- |
| **Tailscale** | Personal **$0** (up to 6 users) · Standard **$8/user/mo** · Premium **$18/user/mo** · Enterprise custom | Identical open-core split (BSD-3 local daemon + proprietary control plane). |
| **Docker** | Personal **$0** · Team **$15/user/mo** (annual) · Business **$24/user/mo** (annual; SAML SSO, SCIM, Hardened Desktop) | Local developer runtime governed centrally by IT/Security. |
| **Snyk** | Free **$0** · Team **$25/dev/mo** · Enterprise custom | Developer security & supply-chain governance priced per active developer seat. |
| **Teleport** | Community **$0** (self-hosted) · Enterprise custom annual contracts (5-figure+ entry minimums) | Infrastructure identity & audit logging for privileged access. |
| **Formal** ($35M Series A, a16z/YC) | Enterprise custom (usage/endpoint-based; low-to-mid 5-figure pilots scaling to 6-figure ARR) | Network-layer security proxy for AI agents & data governance (complementary to `omarchy_bot`'s local OS hypervisor). |
| **Postiz Cloud** | Standard **$29/mo** ($23/mo annual, 5 channels) · Team **$39/mo** · Pro **$49/mo** | Validates willingness-to-pay for Managed OAuth convenience (eliminating social developer app setup). |

---

### 3.2 Tier-by-Tier Unit Economics Model

#### Tier 1: Free OSS Local Runtime (`Apache-2.0`)
- **Price:** **$0 / month**
- **Included:** Full `omarchy-botd` Rust hypervisor, `bwrap`+Landlock+cgroups sandbox, PTY supervision (`freebuff`, Claude Code, Codex), local VA-API Video Studio + `whisper.cpp`, all `official.*` plugins (BYOK), and public registry access.
- **COGS per Active User:** **~$0.001 / user / mo** `[ESTIMATE]` (GitHub Releases / Cloudflare R2 binary egress + <10 KB `revocations.json.sig` cached at CDN edge; zero LLM or API relay traffic touches our servers).
- **Gross Margin:** **N/A ($0 COGS distribution engine)** — drives zero-CAC bottom-up adoption into engineering teams.

#### Tier 2: Pro Creator Tier (**$19/mo** monthly · **$15/mo** annual · **$17/mo** blended ARPU `[ESTIMATE]`)
- **Included:**
  - **Zero-Config Managed OAuth Relay** for LinkedIn, Bluesky, Mastodon, GitHub, Notion, Slack, YouTube ($0 upstream API cost) + **Fair-Use X API Relay Quota** (e.g., up to 100 standard posts or 15 link-posts/mo; hard-capped at $4.50/mo wholesale X cost, with 1-click BYOK X key fallback for heavy posters).
  - **Pro Local VA-API Video Studio Template Packs** (Typst motion intros, branded lower-thirds, multi-aspect presets — 100% locally rendered = **$0.00 compute COGS**).
  - **Cloud Whisper Fallback** (up to 5 hrs/mo via Groq @ $0.04/hr for low-spec laptops).
  - **Cloud AI Video/Image Generation (Veo / Kling / Flux):** **NOT bundled unlimited.** Offered strictly as **BYOK ($0 COGS)** or **Prepaid Credit Packs** (e.g., $20 pack = $16 raw API cost + $4 platform margin = **20% GM on pass-through**).

| Pro Creator Line Item (Monthly, Blended ARPU = $17.00) | Typical User `[ESTIMATE]` | Heavy X User (At Hard Cap) | Anti-Pattern (If Bundling 20× 8s Veo Clips) |
| :--- | :---: | :---: | :---: |
| **Gross Revenue (Blended ARPU)** | **$17.00** | **$17.00** | **$17.00** |
| Managed OAuth Relay Infra (Workers/Fly + KMS) `[ESTIMATE]` | -$0.15 | -$0.15 | -$0.15 |
| Stripe Processing (2.9% + $0.30) | -$0.79 | -$0.79 | -$0.79 |
| X API Pay-Per-Use Relay (40% active X users × $2.50 avg; cap $4.50) `[ESTIMATE]` | -$1.00 | -$4.50 | -$1.00 |
| Groq Whisper Fallback (5 hrs/mo @ $0.04/hr) | -$0.20 | -$0.20 | -$0.20 |
| Cloud Video API (Veo 3.1 Standard 20× 8s @ $0.40/s) | $0.00 (Local / Pass-thru) | $0.00 (Local / Pass-thru) | **-$64.00** |
| **Total COGS** | **$2.14** | **$5.64** | **$66.14** |
| **Gross Profit / User / Mo** | **$14.86** | **$11.36** | **-$49.14** |
| **Gross Margin (%)** | **87.4%** | **66.8%** | **-289.1% (Bankrupt)** |

> **Key Takeaway:** Keeping Video Studio **100% locally hardware-accelerated (VA-API)** and capping X API relay exposure protects an **~87% gross margin** on Pro Creator, while prepaid credit packs turn Veo/Kling/Flux into a zero-risk incremental revenue stream.

#### Tier 3: Team & Enterprise Control Plane (Core YC Revenue Engine)
- **Pricing:**
  - **Team Control Plane:** **$18 / seat / mo** (billed annually; $22/mo monthly) — benchmarks squarely between Docker Team ($15) and Tailscale Premium ($18) / Docker Business ($24).
    - *Includes:* Private Org Plugin Registry, Policy-as-Code Fleet Rules (`allow_tiers = ["official", "org"]`, `allow_tos_risk = "none"`), Instant Fleet Kill-Switch push, 90-day Signed Audit Logs, OIDC SSO.
  - **Enterprise Governance:** **$30 / seat / mo** (annual contract, 25-seat minimum = $9,000/yr ACV floor) — benchmarks competitively against Docker Business ($24) + Snyk Team ($25) + Formal (5-figure+ enterprise).
    - *Includes:* SAML SSO + SCIM, HashiCorp Vault / 1Password / AWS Secrets Manager brokering, 1-year+ SIEM streaming (Datadog/Splunk/S3), CRA/SOC2 compliance export bundles, SLA, and optional VPC/Air-Gapped self-hosted Control Plane binary.

| B2B Control Plane Line Item (Per Seat / Month) | Team ($18/seat) `[ESTIMATE]` | Enterprise ($30/seat) `[ESTIMATE]` | Blended B2B ($22/seat) `[ESTIMATE]` |
| :--- | :---: | :---: | :---: |
| **Gross Revenue / Seat / Mo** | **$18.00** | **$30.00** | **$22.00** |
| Control Plane Compute & DB (Policy sync, kill-switch, metadata) | -$0.35 | -$0.50 | -$0.40 |
| Audit Log Storage & Private Registry Egress (~10–25 MB/seat/mo) | -$0.25 | -$0.60 | -$0.40 |
| Billing / Payment Processing (Stripe/ACH blended ~1.8% annual) | -$0.32 | -$0.54 | -$0.40 |
| Dedicated Support / DevOps COGS Allocation (at scale) | -$0.60 | -$1.10 | -$0.80 |
| **Total COGS / Seat / Mo** | **$1.52** | **$2.74** | **$2.00** |
| **Gross Profit / Seat / Mo** | **$16.48** | **$27.26** | **$20.00** |
| **Gross Margin (%)** | **91.6%** | **90.9%** | **90.9%** |

> **Why Gross Margin Exceeds 90%:** Exactly like Tailscale, **all heavy compute (agent execution, `bwrap` sandboxing, LLM calls, video encoding) runs on the customer's own endpoints.** The Control Plane only moves kilobytes of JSON policy, Ed25519 signatures, and structured audit events.

---

### 3.3 ARR Path to $1M and $10M ARR `[ESTIMATE / MODELED]`

#### Milestone 1: $1M ARR (Seed → Series A Readiness, Target: Months 12–18)
| Segment | Customers | Avg Seats / Org | Price / Unit / Mo | Monthly Revenue (MRR) | Annualized (ARR) | Gross Margin |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **Pro Creator** | 500 | 1 | $17 (blended) | $8,500 | $102,000 | ~87.4% |
| **Team Control Plane** | 120 orgs | 15 seats | $18 / seat | $32,400 | $388,800 | ~91.6% |
| **Enterprise Governance** | 15 orgs | 95 seats | $30 / seat | $42,750 | $513,000 | ~90.9% |
| **Total** | **635** | **3,225 B2B seats** | — | **$83,650** | **$1,003,800** | **~90.8% blended** |

- **Bottom-Up Funnel Requirement `[ESTIMATE]`:** At a conservative **3% paid seat conversion** from active open-source developer installs (typical devtool PLG range is 2%–5%), 3,225 paid B2B seats requires **~107,500 active OSS developers** — *or significantly fewer* (~25,000–40,000 active OSS devs) when paired with founder-led CISO/VP-Eng outbound targeting companies that already have shadow OpenClaw/Claude Code usage on corporate laptops.

#### Milestone 2: $10M ARR (Series B Scale, Target: Months 30–48)
| Segment | Customers | Avg Seats / Org | Price / Unit / Mo | Monthly Revenue (MRR) | Annualized (ARR) | Gross Margin |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **Pro Creator** | 3,000 | 1 | $17 (blended) | $51,000 | $612,000 | ~87.4% |
| **Team Control Plane** | 450 orgs | 25 seats | $18 / seat | $202,500 | $2,430,000 | ~91.6% |
| **Enterprise Governance** | 130 orgs | 150 seats | $30 / seat | $585,000 | $7,020,000 | ~90.9% |
| **Verified Partner Program** *(Phase 2)* | 20 SaaS vendors | — | $15k/yr audit + listing | $25,000 | $300,000 | ~80.0% |
| **Total** | **3,600** | **30,750 B2B seats** | — | **$863,500** | **$10,362,000** | **~90.5% blended** |

- **Critical GTM Dependency:** Reaching $10M ARR requires the **90-day macOS port** (`launchd` + Seatbelt + SwiftUI HUD) outlined in [YC_STARTUP_BLUEPRINT.md](file:///home/abullah/Documents/agent-lean/omarchy_bots/YC_STARTUP_BLUEPRINT.md), because >70% of 50–500-person engineering orgs run macOS fleets alongside Linux CI/workstations.

---

## 4. Sources & Verification Ledger

- **Open-Core Licensing Precedents:**
  - Tailscale BSD-3 client + proprietary control plane & Headscale ecosystem: `tailscale.com`, `github.com/tailscale/tailscale`.
  - Sentry Functional Source License (FSL 1.1, 2-year DOSP): `sentry.io`, `infoq.com`, `pocoo.org`.
  - HashiCorp BSL 1.1 (Aug 2023), OpenTofu CNCF fork (MPL-2.0), and IBM $6.4B acquisition (Feb 27, 2025, retaining BSL 1.1): `ibm.com`, `siliconangle.com`, `cloudaqube.com`.
  - Postiz AGPL-3.0 (`gitroomhq/postiz-app`) & Cloud pricing ($29–$99/mo): `github.com/gitroomhq/postiz-app`.
  - Grafana AGPL-3.0 + Enterprise dual licensing & n8n Sustainable Use License (SUL): `choosealicense.com`, `agentsql.com`.
- **Legal & Marketplace Liability Precedents:**
  - *hiQ Labs v. LinkedIn* (9th Cir., 2022), *Van Buren v. United States* (SCOTUS, 2021), *Meta v. Bright Data* (N.D. Cal., Jan 2024 summary judgment), *X Corp. v. Bright Data* (N.D. Cal., 2024–2026): `cooley.com`, `quinnemanuel.com`, `skadden.com`, `ericgoldman.org`, `govinfo.gov`.
  - Plugin marketplace terms, Restricted Mode, DMCA § 512, CDA § 230: `obsidian.md`, `visualstudio.com`, `vsassets.io`.
  - OpenClaw *ClawHavoc* (>1,000 malicious skills), Snyk *ToxicSkills*, `CVE-2026-25253` (*ClawBleed*): `cloudsecurityalliance.org`, `paloaltonetworks.com`, `sentinelone.com`, `snyk.io`.
  - EU Cyber Resilience Act (Regulation (EU) 2024/2847 — Sept 2026 vulnerability reporting, Dec 11, 2027 full compliance, commercial open-core scope): `europa.eu`, `openssf.org`, `herodevs.com`, `cra-toolkit.com`.
- **API & SaaS Pricing Benchmarks (2026):**
  - Google Veo 3.1 API ($0.05–$0.75/sec): `cloudzero.com`, `litellm.ai`, `kie.ai`.
  - Kling AI API ($0.06–$0.55/sec): `kling.ai`, `trezalabs.com`, `renderful.ai`.
  - Black Forest Labs FLUX API ($0.008–$0.17/img; $0.06–$0.41/sec video): `bfl.ai`, `bfl.ml`.
  - X API Pay-Per-Use ($0.015/post, $0.20/link-post, $0.005/read, free tier discontinued): `upload-post.com`, `lobstr.io`, `postproxy.dev`, `opentweet.io`.
  - Whisper API (OpenAI $0.36/hr vs. Groq $0.04/hr): `groq.com`, `cartesia.ai`, `myaitoken.io`.
  - B2B SaaS Comps: Tailscale ($0/$8/$18/user/mo), Docker ($0/$15/$24/user/mo), Snyk ($0/$25/dev/mo), Teleport (custom enterprise), Formal ($35M Series A, enterprise security proxy): `docker.com`, `snyk.io`, `goteleport.com`, `formal.ai`, `pulse2.com`.
