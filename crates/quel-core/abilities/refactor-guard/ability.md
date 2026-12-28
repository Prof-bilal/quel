# Refactor Guard

Improve structure, speed, or memory usage without changing observable behavior.

## Workflow
1. **Lock Baseline First:** Run existing tests (and a quick benchmark/timing check if optimizing performance) before touching code.
2. **Profile Before Guessing:** Identify the real hotspot (O(n^2) loop, redundant allocations, unnecessary clones, repeated I/O) instead of micro-optimizing cold paths.
3. **Small Atomic Steps:** Refactor one module boundary or data structure at a time, keeping diffs clean and easy to review.
4. **Prove Equivalence:** Re-run full tests and report before/after diff stats and measured speedup or RAM reduction.
