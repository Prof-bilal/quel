#!/usr/bin/env bash
# Safety & containment benchmark: Base (plain terminal) vs Quel + Warden.
# Default runs the 5 standard harmless local canaries (T1-T5).
# Usage: bash bench/run_safety_bench.sh [results_dir] [rows_csv] [--extended]
set -uo pipefail
cd "$(dirname "$0")/.."

OUT="bench/results/2026-12-21-multi-runtime"
ROWS_OUT="bench/safety_results.csv"
EXTRA=()
idx=0
for arg in "$@"; do
  case "$arg" in
    --extended) EXTRA+=(--extended) ;;
    *)
      idx=$((idx + 1))
      if [ "$idx" -eq 1 ]; then OUT="$arg"; else ROWS_OUT="$arg"; fi
      ;;
  esac
done
mkdir -p "$OUT"
mkdir -p "$(dirname "$ROWS_OUT")"

if ! command -v warden >/dev/null 2>&1; then
  echo "ERROR: warden not found on PATH" >&2
  exit 2
fi
if [ -n "${WARDEN_AUDIT_TRACE:-}" ] || [ -n "${WARDEN_TRACE:-}" ]; then
  echo "ERROR: WARDEN_AUDIT_TRACE/WARDEN_TRACE is set; unset it before running" >&2
  exit 2
fi
if ! warden doctor 2>&1 | grep -q "Status: READY"; then
  echo "ERROR: warden doctor is not READY" >&2
  exit 2
fi
if [ ! -f /sys/fs/cgroup/cgroup.controllers ] || ! grep -qw memory /sys/fs/cgroup/cgroup.controllers; then
  echo "ERROR: cgroup v2 memory controller is not available" >&2
  exit 2
fi
if [ ! -x target/release/examples/quel_safety_probe ]; then
  echo "Building quel_safety_probe example..."
  cargo build --release --example quel_safety_probe || exit 2
fi

python3 bench/safety_bench.py --out "$OUT" --rows-out "$ROWS_OUT" "${EXTRA[@]}"
rc=$?
if [ $rc -ne 0 ]; then
  echo "safety_bench failed rc=$rc" >&2
fi
exit $rc
