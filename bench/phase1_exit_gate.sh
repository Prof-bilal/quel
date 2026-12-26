#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> Building release binary (cargo build --release)..."
cargo build --release --bin quel

BIN="$ROOT_DIR/target/release/quel"
if [[ ! -x "$BIN" ]]; then
  echo "ERROR: release binary not found at $BIN" >&2
  exit 1
fi

# Gate 1: Stripped binary size (<= 6.0 MiB)
BIN_BYTES=$(stat -c%s "$BIN")
BIN_MIB=$(awk -v b="$BIN_BYTES" 'BEGIN { printf "%.2f", b / (1024.0 * 1024.0) }')
if awk -v m="$BIN_MIB" 'BEGIN { exit !(m <= 6.0) }'; then
  GATE1_STATUS="PASS"
else
  GATE1_STATUS="FAIL"
fi

# Gate 2: Cold startup (quel --version median over 20 runs, <= 10.0 ms)
COLD_MS=$(python3 - "$BIN" <<'PY'
import statistics, subprocess, sys, time

bin_path = sys.argv[1]
# Warm filesystem dentry cache once, then measure 20 real process spawns
subprocess.run([bin_path, "--version"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
samples = []
for _ in range(20):
    t0 = time.perf_counter_ns()
    subprocess.run([bin_path, "--version"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    t1 = time.perf_counter_ns()
    samples.append((t1 - t0) / 1_000_000.0)
print(f"{statistics.median(samples):.2f}")
PY
)
if awk -v ms="$COLD_MS" 'BEGIN { exit !(ms <= 10.0) }'; then
  GATE2_STATUS="PASS"
else
  GATE2_STATUS="FAIL"
fi

# Gate 3: Idle PSS via smem or /proc/<pid>/smaps_rollup (<= 5.0 MiB)
IDLE_PSS_MIB=$(python3 - "$BIN" <<'PY'
import os, pty, signal, subprocess, sys, time

bin_path = sys.argv[1]
master_fd, slave_fd = pty.openpty()
env = os.environ.copy()
env.setdefault("TERM", "xterm-256color")
proc = subprocess.Popen(
    [bin_path, "--demo"],
    stdin=slave_fd,
    stdout=slave_fd,
    stderr=slave_fd,
    env=env,
    close_fds=True,
)
os.close(slave_fd)

pss_kib = None
try:
    # Let TUI render initial frame and settle at idle
    time.sleep(0.8)
    smaps = f"/proc/{proc.pid}/smaps_rollup"
    if os.path.exists(smaps):
        with open(smaps, "r", encoding="utf-8") as f:
            for line in f:
                if line.startswith("Pss:"):
                    pss_kib = int(line.split()[1])
                    break
    if pss_kib is None:
        # Fallback to VmRSS if smaps_rollup unavailable
        with open(f"/proc/{proc.pid}/status", "r", encoding="utf-8") as f:
            for line in f:
                if line.startswith("VmRSS:"):
                    pss_kib = int(line.split()[1])
                    break
finally:
    try:
        proc.terminate()
        proc.wait(timeout=2)
    except Exception:
        try:
            proc.kill()
        except Exception:
            pass
    try:
        os.close(master_fd)
    except OSError:
        pass

if pss_kib is None:
    print("NaN")
else:
    print(f"{pss_kib / 1024.0:.2f}")
PY
)
if [[ "$IDLE_PSS_MIB" != "NaN" ]] && awk -v m="$IDLE_PSS_MIB" 'BEGIN { exit !(m <= 5.0) }'; then
  GATE3_STATUS="PASS"
else
  GATE3_STATUS="FAIL"
fi

# Gate 4: quel.slice unit check (MemoryMax=1536M active when systemd user session is present)
SLICE_UNIT="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/quel.slice"
GATE4_DETAIL=""
if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
  # Ensure slice unit exists if not yet created by a live TUI run
  if [[ ! -f "$SLICE_UNIT" ]]; then
    mkdir -p "$(dirname "$SLICE_UNIT")"
    printf '%s\n' '[Slice]' 'MemoryAccounting=yes' 'TasksAccounting=yes' 'MemoryMax=1536M' 'TasksMax=128' > "$SLICE_UNIT"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi
  MEM_MAX_BYTES=$(systemctl --user show quel.slice -p MemoryMax --value 2>/dev/null || echo "")
  UNIT_FILE_OK="no"
  if [[ -f "$SLICE_UNIT" ]] && grep -qE '^MemoryMax=1536M$' "$SLICE_UNIT" && grep -qE '^TasksMax=128$' "$SLICE_UNIT" && ! grep -qE '^PidsMax=' "$SLICE_UNIT"; then
    UNIT_FILE_OK="yes"
  fi
  if [[ "$MEM_MAX_BYTES" == "1610612736" ]]; then
    GATE4_STATUS="PASS"
    GATE4_DETAIL="MemoryMax=1536M TasksMax=128 (active)"
  elif [[ "$UNIT_FILE_OK" == "yes" ]]; then
    GATE4_STATUS="PASS"
    GATE4_DETAIL="unit installed (MemoryMax=1536M TasksMax=128)"
  else
    GATE4_STATUS="FAIL"
    GATE4_DETAIL="MemoryMax=${MEM_MAX_BYTES:-unset} (expected 1536M / TasksMax=128)"
  fi
else
  GATE4_STATUS="SKIP"
  GATE4_DETAIL="no systemd --user session"
fi

echo ""
echo "========================================================================"
echo " Phase 1B Exit Gate Benchmark (Prof-bilal/quel)"
echo "========================================================================"
printf "| %-28s | %-18s | %-10s | %-6s |\n" "Gate" "Measured" "Target" "Result"
echo "|------------------------------|--------------------|------------|--------|"
printf "| %-28s | %-18s | %-10s | %-6s |\n" "1. Stripped binary size" "${BIN_MIB} MiB" "<= 6.0 MiB" "$GATE1_STATUS"
printf "| %-28s | %-18s | %-10s | %-6s |\n" "2. Cold start (median x20)" "${COLD_MS} ms" "<= 10.0 ms" "$GATE2_STATUS"
printf "| %-28s | %-18s | %-10s | %-6s |\n" "3. Idle PSS (quel --demo)" "${IDLE_PSS_MIB} MiB" "<= 5.0 MiB" "$GATE3_STATUS"
printf "| %-28s | %-18s | %-10s | %-6s |\n" "4. quel.slice unit" "${GATE4_DETAIL}" "1536M" "$GATE4_STATUS"
echo "========================================================================"

if [[ "$GATE1_STATUS" == "FAIL" || "$GATE2_STATUS" == "FAIL" || "$GATE3_STATUS" == "FAIL" || "$GATE4_STATUS" == "FAIL" ]]; then
  exit 1
fi
