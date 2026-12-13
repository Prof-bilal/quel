# omarchy_bot: demand evidence, wedge, validation plan

> **Evidence caveat.** The only tool available was a summarizing web search. It returned paraphrases with opaque redirect links, with no verbatim quotes and no stable thread URLs. Every claim below is **UNVERIFIED** until someone opens the threads and records an exact quote and URL. Section 5 is the checklist for that.

## 1. Demand signals (all UNVERIFIED, from search summaries)

| Pain | What the summary reported | Where to confirm | Status |
|---|---|---|---|
| Agent token cost | OpenClaw users report millions of tokens burned in hours. Suspected causes are a 30-minute heartbeat that reloads full session history, and bloated context files and transcripts. | r/openclaw, r/clawdbot, the OpenClaw GitHub issues | UNVERIFIED, no quote |
| RAM / memory creep | Container crashes and OOM after updates, and memory creep when running multiple sub-agents. Workarounds were raising limits and scheduled restarts. | The same subreddits and GitHub issues | UNVERIFIED |
| Security | A thread described a sandbox/container escape. Users argue plain Docker is insufficient and recommend micro-VMs. Prompt-injection risk from reading email or social content. | r/openclaw, HN "OpenClaw security" | UNVERIFIED |
| Scheduler cost | Hootsuite is reported at about $99–199+/mo. Buffer charges per channel. Reddit recommends Metricool (about $18–20/mo), Publer (about $10–12/mo), OneUp, Typefully and Postpone. | r/socialmedia, r/SocialMediaMarketing, r/Entrepreneur | UNVERIFIED. Pricing must be checked on vendor pages. |
| Low-RAM users | Not searched yet. | r/omarchy, r/archlinux, r/unixporn, r/thinkpad, r/selfhosted | No evidence |

**Honest read:** the agent-cost and security pains look real, but they are unconfirmed. Cheap schedulers already exist at $10–20/mo, so "cheaper than Buffer" is **not** a strong wedge. The differentiators that remain are local-first operation, a small RAM footprint, a hard token budget, and use of the user's own logged-in browser, which avoids API fees and API approval.

## 2. First 100 users

Ordered by fit:

1. **Omarchy and Arch/Hyprland users who run agents.** They are technical, local-first and RAM-aware. Reach them through r/omarchy, the Omarchy Discord and GitHub Discussions, and r/hyprland.
2. **OpenClaw refugees.** These are people burned by token cost, RAM or security. Reach them through r/openclaw threads, GitHub issues (answer with a useful comparison, not a pitch) and HN comments.
3. **Indie hackers and devs who build in public.** They post on X and LinkedIn but don't want to pay for Buffer. Reach them through Indie Hackers, X #buildinpublic and r/SideProject.
4. **Low-RAM and old-laptop users** (4–8 GB). Reach them through r/thinkpad, r/linuxmasterrace and r/lowendtech. Unverified as a segment.

## 3. Wedge use case

**"Post my build-in-public update to X and LinkedIn from my own logged-in browser, on a laptop with 8 GB of RAM, with a hard daily token cap."**

- Narrow: one job, two platforms, a draft-then-approve flow.
- Backed by the likely pains: it costs nothing in subscription or API fees, it fits in under about 300 MB, and the agent can only act on an allowlist of sites.
- Do not lead with "automate your whole PC". That is OpenClaw's security problem, and the product should not bring it back.

Risk to check before building: X and LinkedIn terms of service and anti-automation detection when driving a real browser session can get accounts flagged. This is UNVERIFIED and critical. Test it on a throwaway account first.

## 4. Pre-product validation plan

- **Landing page**, with a one-sentence promise: "Your social posts on autopilot, using under 300 MB and a token cap you set." Include a 30–60 second screen-capture demo (can be mocked) and a waitlist form with one question: "What do you pay or run today?"
- **Demos:** (a) a side-by-side RAM chart against OpenClaw, which needs measured numbers, not claims; (b) a post drafted, approved and published in one take.
- **Distribution:** one honest post each in r/omarchy and r/openclaw, plus a Show HN once a working demo exists.
- **Concierge test:** manually run the flow for 5–10 waitlisters for a week and see whether they come back.
- **Metrics and kill thresholds (suggested, not benchmarks):**

| Metric | Proceed if |
|---|---|
| Visitor → waitlist conversion | at least 8% from targeted communities, below 3% is a warning |
| Waitlist signups | at least 100 in 4 weeks |
| Replies to the "what do you run today" question | at least 30%, with at least 10 naming token or RAM pain |
| Concierge users still active in week 2 | at least 40% |
| Account flag / ban during testing | zero |

## 5. To-do to turn this into verified evidence

1. Open 10 or more threads in r/openclaw, HN and GitHub issues. Record the exact quote, URL and date for RAM, token and security complaints.
2. Check current Buffer, Hootsuite, Publer and Metricool pricing on their own pages.
3. Search for low-RAM and Omarchy agent demand directly.
4. Read X and LinkedIn automation terms of service.
5. Measure OpenClaw's real idle RAM on the same machine for the comparison chart.
