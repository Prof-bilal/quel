#!/usr/bin/env bash
# One command to verify Quel end to end:
#   1. quel-core tests
#   2. quel-tui tests
#   3. release workspace/helper builds
#   4. Warden safety suite (base terminal vs Quel + Warden)
# Usage: bash scripts/verify.sh
# Env: QUEL_VERIFY_OUT=/path/to/results (default: a fresh temp directory)
set -uo pipefail
cd "$(dirname "$0")/.."

OUT="${QUEL_VERIFY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/quel-verify.XXXXXX")}"
mkdir -p "$OUT"
SAFETY_OUT="$OUT/safety"
mkdir -p "$SAFETY_OUT"

fail=0
run_step() {
  local name="$1"
  shift
  local start
  start=$(date +%s)
  echo
  echo "==> [$name] $*"
  "$@"
  local rc=$?
  local dur=$(( $(date +%s) - start ))
  if [ "$rc" -eq 0 ]; then
    echo "==> [$name] PASS (${dur}s)"
  else
    echo "==> [$name] FAIL (${dur}s, rc=$rc)" >&2
    fail=1
  fi
}

echo "Quel verification results: $OUT"

run_step core-tests cargo test -p quel-core
run_step tui-tests cargo test -p quel-tui
run_step release-build cargo build --release --workspace
run_step release-helper-build cargo build --release --example quel_safety_probe --bin quel-pool-bridge
run_step safety-checks env -u WARDEN_AUDIT_TRACE -u WARDEN_TRACE \
  bash bench/run_safety_bench.sh "$SAFETY_OUT" "$SAFETY_OUT/safety_results.csv"

echo
if [ "$fail" -eq 0 ]; then
  echo "VERIFY PASS: core tests, TUI tests, release builds, safety checks"
else
  echo "VERIFY FAIL: see failed step(s) above" >&2
fi
exit "$fail"
