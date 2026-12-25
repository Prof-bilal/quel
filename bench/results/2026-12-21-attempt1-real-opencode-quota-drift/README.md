# Attempt 1 — real `opencode` free provider + Devin version drift

This directory preserves the exported evidence from the first 2026-12-21 multi-runtime run:

- `opencode` used the real free model `opencode/deepseek-v4.1-flash-free`. It hit
  `FreeUsageLimitError` mid-run, so some runs are marked `INVALID (quota)` and excluded from
  medians. Some valid runs did complete before the quota limit (see `results.csv`).
- Devin auto-updated itself from `3000.17.20 (5f23852263c1)` to `3000.17.27 (42de450d5a72)`
  mid-run at 10:11. The harness's version lock refused to mix CLI versions; the remaining
  Devin runs failed with a version-mismatch error.
- The raw JSON directory from attempt 1 was accidentally removed during cleanup before the
  final rerun; this CSV, safety CSV, and full run log are preserved as evidence. The final
  canonical results in `../2026-12-21-multi-runtime/` use the locked new Devin version and a
  local mock provider for opencode because the free quota was exhausted.
