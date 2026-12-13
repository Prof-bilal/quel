# Security Lab — a standing red team, not a checklist

> Decision: the third Lab sub-mode is a **continuous adversary**, not a one-shot scan. Personas keep attacking your build while you work, every finding must be proven with a PoC, and only *proven* findings are shown as confirmed. The engine under it is already spec'd in [BACKEND_PHASE_PLAN.md](/home/abullah/Documents/agent-lean/quel/docs/BACKEND_PHASE_PLAN.md) B4 (`quel-seclab` Stages 1–3); this document plans the screen that makes it visible and controllable.

## 1. What "24/7" honestly means on a laptop

A desktop app cannot run a cloud pentest farm. It can do three cheap loops, continuously:

| Cadence | Cost | What runs |
|---|---|---|
| **On save / on ticket** | `$0` | Stage 1: gitleaks, cargo-audit/osv, semgrep, tree-sitter attack-surface graph, diff-only |
| **Hourly light sweep** | `$0` local, ~$0.001 model | Clumsy + Abusive personas replay input/business-logic attacks against `127.0.0.1` in `bwrap` |
| **Nightly deep sweep** | `$0.28–$0.45` | Full ASM + Hacker (frontier) + Targeted attacker, deep taint slices, fuzz corpus, then verified PoCs |
| **Weekly digest** | `$0` | Coverage delta, MTTR, new/fixed/dismissed, cost per confirmed finding |

That is real 24/7 value: catching regressions the moment they land, instead of a security review once a quarter. OSS-Fuzz made the same bet at scale — continuous execution, not one audit ([oss-fuzz](https://google.github.io/oss-fuzz/)).

Hard rule: **untested is not secure.** The screen must show coverage gaps as loudly as it shows findings, otherwise a green badge lies.

## 2. Personas (the "agents" the user asked for)

Each persona is a model + a tactic catalog + a strict scope. Tiers follow the repo's cost model: *free* = local checks, *student* = cheap model, *frontier* = expensive model.

| Persona | Goal | Tactics (fixtures in the UI) | Tier |
|---|---|---|---|
| **Clumsy user** | break it by accident | 4 MB paste in a title, double submit, back-button replay, wrong file type, emoji/RTL, empty form, huge pagination | student |
| **Power user** | break it by scale | parallel requests, paginate everything, export everything, quota edges, webhook re-delivery | student |
| **Script kiddie** | cheap win | default creds, IDOR / id enumeration, verbose errors, open redirect, known CVEs from `osv` | student |
| **Targeted attacker** | account takeover | session/cookie replay after logout, authz boundary crossing, taint input→sink, crypto misuse, SSRF to loopback | frontier |
| **Abusive insider** | business-logic abuse | coupon reuse, quota bypass by unit change, mass export, prompt injection against your own agents, exfil through a legit feature | student |

Three personas is the floor (repo spec). Five is the product: a hacker alone misses the bug where a normal user pastes the wrong thing and the server 500s.

## 3. The loop each persona runs

```text
recon (read ASM slices, never the whole repo)
  → hypothesize (one attack, one sentence, one surface)
  → attempt (local build, bwrap --unshare-net, loopback only)
  → verify  (FAIL_BEFORE must reproduce; PASS_AFTER must hold)
  → classify (confirmed / unknown / duplicate / not-a-bug)
  → patch + save regression test
  → re-run the same attack as a gate
  → update coverage
```

This is the shape the credible prior art converged on: Project Zero's Big Sleep combined LLM reasoning with fuzzing and found a real SQLite overflow before release ([project zero](https://googleprojectzero.blogspot.com/2024/10/from-naptime-to-big-sleep.html)); PentestGPT showed the LLM planning loop works but execution must be tooled ([arxiv 2308.06782](https://arxiv.org/abs/2308.06782)); XBOW sells autonomous pentesting on one promise — **validated exploits, not alerts** ([xbow.com](https://xbow.com/)).

Verification gate is the product. `0 unverified alerts in the Confirmed tier` is already the repo's kill number ([PRD.md](/home/abullah/Documents/agent-lean/quel/docs/PRD.md:91)). A claim without a reproduced PoC is `Unknown`, never `Confirmed`.

## 4. Trust rails (non-negotiable, visible in the UI)

| Rail | Rule |
|---|---|
| Scope fence | only the local build / dev server on `127.0.0.1`; any non-loopback host is refused before a request is made |
| No production | production URLs are rejected at input, not at runtime |
| No egress | `bwrap --unshare-net` except loopback; model calls are the only outbound traffic |
| No destructive acts | deny list: drop/truncate, delete users, mass mail, key rotation, anything billing |
| Budget | hard daily cap + per-run cap; the loop pauses itself at the cap and says so |
| Kill switch | one click stops every persona; also stops paid calls immediately |
| Audit log | every attempt, tool call, model call, diff and cost is appended locally and exportable |

These rails are a card in the UI, not a settings page nobody opens: *"what is this thing allowed to do to my app"* must be answerable on the Security screen.

## 5. Screen plan (Lab → Security)

Fits the existing 1110 × ~620 panel, third sub-tab after Arena and Rater. No new rail tab; rail icon gains an unread-confirmed badge later.

```text
┌ Lab  Adversarial Security Lab  /  Local preview                      × ┐
│  Arena    Rater    Security                                           │
├───────────────────────────────────────────────────────────────────────┤
│ ● Standing team · 3 personas · sweep 15 min · next 04:12              │
│   $0.41 of $2.00 today        [ Pause ]   [ Sweep now ]               │
│   Rails: local only · no egress · no deletes · $2/day · kill switch ▾ │
├───────────────────────────────────────────────────────────────────────┤
│ ┌Clumsy────┐ ┌Power─────┐ ┌Kiddie────┐ ┌Targeted──┐ ┌Insider───┐     │
│ │ probing  │ │ idle      │ │ probing  │ │ blocked   │ │ paused    │     │
│ │ 12 tried │ │ 4 tried   │ │ 31 tried │ │ 0 tried   │ │ 6 tried   │     │
│ │ 1 found  │ │ 0 found   │ │ 0 found  │ │ needs $   │ │ 2 found   │     │
│ └──────────┘ └───────────┘ └───────────┘ └───────────┘ └───────────┘   │
├───────────────────────────────────────────────────────────────────────┤
│ FINDINGS      2 confirmed · 1 unknown · 2 fixed      [ All ▾ ]       │
│  HIGH   auth     Session survives logout          ev_s3 · 2h  [Patch]│
│  MED    uploads  Filename traversal in attachments ev_s7 · 5h        │
│  ?      billing  Coupon reuse on downgrade        needs a human ▸    │
├───────────────────────────────────────────────────────────────────────┤
│ LIVE ATTEMPTS                                   42 today · persona ▾  │
│  11:42  Clumsy   4 MB paste into ticket title  → 500 on POST          │
│  11:39  Kiddie   invite consent bypass         → blocked · no PoC     │
│  11:31  Targeted cookie replay after logout    → CONFIRMED · ev_s3    │
├───────────────────────────────────────────────────────────────────────┤
│ COVERAGE  auth ✓ · uploads ✓ · api ✓ · billing ? · files ? · agent ?  │
│           62% tested · 3 surfaces never attacked                      │
└───────────────────────────────────────────────────────────────────────┘
```

### 5.1 Sections and behaviour

| Section | Contents | Actions |
|---|---|---|
| **Status card** | run state pill (running / paused / budget stop / offline), cadence, next sweep, budget meter | `Pause`/`Resume`, `Sweep now`, expand `Rails` |
| **Persona strip** | 5 mini cards: glyph, state, attempts, found; selected = accent border; `blocked` shows why (`needs $`, `consent`) | click filters findings + feed; `Start` on a blocked paid persona shows its cost first |
| **Findings** | confirmed → unknown → fixed, sorted by severity; expand shows `FAIL_BEFORE` / `PASS_AFTER` mono pair + evidence id | `Patch + test` (applies fixture patch, flips to fixed), `Not a bug` (reason chips: duplicate / intended / needs human) |
| **Live attempts** | last 4 rows: time, persona, one-line action, outcome chip `PASS / FAIL / BLOCKED / UNKNOWN` | filter by persona; `42 today` counter |
| **Coverage** | 8 surfaces, each `✓ tested / ✗ found / ? untested` | none — read-only honesty strip |
| Footer | `fixture · no real attacks` while the engine is mocked | — |

### 5.2 States to implement

1. **Not started** — consent card instead of the strip: scope, budget, rails summary, `[Start standing team]`.
2. **Running** — green pulse pill, `next 04:12`, attempts present.
3. **Paused by user** — grey pill, `Resume`.
4. **Paused by budget** — warn banner `Daily cap reached · resumes 00:00`, paid personas show `blocked`, `$0` personas keep running.
5. **No provider** — only Clumsy/Kiddie local checks run; Targeted/Insider show `needs key`.
6. **Rails rejected an action** — that row appears in the feed as `BLOCKED` with the rail name (`scope fence`, `deny list`). This is the visible proof the fence works.

### 5.3 Data (fixtures, no I/O)

```rust
struct Persona { name, glyph, tier: Free|Student|Frontier,
                 posture: Idle|Probing|Blocked, attempts: u16, confirmed: u16, last: &'static str }
enum Outcome { Pass, Confirmed(usize), Blocked(&'static str), Unknown }
struct Attempt { at: &'static str, persona: usize, action: &'static str, outcome: Outcome }
struct Finding { id: &'static str, title, surface, severity: Critical|High|Med|Low,
                 persona: usize, age: &'static str, evidence: [&'static str; 2],
                 status: Confirmed|Fixed|Unknown|Dismissed }
struct Surface { name, cells: [Coverage; 5] }   // Clear | Found | Untested
```

Seed: 5 personas, 10 attempts, 4 findings (2 confirmed, 1 unknown, 1 fixed), 8 surfaces → `62%` coverage.

### 5.4 Logic worth testing (one assert test)

- `coverage %` = tested cells / total cells, and `untested` count matches,
- severity sort order Critical > High > Med > Low,
- persona+status filter counts,
- `Patch + test` moves one finding Confirmed → Fixed and flips its coverage cell without touching others.

### 5.5 Files

| File | Change |
|---|---|
| `ui/src/lab/security.rs` | new sub-mode (personas, findings, feed, coverage, rails) |
| `ui/src/lab/mod.rs` | enable the third tab instead of the disabled stub |
| `ui/src/app.rs` | optional later: unread badge on the Lab rail icon |

## 6. What the screen must never do

- Show a finding as Confirmed without a reproduced PoC.
- Show "secure" for an untested surface — `?` or nothing, never `✓`.
- Hide the cost of a paid persona behind a click, or run one without the cap.
- Run against anything but loopback, or keep running after the kill switch.
- Imply 24/7 while the app is closed and the loop is mock/fixtures — the footer says so.

## 7. Metrics the UI exposes (and the backend will fill)

`attempts/day`, `confirmed/attempts`, `median time to patch (MTTR)`, `coverage %`, `$ per confirmed finding`, `false-positive rate in Confirmed (target 0%)`.
Kill numbers from the repo: full scan `<$0.50`, PR diff `<$0.05`, `0%` unverified alerts.

## 8. Build order

1. **UI with fixtures (now):** all five sections, the six states above, patch/dismiss, filters, rails card. One assert test. No new crate.
2. **Engine seam:** `security.*` messages on the existing `Backend` boundary; UI only sees events (`attempt`, `finding`, `coverage`, `budget`).
3. **First real loops:** Stage 1 free checks (gitleaks/osv/semgrep), then Clumsy input replay in `bwrap`, then the verifier.
4. **Paid personas:** Targeted attacker (frontier) only after the verifier proves `FAIL_BEFORE`, because that is what keeps the false-positive rate at zero.
5. **Rail badge** for unread confirmed findings.

## 9. Risks / kill criteria

- **Alert fatigue** — one unverified finding shown as broken destroys trust; the verifier gate is mandatory, and `Unknown` must look different, not scarier.
- **Scope creep into a pentest toy** — if it can't run unattended inside the caps, it's a demo, not a product.
- **Cost drift** — nightly deep sweeps at $0.45 × 30 = $13/mo of background spend; the cap and the digest must make that visible, and default to weekly until the user chooses nightly.
- **Destructive accident** — rails, `bwrap`, deny list, and a kill switch before any paid persona ships.
- Kill the live feed if users only read findings after 20 sweeps; keep coverage + digest, which is what makes "24/7" meaningful.

## 10. Out of scope for this step

- Actually attacking anything, network access, provider calls, `bwrap` wiring.
- Background daemon while the overlay is closed (state model only).
- Auto-merging patches; `Patch + test` stays a fixture until the engine exists.
