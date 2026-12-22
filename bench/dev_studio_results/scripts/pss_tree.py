#!/usr/bin/env python3
"""Sample summed PSS (smaps_rollup) for a process tree and write TSV rows."""
import os
import signal
import sys
import time

stop = False


def _sig(_signum, _frame):
    global stop
    stop = True


signal.signal(signal.SIGTERM, _sig)
signal.signal(signal.SIGINT, _sig)


def children_map():
    out = {}
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        try:
            with open(f"/proc/{name}/stat", "r", encoding="utf-8", errors="replace") as f:
                data = f.read()
            # comm may contain spaces/parens; fields after last ')' are pid ppid ...
            rparen = data.rfind(")")
            rest = data[rparen + 2:].split()
            ppid = int(rest[1])
            out.setdefault(ppid, []).append(int(name))
        except Exception:
            continue
    return out


def read_pss_kb(pid):
    try:
        with open(f"/proc/{pid}/smaps_rollup", "r", encoding="utf-8", errors="replace") as f:
            for line in f:
                if line.startswith("Pss:"):
                    return int(line.split()[1])
    except Exception:
        return 0
    return 0


def tree_pids(root_pid):
    cmap = children_map()
    result = []
    stack = [root_pid]
    while stack:
        pid = stack.pop()
        if not os.path.exists(f"/proc/{pid}"):
            continue
        result.append(pid)
        stack.extend(cmap.get(pid, []))
    return result


def snapshot(root_pid):
    pids = tree_pids(root_pid)
    rows = []
    total = 0
    for pid in pids:
        pss = read_pss_kb(pid)
        if pss <= 0:
            continue
        try:
            with open(f"/proc/{pid}/comm", "r", encoding="utf-8", errors="replace") as f:
                comm = f.read().strip()
        except Exception:
            comm = "?"
        rows.append((pid, comm, pss))
        total += pss
    return total, rows


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "--once":
        total, rows = snapshot(int(sys.argv[2]))
        print(f"{total} " + ",".join(f"{pid}:{comm}:{pss}" for pid, comm, pss in rows))
        return
    root_pid = int(sys.argv[1])
    out_path = sys.argv[2]
    interval = float(sys.argv[3]) if len(sys.argv) > 3 else 0.1
    start = time.monotonic()
    with open(out_path, "w", encoding="utf-8") as out:
        out.write("elapsed_s\ttotal_pss_kb\tprocesses\n")
        out.flush()
        while not stop:
            total, rows = snapshot(root_pid)
            ts = time.monotonic() - start
            procs = ",".join(f"{comm}({pid}):{pss}" for pid, comm, pss in rows)
            out.write(f"{ts:.3f}\t{total}\t{procs}\n")
            out.flush()
            time.sleep(interval)


if __name__ == "__main__":
    main()
