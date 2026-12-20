#!/usr/bin/env bash
# One command for the full benchmark:
#   1. preflight + locked environment metadata
#   2. performance/resource benchmark conditions A-G (3+ runs each, alternating)
#   3. safety & containment suite (Base vs Quel+Warden)
#   4. bench/results.csv + median summary
#
# Usage: bash bench/run.sh [results_dir]
# Env:   RUNS=3 (runs per condition, >=3)   RUN_GAP=20 (cooldown seconds, 20-30)
set -uo pipefail
cd "$(dirname "$0")/.."

OUT="${1:-bench/results/2026-12-20-final}"
RUNS="${RUNS:-3}"
RUN_GAP="${RUN_GAP:-20}"
MODEL="${MODEL:-opencode/deepseek-v4.1-flash-free}"
PROMPT="${PROMPT:-Inspect this project top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does.}"
TIMEOUT="${TIMEOUT:-120}"

log() { echo "[$(date +%T)] $*"; }
die() { echo "ERROR: $*" >&2; exit 2; }

mkdir -p "$OUT"

# ---------------------------------------------------------------- preflight
if [ -n "${WARDEN_AUDIT_TRACE:-}" ]; then
  die "WARDEN_AUDIT_TRACE is set; unset it before running"
fi
command -v opencode >/dev/null 2>&1 || die "opencode not found on PATH"
command -v warden >/dev/null 2>&1 || die "warden not found on PATH"
warden doctor 2>&1 | grep -q "Status: READY" || die "warden doctor is not READY"
OC_VER="$(opencode --version 2>/dev/null | tr -d '\r\n')"
[ -n "$OC_VER" ] || die "could not read opencode --version"
log "preflight ok: opencode=$OC_VER warden=$(command -v warden) trace=unset"

# Write/verify locked metadata (also refuses an opencode-version drift).
python3 bench/write_meta.py "$OUT" "$OC_VER" "$RUNS" "$RUN_GAP" "$MODEL" "$PROMPT" "$TIMEOUT"
[ $? -eq 0 ] || exit 3

# Build benchmark helper binaries/examples.
if [ ! -x target/release/examples/quel_bench_agent ] || [ ! -x target/release/examples/quel_safety_probe ] || [ ! -x target/release/quel-pool-bridge ]; then
  log "building benchmark helpers..."
  cargo build --release --bin quel-pool-bridge --example quel_bench_agent --example quel_safety_probe || die "cargo build failed"
fi

# ---------------------------------------------------------------- performance
declare -A ARM=([A]=base [B]=base [C]=base [D]=quel [E]=quel [F]=quel [G]=quel)
declare -A AGENTS=([A]=1 [B]=5 [C]=10 [D]=1 [E]=5 [F]=10 [G]=5)
declare -A DESC=(
  [A]="plain terminal, 1 agent"
  [B]="plain terminal, 5 agents"
  [C]="plain terminal, 10 agents"
  [D]="Quel+Warden pooled opencode serve (strace OFF), 1 agent"
  [E]="Quel+Warden pooled opencode serve (strace OFF), 5 agents"
  [F]="Quel+Warden pooled opencode serve (strace OFF), 10 agents"
  [G]="Quel+Warden pooled opencode serve, 5 agents + idle reclaim/stop"
)

run_one() {
  local cond="$1" rep="$2"
  log "START cond=$cond run=$rep (${DESC[$cond]})"
  local extra=()
  if [ "$cond" = "G" ]; then
    extra=(--reclaim-idle-s 3 --linger-s 8)
  fi
  QUEL_POOL_BRIDGE_BIN="$(pwd)/target/release/quel-pool-bridge" \
  python3 bench/quel_ram_bench.py \
    --arm "${ARM[$cond]}" --condition "$cond" --agents "${AGENTS[$cond]}" \
    --run-id "$rep" --out "$OUT" \
    --model "$MODEL" --prompt "$PROMPT" --timeout "$TIMEOUT" \
    --launch-stagger 0.1 --max-attempts 1 --task-retries 2 --task-retry-delay 5 \
    --examples-bin "$(pwd)/target/release/examples/quel_bench_agent" "${extra[@]}"
  local rc=$?
  log "END cond=$cond run=$rep exit=$rc"
  return $rc
}

first=1
for ((rep = 1; rep <= RUNS; rep++)); do
  if (( rep % 2 == 1 )); then
    order=(A D B E C F G)
  else
    order=(D A E B F C G)
  fi
  for cond in "${order[@]}"; do
    if [ $first -eq 0 ]; then
      sleep "$RUN_GAP"
    fi
    first=0
    run_one "$cond" "$rep" || log "cond=$cond run=$rep returned nonzero; continuing"
  done
done

# ---------------------------------------------------------------- safety
log "START safety suite"
bash bench/run_safety_bench.sh "$OUT"
safety_rc=$?
log "END safety suite exit=$safety_rc"

# ---------------------------------------------------------------- summarize
log "building results.csv and median summary"
python3 bench/summarize_bench.py "$OUT" --csv bench/results.csv
rc=$?
log "ALL_DONE results_dir=$OUT summarize_rc=$rc safety_rc=$safety_rc"
exit $rc
