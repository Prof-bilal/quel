#!/usr/bin/env bash
# Safety & containment benchmark: Base (plain terminal) vs Quel + Warden.
# Usage: bash bench/run_safety_bench.sh [results_dir]
set -uo pipefail
cd "$(dirname "$0")/.."

OUT="${1:-bench/results/2026-12-20-final}"
mkdir -p "$OUT"

if ! command -v warden >/dev/null 2>&1; then
  echo "ERROR: warden not found on PATH" >&2
  exit 2
fi
if ! warden doctor >/dev/null 2>&1; then
  echo "ERROR: warden doctor failed" >&2
  exit 2
fi
if [ -n "${WARDEN_AUDIT_TRACE:-}" ]; then
  echo "ERROR: WARDEN_AUDIT_TRACE is set; unset it before running" >&2
  exit 2
fi
if [ ! -x target/release/examples/quel_safety_probe ]; then
  echo "Building quel_safety_probe example..."
  cargo build --release --example quel_safety_probe || exit 2
fi

python3 bench/safety_bench.py --out "$OUT"
rc=$?
if [ $rc -ne 0 ]; then
  echo "safety_bench failed rc=$rc" >&2
fi
exit $rc
