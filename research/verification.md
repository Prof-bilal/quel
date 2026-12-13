# Verification round (15 claims)

**Method and limit.** The only tool was `search_web`. It returns grounded summaries with opaque `vertexaisearch` redirect URLs, not page text. A "quote" below is the summary's wording, and the "URL" is the cited source domain.
- VERIFIED means a specific, consistent claim attributed to a primary or credible source domain.
- It does not mean I opened the page. Treat money and ToS claims as "confirmed by summary" until someone opens the primary page.

| # | Claim (report) | Status | Evidence |
|---|---|---|---|
| 1 | Browser Use: $17M seed led by Felicis, YC and PG in (market, yc_funding) | **VERIFIED** | techcrunch.com, browser-use.com: "raised a $17 million seed funding round led by Felicis Ventures ... participation from A Capital, Nexus Venture Partners, Y Combinator (W25), Paul Graham, Liquid2, SV Angel". |
| 2 | Skyvern: S23, about $2.7M seed (yc_funding) | **VERIFIED** | skyvern.com, ycombinator.com, pitchbook.com: "YC Summer 2023 (S23) ... $2.7 million seed round ... Y Combinator, Sixty Degree Capital, Unpopular Ventures". |
| 3 | Browserbase: $40M Series B, about $67.5M total, Notable Capital lead (market) | **VERIFIED** | sourcery.vc, taskade.com, settervc.com: "$40 million Series B led by Notable Capital at a $300 million post-money valuation ... total ~ $67.5 million". Also adds Kleiner Perkins and CRV. **Batch not confirmed:** the W24 claim in yc_funding is still unverified. |
| 4 | YC 2026 RFS includes "software for agents" (yc_funding) | **VERIFIED (partly)** | substack, ycroaster.com: "'Software for Agents' ... Summer 2026 RFS, written by Aaron Epstein ... 'Make Something Agents Want'". It calls for machine-readable interfaces (APIs, MCP, CLIs) plus agent identity, permissions, rate limiting and execution tracking. The other listed RFS themes (swarms, AI-native agencies, physical OS, and so on) are **STILL UNVERIFIED**. |
| 5 | OpenClaw RAM and OOM complaints (demand_wedge) | **VERIFIED** | github.com issues #45064, #45440, #41778 (v2026.3.7–3.12 heap OOM on idle), #51097, #63643, #71234 (sessions.json bloat, "15–20MB per hour"), #5966 (512MB container OOM, ~550MB+ baseline). Reports said "OOM after updates and creep". This is confirmed and more specific. |
| 6 | OpenClaw token burn from a 30-minute heartbeat loading full history (demand_wedge) | **VERIFIED** | reddit.com (r/openclaw, r/ClaudeCode): "heartbeat check every 30 minutes (48 times a day) ... loads system prompt, tool definitions, MEMORY.md, and entire accumulated session history ... millions of cached read tokens". Fixes: a cheap or local model for the heartbeat, and pruning sessions. |
| 7 | OpenClaw security: sandbox escape, prompt injection, "micro-VM" advice (demand_wedge) | **VERIFIED (modified)** | crowdstrike.com, imperva.com, snyk.io, giskard.ai, cisco.com, bitsight.com: tens of thousands of instances exposed to the internet (SecurityScorecard), indirect prompt injection, and Snyk's "ToxicSkills" audit of malicious community skills. NanoClaw exists for container or micro-VM isolation. The specific "sandbox escape thread" was not found, and the better-evidenced risks are **exposure, injection and the skills supply chain**. |
| 8 | Buffer about $5–6 per channel per month (market) | **VERIFIED** | buffer.com: Essentials is "$6 per channel/month monthly, $5 billed yearly (channels 1–10), tiers down to $1 at 51+". The free tier of 3 channels was **not rechecked**. |
| 9 | Publer about $10–12 per month (demand_wedge) | **CONTRADICTED (low side)** | publer.com, socialync.io: Professional is "$5/month for 1 social account billed monthly, $4 yearly, about $4 per extra account". About $10–12 only holds for roughly 3 accounts. Cheaper schedulers are even more of a threat to a "cheaper than Buffer" pitch. |
| 10 | Hootsuite $99–199 per user per month (market, demand_wedge) | **VERIFIED (modified)** | abency, skedsocial, capterra: Standard is "$99/user/month annual, $149 monthly", 10 accounts. Market.md's "$149–199" is partly high. Metricool is $20 per month (annual) for the Starter plan with up to 5 brands, not about $18. Its free tier excludes X and LinkedIn, and X is a roughly $10 per account add-on (getplanagram, socialync). |
| 11 | X ToS: browser automation of posting is prohibited, so use the API (not researched in the reports) | **VERIFIED (secondary only)** | opentweet.io, taupe.site, gologin.com, toffu.ai summarise: "browser automation and non-API scripting are strictly prohibited ... Allowed: official X API", even with human approval. All sources are secondary. The primary X Automation Rules page is **still to be opened**. **Impact:** the "post from your own logged-in browser" wedge conflicts with X's rules. |
| 12 | LinkedIn ToS prohibits bots and automation extensions (not researched) | **VERIFIED (secondary only)** | linkednav, salesflow, connectsafely cite User Agreement §8.2: "develop, support, or use software, scripts, robots, crawlers, browser plugins, add-ons ... to scrape ... or to create, comment on, like, share posts". LinkedIn's help page on prohibited software also covers extensions that "automate actions". The primary pages are still to be opened. **Impact:** the browser-driven social wedge is ToS-adverse on both platforms. |
| 13 | Claude Squad: Go TUI, tmux plus worktrees, runs Claude Code, Codex, Aider and others, with no budgets (competition) | **VERIFIED** | github.com/smtg-ai/claude-squad: "Go-based TUI ... isolated tmux sessions ... git worktrees ... Claude Code, Codex, Gemini CLI, OpenCode, Amp, Aider". The summary lists no budget feature, so "no hard budgets" is an absence, not a proof. Star count: **STILL UNVERIFIED**. |
| 14 | Anthropic restricts subscription OAuth use in third-party harnesses (competition, "UNVERIFIED") | **VERIFIED (secondary)** | openclaw.report, betterclaw.io, vincentvandeth.nl: "OAuth tokens from Claude Free, Pro or Max plans cannot be used in third-party tools, wrappers and agent harnesses ... most notably OpenClaw". The primary Anthropic terms are still to be opened. **Impact:** this is a real platform risk for any wrapper that depends on subscription auth. |
| 15 | White space: nobody does cross-agent hard budget and governance (competition) | **CONTRADICTED (partly)** | Budget enforcement exists: Claude Code `--max-budget-usd` and `--max-turns` (tokenade, claude.com), the LiteLLM proxy with hard key budgets, `ccusage` for tracking, and Devin hierarchical ACU budgets (thenewstack). **Startups found:** Opviera (opviera.ai, "control plane ... 403 blocks"), Trussed.ai, Stigg.io (runtime entitlement and budget enforcement), and Formal ($35M Series A led by a16z, agent network-layer permissions; cryptonews). Their funding and traction are **unverified** except Formal. The gap that remains is a **local, agent-agnostic PTY supervisor on a Linux desktop**. Cloud and proxy budget control is a crowded and funded area. |

## Missed competitors and adjacent players

- **Agent of Empires** (`aoe`, agent-of-empires.com): an open-source Rust session manager for Linux and macOS. It uses git worktrees, tmux or containers, a TUI, a web dashboard and a plugin kanban. It is a **closer analogue than Claude Squad** and was missed. Source: its own site and GitHub.
- **Lightweight Claw clones** (cloudron.io, till-freitag.com): ZeroClaw (Rust, claimed under 5 MB RAM), PicoClaw (Go, under 10 MB), NullClaw (Zig), NanoClaw (container or micro-VM isolation), IronClaw and OpenFang (WASM, audit trails), Nanobot (Python). **The "ultra-light" and "secure" differentiators against OpenClaw are already being claimed.** The RAM figures are vendor or aggregator claims.
- **Orchestrators:** Vibe Kanban (the commercial entity "shifted"), Crystal or Crystl, and Conductor (macOS, Melty Labs). They were listed only as "UNVERIFIED" in competition_whitespace.
- **Budget and cost tools:** `ccusage` (tracking across Claude Code, Codex, Gemini CLI, Goose and others, with an MCP/statusline), LiteLLM proxy, and RTK (token-reduction proxy).
- **Governance and cost startups:** Opviera, Trussed, Stigg, Formal (see #15). Their funding is unverified except Formal.

## Net impact on the reports

1. The funding numbers (Browser Use, Skyvern, Browserbase) hold. Only Browserbase's YC batch is unconfirmed.
2. The OpenClaw pain points are real and cited to GitHub issue numbers, so the demand evidence is stronger than demand_wedge assumed. Security evidence is about exposure and skills supply chain, not a confirmed escape.
3. **The social wedge is the weakest part.** Both X and LinkedIn prohibit browser-driven automation, and Publer starts at $4–5 per month. Drop browser-posting, or limit it to official APIs and drafts.
4. **The "nobody does budgets" white space is overstated.** It survives only as local, cross-agent PTY supervision with a policy and audit trail on Omarchy or Linux. Agent of Empires and the lightweight Claw clones overlap the "light and local" axis.
5. The YC fit is plausible. "Software for agents" with permissions, rate limiting and execution tracking matches a governance runtime pitch, **not** a social-posting product.

## Still unverified

- The primary pages for X Automation Rules, LinkedIn User Agreement §8.2 and Anthropic's OAuth policy.
- The YC RFS full theme list, and the "100+ agent startups funded" claim.
- Browserbase's W24 batch.
- Claude Squad and Agent of Empires star counts.
- Funding for Opviera, Trussed and Stigg.
- The Buffer free-tier details.
- ZeroClaw's RAM figures.
- Any measurement of OpenClaw's idle RAM.
