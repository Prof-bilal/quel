#!/usr/bin/env bash
# Runs the measured arms from docs/TODAY_BENCHMARK_PLAN.md in alternating order:
#   base 1, quel 1, quel 2, base 2, base 3, quel 3
# Usage: bash bench/run_full_bench.sh [out_dir] [gap_seconds] [spec ...]
# Example (only remaining runs): bash bench/run_full_bench.sh bench/results/2026-12-19 60 "base 2" "base 3" "quel 3"
set -u
cd "$(dirname "$0")/.."
OUT="${1:-bench/results/2026-12-19}"
GAP="${2:-60}"
shift 2 || true
if [ "$#" -gt 0 ]; then
  SPECS=("$@")
else
  SPECS=("base 1" "quel 1" "quel 2" "base 2" "base 3" "quel 3")
fi
for spec in "${SPECS[@]}"; do
  set -- $spec
  echo "=== $(date +%T) START arm=$1 run=$2 ==="
  python3 bench/quel_ram_bench.py --arm "$1" --run-id "$2" --out "$OUT"
  rc=$?
  echo "=== $(date +%T) END arm=$1 run=$2 exit=$rc ==="
  sleep "$GAP"
done
echo ALL_DONE
