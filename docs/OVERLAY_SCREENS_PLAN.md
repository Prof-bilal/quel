# Quel Overlay Screens Plan — rail tabs, one by one

> Target: the desktop overlay (`quel-ui`, no flags), not the dashboard window.
> New screens are rail tabs or sub-modes like **Org Board / Channels / Mind & Taste / AgentTube / Lab**, rendered inside the existing 18 px panel card. No new dependencies, no backend — static fixtures + `State`, same as `board.rs` / `agent_tube.rs`.

## 0. How a tab is added (the shell contract)

All of this is in [ui/src/app.rs](/home/abullah/Documents/agent-lean/quel/ui/src/app.rs):

| Piece | Where | Change per new tab |
|---|---|---|
| `RAIL` slot list | 14 | add the id to the array where the icon should sit |
| id constant | 9–12 | `const LAB: usize = 15;` (8–10 stay reserved for mascot shortcuts) |
| name / tooltip | ~622 | add a `match` arm in the `name` block |
| icon | ~655 | add the id to the phosphor-glyph branch (no PNG asset) |
| wide panel width | ~600 | add id → `Some(LAB \| REA \| …) => 1110.` |
| panel corner radius | ~714 | add id to the 18 px list |
| ESC / back | ~569 | `&& !(self.panel == Some(LAB) && self.lab.back())` |
| panel render branch | ~745 | `else if wide == Some(LAB) { … }` |
| title fallback | ~784 | add id to the title `match` |
| handoff restore | 309 | nothing — ids are stable and persisted as-is |

Shared widgets live in [ui/src/ui_kit.rs](/home/abullah/Documents/agent-lean/quel/ui/src/ui_kit.rs): `card`, `inset`, `field`, `chip`, `meter`, `pill`, `primary`, `ghost`. New screens use these instead of hand-rolled frames.

Rail math: **14 slots**, including REA after Lab. At the 575 px rail limit the button radius is about 17 px.

## 1. Order of work

| # | Screen | Container | Status |
|---|---|---|---|
| 1 | **Lab — A/B Arena** (+ task bar, streaming, vote) | `Lab` tab | **done** |
| 2 | **Lab — UI/Backend Rater** | same tab, sub-mode | **done** |
| 3 | **Lab — Security Lab (standing red team)** | same tab, sub-mode | **done — fixture UI** |
| 4 | **[REA Studio](REA_STUDIO_PLAN.md)** | new `REA` tab | **done · nine preview phases** |
| 5 | **Providers & quota polish** | exists (panel 4) | next |
| 6 | **Settings, full** | exists (panel 6) | later |
| 7 | **Onboarding wizard** | first-run card | later |
| 8 | **Knowledge Base / RAG** | `Knowledge` tab | optional |

Lab is one tab with sub-modes, matching [FRONTEND_PHASES.md](/home/abullah/Documents/agent-lean/quel/docs/FRONTEND_PHASES.md) F5. Three separate rail icons would crowd the rail and duplicate the doc.

---

## 2. Step 2 — Lab Rater (shipped)

### 2.1 Why this one next

- It is the only screen in the plan that reuses what step 1 already built: same panel, same cards, same meters, same blind/verdict language.
- It adds the missing **sub-tab row**, which Security then drops into for free.
- It is the first screen with a real side effect (`Teach taste` writes an existing Taste rule), so it proves the `Outcome { close, teach }` seam before REA needs a cross-tab handoff.

No new rail slot, no width/radius change, no new crate.

### 2.2 Wireframe (inside the existing 1110 px panel)

```text
┌ Lab   UI & Backend Rater  /  Local preview                          × ┐
│  Arena     Rater     Security*                                      │  * disabled until step 3
├─────────────────────────────────────────────────────────────────────┤
│ Rate:  [Lab panel]  [POST /tickets]  [Onboarding modal]   11 checks │
├─────────────────────────────────────────────────────────────────────┤
│ STAGE 1 · DETERMINISTIC · $0                            9/10 pass   │
│   ✓ axe contrast     AA 4.8:1      ✓ keyboard reach     ok          │
│   ✓ overflow         0 px          ✗ SQL EXPLAIN        seq scan    │
│   ✓ clippy           0 warnings    ✓ p95                84 ms       │
│   └ FAIL_BEFORE  Seq Scan on tickets (rows=412k, cost=9,120)        │
│     PASS_AFTER   Index Scan using tickets_created_idx (0.31 ms)     │
├─────────────────────────────────────────────────────────────────────┤
│ STAGE 2 · CROSS-FAMILY JUDGE · $0.002            [ Run judge ]      │
│   Quality        94        ┌ Desktop │ Mobile ┐                     │
│   Clarity        88        │  ▢▢▢  nav         │                     │
│   Consistency    91        │  ▢▢▢▢ cards       │                     │
│   Accessibility  96        │  ▢▢▢  footer      │                     │
│   Slop-free      78        └───────────────────┘                    │
│   total 90/100 · Ship        [Auto-fix $0.002]  [Teach taste]       │
└─────────────────────────────────────────────────────────────────────┘
```

### 2.3 Sub-tab row

- Three text tabs under the header: `Arena  Rater  Security`.
- Selected tab: `p.accent_text` + 2 px accent underline; others `p.fg_secondary`.
- `Security` is rendered disabled (muted, no hover) until step 3 ships, then it just becomes clickable.
- Mode is remembered in `Lab` (`enum Mode { Arena, Rater, Security }`), so `back()` and Esc work:
  - mode ≠ Arena → go back to Arena, stay open.
  - Arena → clear promote/notice/freeze, then close (today's behaviour).
- Header sub-line follows the mode: `A/B Model Arena / Local preview` → `UI & Backend Rater / Local preview`.

### 2.4 Fixtures (3 rate targets, no I/O)

```rust
struct Check  { name: &'static str, pass: bool, detail: &'static str }
struct Lens   { name: &'static str, score: u8, weight: f32 }
struct Target { name, kind, checks: [Check; 6], lenses: [Lens; 5], fail: Option<&'static str>,
                fixed: [Check; 6] }   // stage-1 output after Auto-fix
```

| Target | Failing check | Stage-2 total | Verdict |
|---|---|---|---|
| `Lab panel` (UI) | — | 92 | Ship |
| `POST /tickets` (Backend) | SQL EXPLAIN → seq scan | 90 → 95 after fix | Fix then ship |
| `Onboarding modal` (UI) | contrast + focus trap | 61 | Reject |

- Lens weights: Quality .35, Clarity .20, Consistency .20, Accessibility .15, Slop-free .10.
- Verdict thresholds: `≥ 90` Ship (pass), `75–89` Fix then ship (warn), `< 75` Reject (danger).
- `kind` is shown as a `pill` (`UI` / `Backend`) next to the target name.

### 2.5 Behaviour / states

| Control | Effect |
|---|---|
| Target chips | switch fixture; resets Stage 2, Auto-fix state and teaching row |
| Stage 1 rows | results visible immediately (deterministic, $0). Failing row expands its `FAIL_BEFORE` block inline |
| `Run judge` | reveals Stage 2 lenses + total. Until pressed, Stage 2 shows the 5 lens names greyed and `—` values |
| Desktop / Mobile | two chips, swap the static wireframe; no real rendering |
| `Auto-fix $0.002` | applies the fixture fix: failing rows flip to pass, the inline diff appears, total re-scores, button becomes `Re-run · $0` |
| `Teach taste` | inline row: lens picker + one-line rule field + `Save` → emits `teach: Some("Rater · <lens>: <rule>")` |
| `Save` in teach row | cleared row + notice `Taste rule saved · <lens>`; App writes it |

State kept in `Lab`: `mode`, `target`, `judged: bool`, `mobile: bool`, `fixed: bool`, `teaching: Option<usize>`, `rule: String`, `notice: Option<String>`. No persistence, no disk writes.

### 2.6 The one real side effect

`Lab::show` returns `Outcome { close: bool, teach: Option<String> }` instead of `bool`.
In [app.rs](/home/abullah/Documents/agent-lean/quel/ui/src/app.rs:745):

```rust
let outcome = self.lab.show(ui, self.palette, true);
if let Some(rule) = outcome.teach {
    self.taste.learn(&mut self.state.taste, &rule);   // existing public fn
    self.persist();                                    // existing
}
if outcome.close { self.panel = None; }
```

That is the same path a rejected Morning Brief already takes, so the rule shows up in Mind & Taste immediately. Nothing new is stored.

### 2.7 Files

| File | Change |
|---|---|
| `ui/src/lab/mod.rs` | new: `Mode`, header, sub-tab row, dispatch, `Outcome`, `back()` |
| `ui/src/lab/arena.rs` | moved verbatim from `lab.rs` (tests included) |
| `ui/src/lab/rater.rs` | new: targets, score math, both stages, wireframe, teach row |
| `ui/src/app.rs` | `Lab` import path, `outcome.teach` handling (~745) |
| `ui/src/main.rs` | `mod lab;` now points at the directory |

Split now, not later: one file would pass ~800 lines with three modes.

### 2.8 Test (one assert test, in `rater.rs`)

- weighted score of each fixture matches the wired default and the post-fix value,
- verdict thresholds at 89 / 90 / 74 / 75,
- `pass_count` counts only passing checks,
- Auto-fix clears exactly the failing checks.

### 2.9 Definition of done

1. `cargo build --release` clean, no new warnings.
2. `cargo test` — new test passes; the 19 known stale `app::tests` rail-coordinate failures stay unchanged.
3. Overlay launched on Lab: Arena still works, Rater opens, sub-tabs switch, Esc returns to Arena then closes.
4. Fits the 700 px panel with no clipped buttons; reads in Graphite Dark and Stone Light.
5. `Teach taste` adds one rule visible in Mind & Taste after one action.

---

## 3. Step 3 — Lab Security: standing red team (fixture UI shipped)

Full plan: [SECURITY_LAB.md](/home/abullah/Documents/agent-lean/quel/docs/SECURITY_LAB.md).

Not a one-shot scan. Five persona agents (Clumsy user, Power user, Script kiddie, Targeted attacker, Abusive insider) keep attacking the local build on a cadence, and only PoC-verified findings reach the Confirmed tier.

- Status card: run state, cadence, next sweep, budget meter, `Pause` / `Sweep now`, expandable rails (local only · no egress · no deletes · cap · kill switch).
- Persona strip: 5 mini cards with state, attempts, found; click filters the rest of the screen.
- Findings: severity + surface + `FAIL_BEFORE / PASS_AFTER`, `Patch + test`, `Not a bug`.
- Live attempts: 4 rows, outcome chips `PASS / FAIL / BLOCKED / UNKNOWN`.
- Coverage strip: 8 surfaces, `62% tested · 3 never attacked` — untested never renders as secure.
- Enables the third Lab sub-tab; no new rail slot. The current screen is fixture-only: starting the team and its controls demonstrate the planned flow but do not launch real agents or attacks. Engine work remains separate.

## 4. Later screens (unchanged scope)

### 4.1 REA Studio (`ui/src/rea.rs`, new `REA` tab)
Follow the [nine implementation phases](REA_STUDIO_PLAN.md#implementation-phases). Start with a sample, inspect evidence, then open the sample environment in Arena. Keep chat collapsible so the inspector has room.

### 4.2 Providers & quota (no new tab)
Panel 4 already has list + connect + local-model form in [app/providers.rs](/home/abullah/Documents/agent-lean/quel/ui/src/app/providers.rs). Polish pass only: contrast, spacing, hover, empty state, `ui_kit` adoption.

### 4.3 Settings, full (panel 6)
Sections as `p.bg_card` blocks: Appearance, Default hyperparameters, Secrets vault (link to panel 4), Data export/import, Proxy, Offline license.

### 4.4 Onboarding (no tab)
3-step card over the rail when `State::first_run`: Role pack → Alive/Low → Provider connect. Dismiss writes `first_run = false`; rerunnable from About.

### 4.5 Knowledge Base / RAG (optional)
Only if kept despite PRD folding it into Stack & Docs: source list, add-source row, chunk count, `Rebuild index` mock.

---

## 5. Definition of done per tab

1. `cargo build --release` clean (no new warnings).
2. One assert-based test for any real logic (score math, filter counts, unknown count) — same style as `board.rs` / `taste.rs`.
3. Overlay launched, tab clicked: opens, closes with `×` and Esc, survives resize, reads in Graphite Dark and Stone Light.
4. Nothing written to disk except existing `ui-v1.json`.
5. Ponytail check: no abstraction, no new crate, no config key without a consumer.

## 6. Explicitly out of scope

- Dashboard changes (`dashboard.rs` placeholders stay as they are).
- Backend/daemon calls, file ingestion, real model runs or provider requests.
- `egui_tiles` split panes — fixed layouts inside one panel.
- New icons/assets — phosphor glyphs only.
