#!/usr/bin/env bash
set -euo pipefail

OUT_DIR="/home/abullah/Documents/agent-lean/omarchy_bots/bench/results"
mkdir -p "$OUT_DIR" /tmp/freebuff-probe-repo
SESSION="omarchy_freebuff_probe_$$"

cleanup() {
  tmux kill-session -t "$SESSION" 2>/dev/null || true
}
trap cleanup EXIT

echo "=== Freebuff CLI binary & help ==="
which freebuff || true
ls -la "$HOME/.config/manicode" 2>&1 || true

echo "=== Starting freebuff in tmux ($SESSION, 120x40) ==="
tmux new-session -d -s "$SESSION" -x 120 -y 40 -c /tmp/freebuff-probe-repo "freebuff"

measure_tree() {
  local pane_pid="$1"
  local label="$2"
  echo "--- Memory snapshot ($label) ---"
  python3 - "$pane_pid" <<'PY'
import os, sys

root = int(sys.argv[1])
# Build parent -> children map
children = {}
for entry in os.listdir('/proc'):
    if not entry.isdigit():
        continue
    pid = int(entry)
    try:
        with open(f'/proc/{pid}/stat') as f:
            s = f.read()
        rparen = s.rfind(')')
        fields = s[rparen+2:].split()
        ppid = int(fields[1])
        children.setdefault(ppid, []).append(pid)
    except Exception:
        pass

pids = []
stack = [root]
while stack:
    p = stack.pop()
    pids.append(p)
    stack.extend(children.get(p, []))

tot_rss = tot_pss = 0
for p in pids:
    try:
        cmd = open(f'/proc/{p}/cmdline', 'rb').read().replace(b'\x00', b' ').decode(errors='replace').strip()[:90]
        rss = pss = 0
        with open(f'/proc/{p}/smaps_rollup') as f:
            for line in f:
                if line.startswith('Rss:'):
                    rss = int(line.split()[1])
                elif line.startswith('Pss:'):
                    pss = int(line.split()[1])
        tot_rss += rss
        tot_pss += pss
        print(f"  PID {p:6d} | RSS {rss/1024:7.2f} MB | PSS {pss/1024:7.2f} MB | {cmd}")
    except Exception:
        pass
print(f"  TOTAL ({len(pids)} procs) | RSS {tot_rss/1024:7.2f} MB | PSS {tot_pss/1024:7.2f} MB")
PY
}

PANE_PID="$(tmux list-panes -t "$SESSION" -F '#{pane_pid}' 2>/dev/null || echo "")"
echo "Pane PID: $PANE_PID"

for t in 3 6 12; do
  sleep "$t"
  if tmux has-session -t "$SESSION" 2>/dev/null; then
    echo "=== Capture after +${t}s ==="
    tmux capture-pane -t "$SESSION" -p | tee "$OUT_DIR/freebuff_screen_${t}s.txt"
    if [ -n "$PANE_PID" ]; then
      measure_tree "$PANE_PID" "+${t}s"
    fi
  else
    echo "Session exited before +${t}s"
    break
  fi
done
