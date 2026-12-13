# YC and funding paths for omarchy_bot (local-first lightweight desktop agent OS)

Confidence key: [S] = from search summary (redirect URLs, not opened directly); [B] = background knowledge, UNVERIFIED; [?] = unverified guess.
Caveat: the search tool returned only grounded summaries. I did not open the primary pages, so verify every item before relying on it.

## 1. YC Requests for Startups (RFS)
- [S] YC's 2026 RFS themes, as summarized: "software for agents", multiplayer agents and swarm orchestration, AI-native agencies and services, vertical workflow agents, agents for non-desk workers, physical-world OS, and government/regulated-sector agents. Source: ycombinator.com/rfs (verify the current list).
- [S] Agent infrastructure and evals, plus local MCP server management, were listed among funded categories.
- [S] One source claims "well over 100" agent startups funded across 2026 batches. This comes from a low-quality aggregator (aitoolguide.fyi), so treat it as [?].
- Fit for omarchy_bot: a generic "desktop agent OS" is weak against the RFS. The best framing is "software for agents" (a local runtime, sandbox, and permission layer) or a vertical or social-automation wedge with revenue.

## 2. What YC partners say makes agent/devtool ideas fundable [B, unverified]
- A narrow wedge with real users shipping fast. Open-source traction counts as evidence.
- Founder-market fit and technical depth: you can ship it yourself.
- Reliability is the moat. Demos are cheap, so show evals and success rates on real tasks.
- Commodity risk: frontier labs (Anthropic computer use, OpenAI Operator) will absorb generic agent features. You need a distribution or data advantage.
- Devtool bar: GitHub stars, weekly active installs, and a path to paid (hosted, team, or enterprise).

## 3. Past computer-use / browser agent companies
| Company | YC batch | Funding and outcome | Confidence |
|---|---|---|---|
| Browser Use | W25 | $17M seed led by Felicis, with YC and Paul Graham participating. Open-source, viral on GitHub. | [S] |
| Skyvern | S23 | Seed funding, reportedly about $2.7M. Open-source, visual-reasoning browser workflows. | [S] |
| Browserbase | Reported as W24 in my background knowledge. The search summary did not confirm a batch. | $40M Series B, roughly $67.5M total raised. Cloud browser infrastructure ("Twilio for browsers"). | [S] funding; batch [B] |
| Others to check | | Examples: Induced AI, MultiOn, Kakiyo, Gumloop, Reworkd (AgentGPT, reportedly shut down or pivoted), Lindy. | [?] |

Pattern: the winners are open-source first, then a hosted or cloud product. Social automation has platform-ToS and ban risk, so it is a poor YC pitch unless framed as an enterprise or compliance product.

## 4. YC application questions [B, unverified; check ycombinator.com/apply]
- Describe what your company does in 50 characters or less.
- What is your company going to make?
- Where do you live now, and where would the company be based?
- Why did you pick this idea? What domain expertise do you have? How do you know people need it?
- Who are your competitors, and what do you understand that they don't?
- How do or will you make money? How much could you make?
- How far along are you? How long have you been working on it? Do you have users or revenue?
- Link to a demo or a 1-minute founder video.
- Founder questions: a hard technical problem you solved, a time you hacked a system.

## 5. What traction or pre-product evidence gets selected [B, unverified]
- Working product and users, even a small number of active ones, beat an idea.
- Open-source stars, contributors, and installs are credible signals for devtools.
- Fast shipping cadence, visible in commits and a changelog.
- Strong technical founders.
- YC says it funds pre-product teams, but agents are crowded, so the bar is higher.
- Early deadlines and rolling acceptance exist. Batches run four times a year, with an acceptance rate of about 1–2% [B].

## 6. Non-YC funding paths [all B/?, verify terms and current status]
- a16z speedrun: accelerator with cheques of roughly $1M for ~10%, plus credits. Favors games, AI, and consumer. Apply with a demo.
- Antler: pre-seed, residency-style. Cohorts form around co-founder matching. Roughly $100–250K.
- South Park Commons: community plus a fellowship for founders still searching for an idea. Good fit for pre-idea builders.
- Pioneer (pioneer.app): a remote accelerator that is fully online and weekly, with a small investment. Leaderboard-driven.
- Emergent Ventures (Tyler Cowen, Mercatus): grants and fast, no-strings funding for unusual projects.
- Open-source funding:
  - GitHub Sponsors.
  - Open Collective.
  - NLnet and NGI Zero (EU grants for open internet tech).
  - Sovereign Tech Fund (Germany).
  - Mozilla and Google programs (check current status).
  - FLOSS/fund by Zerodha.
  - GitLab-style open-core: the OSS core stays free and the company sells a hosted or enterprise layer.
  - Commercial OSS seed VCs such as OSS Capital, Heavybit, and Open Core Ventures (founded by the GitLab CEO).
- Others: Entrepreneur First, Techstars, Hack Club and Thiel Fellowship (for young applicants), AI lab credit programs (Anthropic, OpenAI, Google for Startups).

## 7. Suggested sequence
1. Ship the open-source local-first core and publish benchmarks and task-success evals.
2. Reach traction signals: stars, weekly installs, and a few paying users or a design partner.
3. Apply to YC (and a16z speedrun in parallel), pitching a "runtime and sandbox for agents" angle or a vertical wedge.
4. Backstop with grants (NLnet, Emergent Ventures) and OSS funds.

## Sources
- ycombinator.com/rfs and ycombinator.com/apply: referenced via search redirects, not opened.
- techcrunch.com, browser-use.com: Browser Use seed round, via search redirects.
- skyvern.com and ycombinator.com/companies: Skyvern, via search redirects.
- Browserbase funding: via aggregator summaries only.

Next step: open the primary pages directly, because this file relies on summaries.
