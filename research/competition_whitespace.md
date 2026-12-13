# omarchy_bot: Competition & White Space

> **Sourcing caveat:** No live web verification was done in this pass. Everything below is from background knowledge (cutoff-limited). Items tagged **[UNVERIFIED]** need a check before relying on them. Source pointers are the canonical places to verify, not fetched citations.

## 1. Product under test
Local-first, ultra-light desktop agent daemon on the user's own Linux (Omarchy/Hyprland) PC and browser. It drives non-JSON CLI agents (Claude Code, Codex, Gemini CLI, etc.) through a PTY. It enforces hard budgets (tokens, $, time, actions).

## 2. Landscape

| Player | What it is | Where it runs | Controls user's real PC/browser? | PTY-drives CLI agents? | Hard budgets? | Footprint |
|---|---|---|---|---|---|---|
| OpenClaw (ex-Clawdbot/Moltbot) [UNVERIFIED details] | Personal always-on assistant, chat-app front ends, skills | Local gateway (Node) | Yes (shell, browser) | Partly (can spawn coding CLIs) | Weak/none [UNVERIFIED] | Medium-heavy (Node) |
| Open Interpreter | LLM runs code locally via chat | Local Python | Yes (shell/OS mode) | No | No | Medium |
| browser-use | Python lib for LLM browser control (Playwright) | Local/cloud | Browser only (own profile or CDP) | No | Step caps only | Medium |
| Anthropic Computer Use / Claude for Chrome / Claude Code | Vision-based GUI API; Chrome extension; CLI agent | Your VM/container; extension; local CLI | Yes (extension/CLI) | Claude Code is the target, not a driver | Per-API token limits; Claude Code has some limits | n/a |
| OpenAI Operator / ChatGPT Agent / Codex CLI | Cloud browser agent; local coding CLI | Cloud VM / local | Cloud, not your browser | No | Plan quotas | n/a |
| Manus | Cloud autonomous agent in sandbox VM | Cloud | No | No | Credits | Cloud |
| Hermes-like agents (Nous Hermes Agent, Hermes models w/ tool calling) [UNVERIFIED] | Open-weight models/agents with tool use | Local/self-host | Varies | No | No | Varies |
| Claude Squad | Go TUI managing multiple Claude Code/Codex/Aider sessions in tmux + git worktrees | Local | Terminal only | **Yes (tmux-driven, text I/O)** | No | Light |
| Other tmux/worktree orchestrators (Conductor, Crystal, vibe-kanban, AMUX etc.) [UNVERIFIED] | Parallel coding agent managers | Local | Terminal/git | Yes, similar | Mostly no | Light-medium |
| Buffer | Social scheduling SaaS | Cloud | No | No | n/a | n/a |
| Zapier / n8n / Make | Workflow automation, API-triggered | Cloud / self-host | No (API only; no real desktop) | No | Task quotas (billing) | n/a |
| Rabbit r1 / LAM | Dedicated device, cloud "Large Action Model" | Cloud | Cloud-run sessions | No | n/a | Hardware |
| Windows Copilot / Copilot Actions / Recall | OS-integrated assistant | Windows | Yes (OS-level, sandboxed actions) [UNVERIFIED] | No | No | OS |
| macOS: Apple Intelligence/Shortcuts/App Intents, Raycast AI, Hammerspoon scripts | Native automation | macOS | Yes via APIs/intents | No | No | Native |
| Linux desktop: nothing first-party; ydotool/wtype/AT-SPI scripts, Hyprland IPC | Primitives | Linux | Yes, DIY | No | No | Tiny |
| Aider, Goose (Block), OpenHands, Cline/Roo | Agent frameworks/IDE agents | Local | Shell/files | They are the agents, not drivers | Some cost caps (Goose/OpenHands iteration limits) [UNVERIFIED] | Medium |
| ACP (Zed Agent Client Protocol) / MCP | Protocols to structure agent I/O | n/a | n/a | Replaces PTY scraping where agents support it | n/a | n/a |

## 3. Positioning matrix (axes: local-first × always-on daemon × drives real browser/PC × PTY-drives third-party CLI agents × hard budgets × light)

| | Local | Daemon | Real PC/browser | PTY-drive | Hard budget | Ultra-light |
|---|---|---|---|---|---|---|
| OpenClaw | ✔ | ✔ | ✔ | ~ | ✘ | ✘ |
| Open Interpreter | ✔ | ✘ | ✔ | ✘ | ✘ | ✘ |
| browser-use | ✔ | ✘ | ~ | ✘ | ~ | ✘ |
| Claude Squad | ✔ | ✘ (TUI) | ✘ | ✔ | ✘ | ✔ |
| Computer Use / Operator / Manus | ✘ | ✔ | ✘ (sandbox) | ✘ | ~ credits | n/a |
| Zapier/n8n | ✘/~ | ✔ | ✘ | ✘ | ~ | ✘ |
| Windows Copilot | ✔ | ✔ | ✔ | ✘ | ✘ | ✘ |
| **omarchy_bot (target)** | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |

No single competitor ticks all six. The closest are OpenClaw (breadth) and Claude Squad (PTY driving + light).

## 4. What nobody does (candidate white space)
1. **Budget governor as a first-class layer across heterogeneous agents.** It would enforce wall-clock, token/$ (parsed from CLI output or provider usage), action-count and kill-switch caps over *any* CLI agent. Existing tools cap only their own loop. Vendors' own quota caps are per-account and not enforced locally.
2. **Agent-agnostic PTY supervision with state detection** (idle / waiting-for-approval / done / looping). Claude Squad does basic versions of this (auto-yes). Nobody offers a robust cross-agent supervisor with policy.
3. **Ultra-light resident daemon** (Rust/Go, tens of MB) that both drives CLI agents and controls the user's own browser session. Competitors are Node/Python heavy.
4. **Omarchy/Hyprland-native integration** (hyprctl, notifications, themes). Niche but truly empty. Linux tiling-WM users have no agent layer.

## 5. Why the gap exists: real gap or bad idea?
- **Real, but narrow:** budgets and supervision are an unmet pain (runaway spend, loops). Vendors lack incentive to cap spend, and frameworks only cap themselves.
- **Partly a bad idea / eroding:** PTY scraping is brittle by nature. Agents are moving to structured protocols (ACP, MCP, `--output-format json`, Claude Agent SDK, Codex app-server) [UNVERIFIED specifics]. The more the ecosystem structures I/O, the less PTY is needed. PTY becomes a fallback adapter, not the core.
- **Linux desktop is tiny:** few paying users; most agent demand is macOS/Windows.
- **Cost accuracy:** "hard budgets" over a CLI you don't control means estimating tokens from output. This is not truly hard unless the agent exposes usage (Claude Code has usage/cost output [UNVERIFIED]).

## 6. Devil's advocate: why it fails
- **Platform/ToS risk [UNVERIFIED, check each]:**
  - Automating consumer subscriptions (Claude Pro/Max, ChatGPT Plus) through a wrapper may violate usage terms or trigger throttling/bans; Anthropic has restricted third-party use of subscription OAuth tokens in some cases [UNVERIFIED]. Driving the official CLI via PTY is likelier to be tolerated than token extraction, but it's gray.
  - Driving the user's logged-in browser on social sites (X, LinkedIn, Instagram, Meta) conflicts with automation clauses; account bans are the likely penalty. Buffer/official APIs exist for this reason.
  - Anti-bot systems (Cloudflare, reCAPTCHA) block automation; do not bypass. Hard stop and hand to the user.
- **Moat is thin:** a PTY wrapper plus budget counter is a weekend-to-month build. Claude Squad, OpenClaw or a vendor can add budgets in one release. Vendors can ship native "background agents", scheduling and spend limits (Claude Code routines/hooks, Codex cloud) that absorb the feature.
- **Security surface:** an always-on daemon with shell + logged-in browser is a prompt-injection jackpot (OpenClaw's early security incidents are the cautionary tale [UNVERIFIED]). Making it safe costs the "ultra-light" simplicity.
- **Defensibility options (honest):** (a) the policy/budget engine and its audit log as a small, correct, open core; (b) per-agent adapters maintained as a community; (c) Omarchy distribution/default placement; (d) trust (small auditable code). None is a strong moat; (c) and (d) are the most realistic.
- **Adoption:** the audience (Omarchy/Arch power users) is small but vocal, and it's a decent seed community, not a market.

## 7. Verdict
- **Real gap:** cross-agent hard-budget supervision with an audit trail, light and local.
- **Weak gap:** PTY driving as a differentiator (commoditizing; structured protocols win), and browser automation (crowded, ToS-risky).
- **Suggested positioning:** "the leash for your coding agents": a budget/approval governor plus scheduler. Make the browser a secondary capability with explicit ToS-safe scope (user's own accounts, no CAPTCHA bypass, prefer official APIs). Prefer structured adapters (ACP/JSON/SDK) first, PTY fallback.

## 8. Verification TODO (sources to check)
- OpenClaw: github.com/openclaw/openclaw, its security advisories
- Open Interpreter: github.com/OpenInterpreter/open-interpreter
- browser-use: github.com/browser-use/browser-use
- Claude Squad: github.com/smtg-ai/claude-squad
- Anthropic computer use docs; Claude Code docs (usage, hooks, SDK); Anthropic Usage Policy / Consumer Terms on automated access
- OpenAI Operator/ChatGPT Agent/Codex docs; OpenAI Terms of Use
- Zed ACP: agentclientprotocol.com
- Manus, Rabbit r1/LAM, Microsoft Copilot Actions, Goose (block/goose), OpenHands release notes
- X/Meta/LinkedIn automation clauses in their ToS
