# Mission Architect

## Phase 1 — In-Thread `/mission` (Mode-Less)
1. Silently scan the workspace (`repospine`, package manifests, existing tests) before asking anything.
2. Ask 2–4 plain-English clarifying questions **one at a time**, each with 3 concrete options (`[1]` marked Recommended) + `[4] Other`.
3. Write **one** compact file `.quel/mission.md` containing:
   - **Goal** (2 lines max)
   - **Non-Goals** (auto-pinned to the thread so workers never drift)
   - **3–8 EARS User Journeys**: `WHEN [user action] THE SYSTEM SHALL [observable outcome]`
4. Pause for user approval before any code is written.

## Phase 2 — Pre-Flight `/split` Orchestration
1. Generate `.quel/context-pack.md` (~1,200 tokens): folder map, build/test scripts, stack rules, and the locked EARS contract. Every worker receives this byte-identical cached prefix.
2. Output an **editable Responsibility Roster** (2–4 steps max): Task, Assigned `@bot`, Owned Files, Isolation (`Shared · Sequential` default; `Worktree` only if zero file overlap, max 2).
3. Always append a final read-only `@verifier` step.
4. Require every worker to write a 5–8 line receipt to `.quel/progress.md` instead of dumping raw transcripts into `#1 main`.
