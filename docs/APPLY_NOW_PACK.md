# Apply-Now Pack — Quel (`agent-lean/quel`)

> Generated 2026-12-13. All programs here need **no incorporation and no revenue**.
> Pitch spine used everywhere: *Quel is a local-first, kernel-sandboxed Rust agent OS — a pay-once desktop app that runs, budgets, and supervises AI agents on the user's own machine (8 GB laptops), with an open-core Apache-2.0/Rust sandbox layer.*
> Reusable proof points: `0.00 MiB` idle daemon, `bwrap`/`cgroup v2`/`zram` sandbox, `.qlesson` compiled workflows (30–95× cheaper than frontier re-runs), Polar.sh licensing ($49–$299), ed25519 offline license keys.

---

## 1. NLnet Foundation — NGI Open Internet Stack / Restack

- **Apply:** https://nlnet.nl/propose/
- **Deadline:** 3rd of every odd month → next **January 3, 2027** (also Mar 3, May 3…)
- **Ask for:** €5K–€50K, 0% equity. Must be FOSS (Apache-2.0 ✓). Emphasize **EU digital sovereignty, auditability, zero-trust local execution** — NOT a generic AI wrapper (NLnet rejects those).

**Draft abstract (~150 words):**
> Quel is an open-source Rust security layer for local AI agents. Today, CLI agents (Claude Code, Codex, local models) run unsandboxed with read access to `~/.ssh`, `~/.aws`, and browser cookies, and leak hundreds of MB of RAM. We are building `queld`, a socket-activated Rust daemon that executes every agent inside Bubblewrap namespaces + cgroup v2 memory/CPU caps on Linux and Seatbelt on macOS, with deterministic token budgets, loop breakers, and Git-worktree rollback. Outputs are Apache-2.0. The EU relevance: a sovereign, auditable, offline-capable execution floor for AI agents that keeps data and secrets on European users' machines instead of cloud telemetry pipelines. Funds would go to hardening the sandbox crate (Landlock/seccomp policy DSL, fuzzing), macOS Seatbelt parity, and reproducible benchmark tooling.

**Milestones field:** Month 1–3: publish sandbox crate + benchmark harness. Month 4–6: macOS Seatbelt backend + policy DSL. Month 7–9: fuzzing/audit + docs for integrators.

---

## 2. Emergent Ventures (Mercatus Center)

- **Apply:** https://www.mercatus.org/emergent-ventures
- **Cost:** Free, ~1 week turnaround. Rolling.
- **Amount:** You propose it — they fund everything from $5K to $500K+. Suggest asking **$50K–$100K** for 12 months of solo-dev runway.
- **⚠️ CRITICAL:** They use automated AI detection and **reject AI-written applications**. Use the draft below as *your own outline*, then rewrite it fully in your own words. Do not paste this verbatim.

**Outline (rewrite in your voice, ≤1,500 words):**
1. What you're building: Quel — pay-once local agent OS. One Rust daemon supervises any CLI/desktop agent on an 8 GB laptop; the OS (bwrap/cgroups/Seatbelt), not the LLM prompt, is the security and memory boundary.
2. Why it matters: subscription fatigue ($80–150/mo fragmented AI spend), agents burning $5–50/run re-solving the same tasks, prompt-injection exfiltrating SSH keys, Electron agent stacks eating 500 MB–4 GB idle.
3. What's different: measured numbers — 0.00 MiB idle, 0.47 MB awake, sandbox at 0.40 MB PSS; `.qlesson` compiles a solved task into deterministic code replayed at 30–95× lower cost; works on machines people actually own.
4. Why you: systems depth — you built the PTY state machine, the VA-API video pipeline, the Rust daemon yourself on a 7.2 GiB laptop.
5. The ask: $X for 12 months to ship v1.0 (Polar.sh launch, 60s demo, first 10 design partners).
6. What success looks like: revenue + open benchmarks the community reuses.

---

## 3. AI Grant — Open Source Track (`aigrant.org`)

- **Apply:** https://aigrant.org/ (OSS track; `aigrant.com` is the separate $250K startup accelerator for later)
- **Ask for:** $5K–$50K cash or compute, 0% equity.
- **What they want:** public repo, clear OSS contribution to AI infra.

**Draft answers:**
- **Project:** Quel — open-core local agent runtime. The Apache-2.0 core (`queld` + sandbox crates + `.qlesson` format spec) is fully open; monetization is a paid desktop UI + license keys, not a closed core.
- **Stage:** Pre-launch, working Rust PoC with reproducible PSS benchmarks; frontend mock-first complete in `quel/ui`.
- **Why OSS matters:** the sandbox and budget primitives are only useful if every agent framework can embed them — keeping them Apache-2.0 maximizes adoption; we fund development via the commercial desktop app.
- **Use of funds:** sandbox crate hardening, macOS Seatbelt port, benchmark/eval harness publication.

---

## 4. South Park Commons — Founder Fellowship

- **Apply:** https://www.southparkcommons.com/founder-fellowship
- **Give:** $1M total ($400K upfront for 7% + $600K guaranteed next round) + up to $1M AI credits. In-person SF / NYC / Bengaluru.
- **Best for:** pre-dev/idea-stage technical founders — exactly where you are.

**Draft one-pager answers:**
- **What are you working on:** Quel — a local-first agent OS for personal machines. Rust daemon + native egui desktop app that sandboxes, budgets, and supervises any AI agent; learns your taste from edits/approvals; compiles repeated workflows into cheap deterministic replays.
- **Why now:** three converging shifts — agents went from chat to autonomous execution (needs a real safety boundary); subscription fatigue makes one-time-pay attractive; 8 GB laptops are the real deployment target and nobody serves them (Electron stacks need 4 GB idle).
- **Why you:** you've already built the hard parts solo — kernel sandboxing, PTY supervision of non-JSON agents, VA-API video pipeline, Rust daemon with 0-idle socket activation.
- **What you'd do with SPC:** ship v1.0, publish benchmarks, land 10 design partners, hire a second systems engineer.

---

## 5. O'Shaughnessy Fellowships

- **Apply:** https://www.osv.llc/oshaughnessy-fellowships
- **Give:** $100K over 1 year (or $10K+ grants). 0% equity, keep all IP. ~10–12 fellowships/year, global, no incorporation.
- **Pitch:** independent builder making local AI infrastructure that returns compute and data sovereignty to users. Emphasize solo founder + working Rust PoC + measured benchmarks.

---

## 6. Micro-grants (10 min each, parallel)

| Program | Link | Give | Angle |
|---------|------|------|-------|
| **Merge Grants** | https://www.merge.club/ | $50–$1,000 | "Cover macOS CI runner + test hardware to ship Quel v1.0" |
| **1517 Medici** | https://www.1517fund.com/ | $1,000+ | Young technical founder, zero-to-one local AI infra |
| **GitHub Sponsors** (set up alongside) | github.com/sponsors | recurring | Open-source `queld`/sandbox crates — set up once repo is public |

---

## Submission checklist

- [ ] Rewrite Emergent Ventures essay in your own words (they detect AI text)
- [ ] Make sure the repo you'll link is public or has a public skeleton + benchmark numbers
- [ ] One canonical pitch paragraph (copy from top of this file) reused everywhere
- [ ] Note timezone: NLnet deadline Jan 3 — submit by ~Dec 20 to be safe
- [ ] After these: incorporate → NVIDIA Inception → then YC/AI Grant/Conviction wave
