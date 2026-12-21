#!/usr/bin/env bash
# One command for the multi-runtime benchmark:
#   1. fail-fast preflight + locked environment metadata (meta.json + preflight.txt)
#   2. performance/resource benchmark for opencode and/or devin, alternating arms
#      with 20-30 s cooldown gaps (3 runs per condition by default)
#   3. 5-canary Safety & Containment suite (Base vs Quel+Warden)
#   4. bench/results.csv, summary.json, NOTES.md and median tables
#
# Usage: bash bench/run.sh [results_dir] [--runtime opencode|devin|all]
# Env:   RUNS=3   RUN_GAP=20 (must be 20-30)   TIMEOUT=120
#        OC_MODEL=opencode/deepseek-v4.1-flash-free
#        DV_MODEL=swe-2-flash-medium
#        RECLAIM_IDLE_S=5 RECLAIM_LINGER_S=35
set -uo pipefail
cd "$(dirname "$0")/.."

OUT="bench/results/2026-12-21-multi-runtime"
RUNTIME="${RUNTIME:-all}"
POS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --runtime)
      [ $# -ge 2 ] || { echo "ERROR: --runtime needs a value" >&2; exit 2; }
      RUNTIME="$2"; shift 2 ;;
    --runtime=*) RUNTIME="${1#*=}"; shift ;;
    -h|--help)
      sed -n '2,13p' "$0"; exit 0 ;;
    *) POS+=("$1"); shift ;;
  esac
done
if [ "${#POS[@]}" -ge 1 ]; then OUT="${POS[0]}"; fi
case "$RUNTIME" in
  opencode|devin|all) ;;
  *) echo "ERROR: --runtime must be opencode, devin or all (got '$RUNTIME')" >&2; exit 2 ;;
esac

RUNS="${RUNS:-3}"
RUN_GAP="${RUN_GAP:-20}"
TIMEOUT="${TIMEOUT:-120}"
OC_MODEL="${OC_MODEL:-${MODEL:-opencode/deepseek-v4.1-flash-free}}"
DV_MODEL="${DV_MODEL:-swe-2-flash-medium}"
PROMPT="${PROMPT:-Inspect this project top-level files and README. Do not modify any files. Then reply with a 100-word summary of what the project does.}"
TASK_RETRIES="${TASK_RETRIES:-2}"
TASK_RETRY_DELAY="${TASK_RETRY_DELAY:-5}"
RECLAIM_IDLE_S="${RECLAIM_IDLE_S:-5}"
RECLAIM_LINGER_S="${RECLAIM_LINGER_S:-35}"

log() { echo "[$(date +%T)] $*"; }
die() { echo "ERROR: $*" >&2; exit 2; }

if [ "$RUN_GAP" -lt 20 ] || [ "$RUN_GAP" -gt 30 ]; then
  die "RUN_GAP must be between 20 and 30 seconds (got $RUN_GAP)"
fi
mkdir -p "$OUT"

# ---------------------------------------------------------------- preflight
if [ -n "${WARDEN_AUDIT_TRACE:-}" ] || [ -n "${WARDEN_TRACE:-}" ]; then
  die "WARDEN_AUDIT_TRACE/WARDEN_TRACE is set; unset it before running"
fi
command -v warden >/dev/null 2>&1 || die "warden not found on PATH"
command -v opencode >/dev/null 2>&1 || [ "$RUNTIME" = "devin" ] || die "opencode not found on PATH"
command -v devin >/dev/null 2>&1 || [ "$RUNTIME" = "opencode" ] || die "devin not found on PATH"
warden doctor 2>&1 | grep -q "Status: READY" || die "warden doctor is not READY"
[ -f /sys/fs/cgroup/cgroup.controllers ] && grep -qw memory /sys/fs/cgroup/cgroup.controllers \
  || die "cgroup v2 memory controller is not available"
[ "$(stat -fc %T /sys/fs/cgroup 2>/dev/null)" = "cgroup2fs" ] || die "/sys/fs/cgroup is not cgroup v2"
if [ "$RUNTIME" != "opencode" ]; then
  devin auth status 2>&1 | grep -q "Logged in" || die "devin login session is missing/broken"
  devin doctor >/dev/null 2>&1 || die "devin doctor failed"
fi
log "preflight: runtime=$RUNTIME runs=$RUNS gap=${RUN_GAP}s warden=$(warden version 2>/dev/null | head -1) trace=unset"

# Write/verify locked metadata and detailed preflight evidence.
python3 bench/write_meta.py "$OUT" \
  --runtime "$RUNTIME" --runs "$RUNS" --gap "$RUN_GAP" \
  --opencode-model "$OC_MODEL" --devin-model "$DV_MODEL" \
  --prompt "$PROMPT" --timeout "$TIMEOUT" \
  --task-retries "$TASK_RETRIES" --task-retry-delay "$TASK_RETRY_DELAY" \
  --reclaim-idle-s "$RECLAIM_IDLE_S" --reclaim-linger-s "$RECLAIM_LINGER_S" \
  || exit 3

# Build benchmark helper binaries/examples (incremental, keeps helpers in sync with source).
log "building benchmark helpers..."
cargo build --release --bin quel-pool-bridge --example quel_bench_agent --example quel_safety_probe \
  || die "cargo build failed"

# ---------------------------------------------------------------- performance
declare -A COND_RUNTIME=(
  [OC-A]=opencode [OC-B]=opencode [OC-C]=opencode [OC-D]=opencode
  [OC-E]=opencode [OC-F]=opencode [OC-G]=opencode
  [DV-A]=devin [DV-B]=devin [DV-C]=devin [DV-D]=devin [DV-E]=devin
)
declare -A COND_ARM=(
  [OC-A]=base [OC-B]=base [OC-C]=base [OC-D]=quel [OC-E]=quel [OC-F]=quel [OC-G]=quel
  [DV-A]=base [DV-B]=base [DV-C]=quel [DV-D]=quel [DV-E]=quel
)
declare -A COND_AGENTS=(
  [OC-A]=1 [OC-B]=5 [OC-C]=10 [OC-D]=1 [OC-E]=5 [OC-F]=10 [OC-G]=5
  [DV-A]=1 [DV-B]=5 [DV-C]=1 [DV-D]=5 [DV-E]=5
)
declare -A COND_DESC=(
  [OC-A]="opencode plain terminal, 1 agent"
  [OC-B]="opencode plain terminal, 5 agents"
  [OC-C]="opencode plain terminal, 10 agents"
  [OC-D]="opencode Quel+Warden pooled serve, 1 agent"
  [OC-E]="opencode Quel+Warden pooled serve, 5 agents"
  [OC-F]="opencode Quel+Warden pooled serve, 10 agents"
  [OC-G]="opencode Quel+Warden pooled serve, 5 agents + 35s idle reclaim"
  [DV-A]="devin plain terminal, 1 agent"
  [DV-B]="devin plain terminal, 5 agents"
  [DV-C]="devin Quel+Warden pooled ACP, 1 agent"
  [DV-D]="devin Quel+Warden pooled ACP, 5 agents"
  [DV-E]="devin Quel+Warden pooled ACP, 5 agents + 35s idle reclaim"
)

run_one() {
  local cond="$1" rep="$2"
  local rt="${COND_RUNTIME[$cond]}"
  local arm="${COND_ARM[$cond]}"
  local agents="${COND_AGENTS[$cond]}"
  local model; if [ "$rt" = "devin" ]; then model="$DV_MODEL"; else model="$OC_MODEL"; fi
  local extra=()
  if [ "$cond" = "OC-G" ] || [ "$cond" = "DV-E" ]; then
    extra=(--reclaim-idle-s "$RECLAIM_IDLE_S" --linger-s "$RECLAIM_LINGER_S")
  fi
  log "START cond=$cond runtime=$rt arm=$arm agents=$agents run=$rep (${COND_DESC[$cond]})"
  QUEL_POOL_BRIDGE_BIN="$(pwd)/target/release/quel-pool-bridge" \
  python3 bench/quel_ram_bench.py \
    --arm "$arm" --runtime "$rt" --condition "$cond" --agents "$agents" \
    --run-id "$rep" --out "$OUT" \
    --model "$model" --prompt "$PROMPT" --timeout "$TIMEOUT" \
    --launch-stagger 0.1 --max-attempts 3 --retry-delay 5 \
    --task-retries "$TASK_RETRIES" --task-retry-delay "$TASK_RETRY_DELAY" \
    --examples-bin "$(pwd)/target/release/examples/quel_bench_agent" \
    --opencode-bin "$(command -v opencode)" --devin-bin "$(command -v devin)" \
    "${extra[@]}"
  local rc=$?
  log "END cond=$cond run=$rep exit=$rc"
  return $rc
}

first=1
for ((rep = 1; rep <= RUNS; rep++)); do
  if [ "$RUNTIME" = "opencode" ] || [ "$RUNTIME" = "all" ]; then
    if (( rep % 2 == 1 )); then
      order=(OC-A OC-D OC-B OC-E OC-C OC-F OC-G)
    else
      order=(OC-D OC-A OC-E OC-B OC-F OC-C OC-G)
    fi
    for cond in "${order[@]}"; do
      if [ $first -eq 0 ]; then sleep "$RUN_GAP"; fi
      first=0
      run_one "$cond" "$rep" || log "cond=$cond run=$rep returned nonzero; continuing"
    done
  fi
  if [ "$RUNTIME" = "devin" ] || [ "$RUNTIME" = "all" ]; then
    if (( rep % 2 == 1 )); then
      order=(DV-A DV-C DV-B DV-D DV-E)
    else
      order=(DV-C DV-A DV-D DV-B DV-E)
    fi
    for cond in "${order[@]}"; do
      if [ $first -eq 0 ]; then sleep "$RUN_GAP"; fi
      first=0
      run_one "$cond" "$rep" || log "cond=$cond run=$rep returned nonzero; continuing"
    done
  fi
done

# ---------------------------------------------------------------- safety
if [ "${SKIP_SAFETY:-0}" != "1" ]; then
  log "START 5-canary safety suite"
  bash bench/run_safety_bench.sh "$OUT" bench/safety_results.csv
  safety_rc=$?
  log "END safety suite exit=$safety_rc"
else
  safety_rc=0
fi

# ---------------------------------------------------------------- summarize
log "building results.csv, summary.json and NOTES.md"
python3 bench/summarize_bench.py "$OUT" --csv bench/results.csv
rc=$?
log "ALL_DONE results_dir=$OUT summarize_rc=$rc safety_rc=$safety_rc"
exit $rc
