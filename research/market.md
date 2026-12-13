# omarchy_bot: market research

Source: one web search (summaries, redirect URLs). Everything is **[unverified]** until checked against the primary source. Figures from market-research firms vary widely and are not consistent.

## Market size
| Layer | Figure | Source / note |
|---|---|---|
| Social media management software, 2024 | ~$8.5B–$31B (definitions differ), CAGR ~10–16% [unverified] | marketresearchfuture.com, openpr.com |
| AI agents, 2025 | ~$5.3B–7.8B → ~$50B+ by 2030 (~45% CAGR) [unverified] | marketsandmarkets.com, grandviewresearch.com |

Rough TAM/SAM/SOM. These are my own estimates, not sourced:
- **TAM:** AI agents plus social scheduling, about $10B–$40B.
- **SAM:** creators, solo founders and SMBs who want local or self-hosted automation, with a few % of that as the real paying pool. This needs bottom-up sizing, for example (number of solo creators) × ~$10/mo.
- **SOM:** 10k paying users × $10/mo ≈ $1.2M ARR as a plausible early target. This is a guess.

## Who pays
- Creators and solo founders: they are price-sensitive and already pay for Buffer-class tools.
- SMBs: they need multi-account posting.
- Low-RAM and emerging-market users: a small footprint is a real differentiator. Willingness to pay is unvalidated and likely low, so treat them as a distribution wedge rather than a revenue source.

## Pricing benchmarks
- Buffer: free tier (3 channels). Paid is ~$5–6 per channel/month [unverified, buffer.com].
- Hootsuite: no free plan. Paid starts ~$149–199 per user/month [unverified, taskroi.com].
- Implication: consumer pricing of ~$5–15/mo flat fits. Per-channel pricing is the incumbent norm.

## Trends
- A shift from chatbots to agentic multi-step workflows, with browser agents as a hot category.
- Open-source frameworks went viral on GitHub, for example Browser Use.
- Risk: platforms (X, LinkedIn, Instagram) ban automation and actions that look like bots. Driving a logged-in browser may breach their ToS and risk user accounts. This is the main business risk, and I have not researched it here.

## Comparable funded startups
| Company | Funding | Investors | Source |
|---|---|---|---|
| Browserbase | ~$67.5M total; $40M Series B (mid-2025) at ~$300M valuation [unverified] | Notable Capital (lead) | taskade.com |
| Browser Use | $17M seed [unverified] | Felicis (lead), YC, Paul Graham, Nexus | techcrunch.com, ycombinator.com |
| Manus (Butterfly Effect) | Amount not found in the search | — | siliconangle.com |

Not researched yet: Buffer's and Hootsuite's own revenue, Adept, MultiOn, OpenAI Operator, Anthropic computer use, and local-first or PTY agent tools.

## Gaps / next steps
1. Verify every number against the primary source. The URLs are redirects.
2. Bottom-up sizing of creators and solo founders.
3. Research platform ToS and ban risk.
4. Research competitors that run locally or via PTY, and token-budget tooling.
