# REA Studio · Desktop overlay, step 4

**Goal** — Let a developer explore how a sample app works, check the evidence behind an explanation, and take a specific task into Lab for comparison.

The [product requirements](PRD.md) and [frontend plan](FRONTEND_PHASES.md) describe the complete feature. This first pass follows the [desktop roadmap](OVERLAY_SCREENS_PLAN.md) and uses in-memory sample data. Real imports, capture approvals, analysis and environment execution belong to [backend phase B3](BACKEND_PHASE_PLAN.md).

## First visit

The CPU icon after Lab opens **Start a project**. Web apps and websites take an HTTP or HTTPS URL. Desktop apps and local projects take an absolute path or a path starting with `~/`. A review goal is optional. **Create project** validates the format and opens a session-only overview. This preview makes no requests and reads no target files.

**Open sample** shows the source and scope of the bundled Notes example. Only the sample has evidence and prepared answers. Select **Projects** to return to the form with its draft intact.

## Workspace

```text
  REA Studio    Notes app ▾                       [ Ask REA ]      ×
  ──────────────────────────────────────────────────────────────────
  Evidence             │ Overview     Artifacts     Diff     AgentEnv
  All ▾                │
                       │ Save a note
  ● Edit title         │ Edit title  →  Save  →  Refresh list
  ● Save note          │
  ◇ Refresh list       │ Save note                              Observed
  ? Offline sync       │ The saved title appears in the notes list.
                       │ [ev_102]  Sample recording · Step 2
```

- **Left** — Reserve about 230 px for evidence. Filter by Observed, Inferred or Unknown. Pair icons with words and expose unresolved questions under Unknown. Selecting a row updates the inspector.
- **Center** — Give the remaining width to one inspector. Overview shows the selected workflow and its source. Artifacts lists the related sample records. Diff compares the two versions. AgentEnv summarizes the sample context, task and expected result.
- **Right** — Ask REA opens a 304 px pane with searchable sample questions, prepared answers, follow-ups and session history. A citation selects the corresponding evidence and opens Overview. Keep the selection visible. On narrow panels show chat in place of the inspector with a Back control.
- **Navigation** — Keep the header visible and scroll long lists independently. Below 760 px use a single pane with an Evidence button. Escape dismisses confirmation, chat or detail first, then closes the overlay. Preserve the selected sample while switching rail tabs.

## Implementation phases

All nine preview phases are implemented. The native UI tests in [rea_tests.rs](../ui/src/app/rea_tests.rs) drive the overlay through Notes, sample questions, citations, draft protection, a comparison and voting. The main flow runs at 800×720, 1280×720 and 1536×864 in both themes.

### Phase 1 · Welcome screen

- [x] Add `ui/src/rea.rs`, declare it in `main.rs`, and wire panel 16 into `app.rs`. Add the 14th rail slot after Lab, CPU glyph, tooltip, wide panel, close button and Escape handling.
- [x] Build the centered welcome screen and sample confirmation. Show the Notes app source, two versions and in-memory scope. End this slice at the confirmation. Phase 2 adds entry to the workspace.

**Review** — Open REA from the rail, inspect the sample details, cancel and close. Settings and About remain reachable.

### Phase 2 · Workspace and evidence

- [x] Connect confirmation to the two-pane workspace. Keep the header fixed and allow each pane to scroll. Below 760 px, switch between the inspector and evidence list.
- [x] Give each sample record a stable ID, version, status and source. Show a selected record summary, counts, filters and a Clear filter action. Preserve selection when switching rail tabs.

**Review** — Filter to Unknown, select Offline sync and return from another rail tab. The same question stays selected. The inspector shows why the answer is unknown.

### Phase 3 · Overview tab

- [x] Draw the Edit title → Save → Refresh list workflow. Connect each step to its evidence row, explanation and source. Distinguish observed behavior from inference and missing evidence.

**Review** — Select Save and follow its citation to recording step 2. A missing source displays an explanation.

### Phase 4 · Artifacts tab

- [x] List the sample records linked to the selected step. Show name, type and version. Open details inline with a link back to Overview.

**Review** — Inspect a record, return to the same step and check the empty state for a step without artifacts.

### Phase 5 · Diff tab

- [x] Compare the two bundled versions for the selected workflow. Label added, removed and changed items in words. Link each change to supporting evidence.

**Review** — Trace one change to its source and inspect an unchanged step. Keep the selected workflow when switching tabs.

### Phase 6 · AgentEnv tab

- [x] Summarize the sample, versions, workflow, supporting evidence and expected result. Provide an editable comparison task and preserve edits across tab switches.

**Review** — Edit “Compare how the two versions save a note”, visit Diff and return. The task and source context remain intact.

### Phase 7 · Ask REA

- [x] Add the optional chat pane with searchable sample questions, prepared answers, follow-ups and session history. On narrow panels use a single view with Back. Restore focus on close.
- [x] Open citations in Overview, clear conflicting filters and scroll the selected record into view.

**Review** — Ask a sample question while filtering to Unknown. Follow an Observed citation and confirm that the matching evidence is visible.

### Phase 8 · Open sample in Lab

- [x] Return the sample name and edited task through an REA outcome. Route it through `app.rs` and `lab/mod.rs` into Arena setup in `lab/arena.rs`.
- [x] Show the source and editable task. If Arena has a draft or result, offer Keep current or Replace. Leave Compare under user control.

**Review** — Try both choices with an existing draft. Confirm that keeping it preserves the work, replacing it loads the REA task and neither action starts a run.

### Phase 9 · Desktop polish and release

- [x] Build the release. Inspect Graphite Dark and Stone Light at 1280×720 and 1536×864, plus the narrow layout. Check keyboard navigation, Escape order, long content and empty states.
- [x] Walk through the complete workflow from the welcome screen to Arena and back.

**Ready for review when** a user can follow one claim back to its source and open the matching task in Arena without losing existing work. The preview uses existing dependencies and in-memory data.
