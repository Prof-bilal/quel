# NLnet Proposal — Complete Form Content

> Form: https://nlnet.nl/propose/ — **Deadline: January 3, 2027, 12:00 CET**
> Fund to select: **Restack Fund** (open internet stack / security infrastructure)
> ⚠️ NLnet requires proposals "made by humans, not AI" and has a **Generative AI disclosure section**. Rewrite all fields below in your own words before submitting, and answer the AI questions truthfully (see bottom).

---

## Select a fund

**Restack Fund**

## Proposal title

```
Quel: an open-source, kernel-sandboxed execution floor for local AI agents
```

## Project website(s) / repositories

```
https://github.com/<your-username>/quel   (public repo — publish the queld + sandbox crates before applying)
https://quel.dev  (or your landing page, once live)
```

> If the repo isn't public yet, make the core crates (`queld`, sandbox/bwrap/seatbelt bindings, `.qlesson` spec) public before Jan 3 — NLnet reviewers check links.

## Summarise the proposed project and its expected results (max 1000 chars)

```
Local AI agents (Claude Code, Codex, local models) currently run unsandboxed on
personal machines: they can read ~/.ssh, ~/.aws and browser cookies, leak
hundreds of MB of RAM, and burn tokens in runaway loops. quel is an open-source
(Rust, Apache-2.0) daemon that sits between the OS and any local agent. Every
agent runs inside Bubblewrap namespaces on Linux and Seatbelt on macOS, inside
cgroup v2 memory/CPU caps, with atomic token budgets, loop detection, and
git-worktree rollback. The daemon uses systemd socket activation and idles at
0.00 MiB RAM, waking in ~10 ms. The project also defines an open spec for
.qlesson files — compiled, deterministic replays of agent workflows that cut
repeat-task cost by 30-95x versus re-running a frontier model.

Expected results: a hardened, fuzzed sandbox crate with a policy DSL; Seatbelt
parity on macOS; a public benchmark suite quantifying RAM/CPU/startup vs
Node.js, Electron and container-based agent stacks; documentation enabling any
agent framework to adopt the sandbox.
```

*(~990 chars — trim a little if needed)*

## How much money do you request? + budget breakdown (max 4000 chars)

**Requested: €40,000** (mid-range for a first grant; covers ~6 months solo part-time)

```
Budget request: EUR 40,000 over 6 months (approx. EUR 6,700/month).

Rate used: EUR 75/hour (senior Rust/systems engineer, Eastern Europe rate).
Total effort: ~530 hours.

Task breakdown:
1. Sandbox crate hardening & policy DSL            ~160 h  (EUR 12,000)
   - Formalize bwrap/Seatbelt/seccomp policy schema
   - Landlock backend for Linux
   - Fuzzing harness for policy parser + syscall filters
2. macOS Seatbelt backend parity                  ~120 h  (EUR 9,000)
   - seatbelt profile generation from same policy DSL
   - Parity test suite (same agent workload, both OSes)
3. Benchmark & evaluation suite (public)           ~90 h  (EUR 6,750)
   - /proc smaps_rollup PSS harness, cold/warm wake
   - Token-budget + loop-breaker evals
   - Publish methodology + reproducible scripts
4. .qlesson spec documentation & reference impl    ~80 h  (EUR 6,000)
   - Spec, validator, two reference compilers
5. Docs, examples, integrator onboarding           ~50 h  (EUR 3,750)
   - "Sandbox any CLI agent in 10 lines" guide
   - Example integrations (Claude Code, Codex, generic PTY)
6. Contingency / review fixes                       ~30 h  (EUR 2,500)

Expenses: EUR 0 (development on own hardware; CI on free tiers).
No subcontractors. All output Apache-2.0.
```

## Compare with other efforts — what is new (max 4000 chars)

```
Existing approaches each miss the local-OS layer:

- Agent frameworks (LangChain agents, OpenHands, etc.) run tools unsandboxed
  or only offer prompt-level guardrails. Prompt rules do not stop prompt
  injection; a compromised skill can still `cat ~/.ssh/id_ed25519`.
- Cloud agent platforms (Devin, Cursor background agents, etc.) move data to
  remote sandboxes — impossible for local files, local apps, offline models,
  or privacy-sensitive work, and they don't help the millions of developers
  running CLI agents on their own laptops.
- Container isolation (Docker, devcontainers, Firecracker microVMs) is too
  heavy for per-agent use on 8 GB laptops: a single blank Chromium tab already
  costs ~260 MB PSS; a Node.js daemon floor is ~47 MB. Our measured sandbox +
  daemon + PTY stack is 2.77 MB PSS total.
- OS-level tools (AppArmor/SELinux, sandbox-exec) exist but are not packaged
  as an embeddable, policy-driven Rust crate for agent workloads, and none
  combine sandboxing with token budgets, loop breaking, and HITL approval UX.

What is new: (1) a single embeddable Rust crate giving agent frameworks
kernel-enforced filesystem/network isolation on both Linux and macOS from one
policy DSL; (2) resource governance designed for agents (cgroup v2 + PSI-based
throttling, atomic SQLite budgets); (3) the .qlesson open spec for compiled
workflow replay, which no sandbox project addresses; (4) everything measured
on real 8 GB hardware with published PSS numbers, not marketing claims.

We evaluated contributing to existing projects (e.g. generic sandboxing
libraries, agent frameworks' own tool-permission layers). None expose a
cross-platform, policy-driven kernel sandbox as a reusable crate; our crate is
designed to be adopted by them rather than compete.
```

## Technical challenges (max 4000 chars)

```
- Cross-platform policy parity: Linux (namespaces, seccomp, Landlock) and
  macOS (Seatbelt) have different capability models. Keeping one policy DSL
  expressive enough for both without leaking abstractions is the main risk;
  mitigated by a small, well-tested core vocabulary and per-OS backends.
- PTY supervision of non-JSON agents: many real agents are interactive TUI
  programs that show modals (e.g. session-conflict "take over" prompts).
  Supervising them safely requires a deterministic terminal state machine —
  solved in prototype via portable-pty + vt100 parsing; needs hardening.
- Sandbox escape surface: agents are adversarial by assumption (prompt
  injection). The syscall filter and filesystem policy must be fuzzed;
  Landlock's evolving coverage needs tracking across kernel versions.
- Performance on constrained hardware: targets are 8 GB laptops and
  battery-powered devices; every component must justify its PSS cost.
  Mitigated by socket activation (0 idle) and static binaries.
- macOS notarization/distribution of the sandbox helper (separate concern,
  tracked but not core to this grant).
```

## Ecosystem — users, dependencies (max 2000 chars)

```
Users: (1) developers running multiple local CLI agents on laptops who
currently get no isolation; (2) agent-framework authors (Claude Code, Codex,
OpenHands, MCP tooling) who need a drop-in sandbox; (3) privacy-sensitive
users (journalists, researchers, EU enterprises) who cannot send code/data
to cloud agent platforms; (4) eventually, EU public-sector and educational
deployments needing auditable, offline-capable agent execution.

Dependencies: Linux kernel namespaces/seccomp/Landlock/cgroup v2; macOS
Seatbelt; Rust ecosystem (tokio, serde, sqlite). We depend on no other NLnet
projects; complementary to existing sandboxing work. Engagement: publish
crate on crates.io, examples for top agent frameworks, RFC-style discussion
in relevant communities (RustSec, agent tooling forums), office-hour
participation.
```

## Background — why you (max 2000 chars)

```
Solo founder/builder with deep systems experience on constrained hardware.
Built the working prototype on a 7.2 GiB usable-RAM Linux laptop: Rust daemon
with systemd socket activation (measured 0.00 MiB idle, ~10 ms cold wake),
Bubblewrap sandbox verified blocking ~/.ssh access (0.40 MB PSS), cgroup v2
budget enforcement, PTY supervision of a live interactive agent (freebuff)
including detection of a real session-conflict modal, and a VA-API
hardware-accelerated local video pipeline. Comfortable across the full stack
this grant touches: kernel interfaces, Rust async, terminal emulation,
cross-platform OS security models. Track record of shipping measured,
reproducible engineering rather than demos.

(Rewrite in your own words — add concrete history: employers, OSS
contributions, projects, anything verifiable.)
```

## Other funding sources (max 1000 chars)

```
Bootstrapped; no prior institutional funding. Development so far is
self-funded. Parallel non-dilutive applications submitted/planned:
Emergent Ventures, AI Grant OSS track, O'Shaughnessy Grants — none received
yet. The commercial desktop app (quel UI, Polar.sh licensing) is a separate
revenue path that does not fund this open-core grant scope; no equity
taken or planned for the open components.
```

## Attachments

Optional — a 1-page benchmark table (PSS measurements) as PDF is enough. Not required.

## AI disclosure (answer truthfully)

- **"Did you use generative AI in writing this proposal?"**
  → If you rewrite everything yourself: **No**. If you keep AI-assisted phrasing you must say **Yes** and paste prompts/outputs (max 8000 chars) — NLnet's policy allows AI assistance with disclosure but the *ideas* must be yours.
- **"Does the codebase contain AI-generated code?"**
  → **Yes** (honest answer — Quel was built with AI coding agents). Then describe in ≤1000 chars, e.g.:
  ```
  The codebase was developed with AI coding assistants (Claude/Devin-class
  agents) under close human direction: the human specified architecture,
  measured benchmarks, security requirements and reviewed all security-
  critical code (sandbox policies, license verification, budget enforcement).
  AI tools accelerated boilerplate, UI scaffolding and test generation.
  All sandbox/security boundaries were designed and verified by the human
  founder against live kernel behavior.
  ```

## Contact information

- Name: `<your name>`
- Email: `<email — must be validated before submit>`
- Phone: `<+country code ...>`
- Applicant type: **Individual**
- Organisation: `—`
- Country: `<your country>`

---

## Before you hit submit

- [ ] Rewrite every free-text field in your own voice (they say they don't care about grammar — they care that it's yours)
- [ ] Make the repo public: at minimum `queld` + sandbox crates + benchmark numbers
- [ ] Trim each field under its char limit (counts are in the form)
- [ ] Get a security token: email **token-request@nlnet.nl** from your application email
- [ ] Submit by ~Dec 20 to beat the Jan 3 noon CET rush
