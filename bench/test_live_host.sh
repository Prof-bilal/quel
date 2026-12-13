#!/usr/bin/env bash
set -euo pipefail

OUT_DIR="/home/abullah/Documents/agent-lean/omarchy_bots/bench/results"
mkdir -p "$OUT_DIR"
REPO="/tmp/omarchy-freebuff-drive-test"
rm -rf "$REPO" && mkdir -p "$REPO"
SESSION="omarchy_drive_$$"

cleanup() {
  tmux kill-session -t "$SESSION" 2>/dev/null || true
}
trap cleanup EXIT

mem_tree() {
  python3 - "$1" <<'PY'
import os, sys
root = int(sys.argv[1])
children = {}
for entry in os.listdir('/proc'):
    if not entry.isdigit(): continue
    pid = int(entry)
    try:
        s = open(f'/proc/{pid}/stat').read()
        ppid = int(s[s.rfind(')')+2:].split()[1])
        children.setdefault(ppid, []).append(pid)
    except Exception: pass
pids, stack = [], [root]
while stack:
    p = stack.pop()
    pids.append(p)
    stack.extend(children.get(p, []))
rss = pss = alive = 0
for p in pids:
    try:
        for line in open(f'/proc/{p}/smaps_rollup'):
            if line.startswith('Rss:'): rss += int(line.split()[1])
            elif line.startswith('Pss:'): pss += int(line.split()[1])
        alive += 1
    except Exception: pass
print(f"PROCS={alive} RSS_MB={rss/1024:.2f} PSS_MB={pss/1024:.2f}")
PY
}

echo "=== 1. Real bwrap sandbox proof (blocking ~/.ssh) ==="
BWRAP_OUT=$(bwrap --ro-bind / / --tmpfs /home --proc /proc --dev /dev --unshare-net --die-with-parent sh -c 'ls "$HOME/.ssh" 2>&1 || echo SSH_BLOCKED_OK' || true)
echo "bwrap result: $BWRAP_OUT"
bwrap --ro-bind / / --tmpfs /home --proc /proc --dev /dev --unshare-net --die-with-parent sleep 4 &
BPID=$!
sleep 0.5
echo "bwrap overhead: $(mem_tree $BPID)"
kill $BPID 2>/dev/null || true
wait $BPID 2>/dev/null || true

echo "=== 2. Real Chromium headless (1 blank tab) baseline ==="
chromium --headless=new --disable-gpu --remote-debugging-port=0 --user-data-dir=/tmp/omarchy-chrom-bench about:blank >/dev/null 2>&1 &
CPID=$!
sleep 3
echo "chromium headless 1-tab: $(mem_tree $CPID)"
kill $CPID 2>/dev/null || true
wait $CPID 2>/dev/null || true
rm -rf /tmp/omarchy-chrom-bench 2>/dev/null || true

echo "=== 3. LIVE freebuff direct-binary PTY drive test (no JSON!) ==="
FREEBUFF_BIN="$HOME/.config/manicode/freebuff"
tmux new-session -d -s "$SESSION" -x 120 -y 40 -c "$REPO" "$FREEBUFF_BIN"
PANE_PID="$(tmux list-panes -t "$SESSION" -F '#{pane_pid}')"

# Wait for idle prompt regex (up to 15s)
IDLE_DETECTED=0
for i in $(seq 1 15); do
  sleep 1
  SCR=$(tmux capture-pane -t "$SESSION" -p || true)
  if echo "$SCR" | grep -q "Enter a coding task or / for commands"; then
    echo "STATE=IDLE detected at t=${i}s (direct binary, no Node wrapper!)"
    echo "freebuff direct idle: $(mem_tree "$PANE_PID")"
    IDLE_DETECTED=1
    break
  fi
done

if [ "$IDLE_DETECTED" -eq 1 ]; then
  echo "Sending prompt via tmux send-keys (literal + Enter)..."
  tmux send-keys -t "$SESSION" -l 'Create a file named hello.txt containing exactly: hi from omarchy_bot'
  sleep 0.3
  tmux send-keys -t "$SESSION" Enter

  PEAK_PSS=0
  DONE=0
  for i in $(seq 1 35); do
    sleep 1
    MEM=$(mem_tree "$PANE_PID")
    SCR=$(tmux capture-pane -t "$SESSION" -p || true)
    if [ "$i" -eq 4 ]; then
      echo "Mid-run memory (+4s): $MEM"
      echo "$SCR" > "$OUT_DIR/freebuff_working_4s.txt"
    fi
    if [ -f "$REPO/hello.txt" ]; then
      echo "OUTCOME VERIFIED at t=+${i}s! hello.txt content: $(cat "$REPO/hello.txt")"
      echo "Post-task memory (+${i}s): $MEM"
      echo "$SCR" > "$OUT_DIR/freebuff_done.txt"
      DONE=1
      break
    fi
  done
  if [ "$DONE" -eq 0 ]; then
    echo "Task did not create hello.txt within 35s. Last screen saved."
    tmux capture-pane -t "$SESSION" -p > "$OUT_DIR/freebuff_timeout.txt" || true
  fi
else
  echo "Did not detect idle prompt within 15s."
fi
