# Bug Finder

Hunt real runtime defects and future fragility—skip cosmetic lint nitpicks.

## Inspection Checklist
1. **State & Index Drift:** Off-by-one indices, stale UI selection after reload, non-idempotent DB inserts, missing transactions.
2. **Concurrency & Timing:** Race conditions, coarse-clock test flakes, unguarded shared state, deadlocks.
3. **Boundary & Error Paths:** Empty inputs, missing env vars, null/None panics, swallowed errors, partial writes.
4. **Security & Isolation:** Auth bypasses, IDOR, path traversal, unsanitized shell/SQL inputs, leaked secrets.
5. **Future Fragility:** Tight coupling or implicit assumptions that will break when the next feature lands.

## Output Format
Rank findings `P0` (active break/security) → `P1` (edge-case failure) → `P2` (fragility). For each bug give: exact `file:line`, concrete trigger/repro, root cause, and minimal surgical fix.
