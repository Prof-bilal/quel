"""Measure the full-window native dashboard using Linux procfs."""
from pathlib import Path
import os
import statistics
import tempfile
import subprocess
import time

root = Path(__file__).resolve().parents[1]
binary = root / "target/release/quel-ui"
output = root / "benchmarks/DASHBOARD.md"
profile = tempfile.TemporaryDirectory()
proc = subprocess.Popen([binary, "--windowed"], env=dict(os.environ, XDG_DATA_HOME=profile.name), stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
base = Path("/proc") / str(proc.pid)
try:
    deadline = time.monotonic() + 3
    while not (base / "smaps_rollup").exists() and time.monotonic() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"Quel exited during startup: {proc.stderr.read()}")
        time.sleep(0.05)
    if not (base / "smaps_rollup").exists():
        raise RuntimeError("The process did not expose smaps_rollup.")
    time.sleep(7)  # Let the seeded team conversation finish.
    samples = []
    for _ in range(20):
        time.sleep(0.5)
        if proc.poll() is not None:
            raise RuntimeError(f"Quel exited during sampling: {proc.stderr.read()}")
        values = {line.split(":")[0]: int(line.split()[1]) / 1024
                  for line in (base / "smaps_rollup").read_text().splitlines()[1:]}
        samples.append((values["Pss"], values["Rss"]))
    pss, rss = (statistics.median(column) for column in zip(*samples))
finally:
    if proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=5)

output.write_text(
    "# Quel full-window dashboard memory\n\n"
    f"Measured: {time.strftime('%Y-%m-%d %H:%M %Z')}\n\n"
    "- Temporary profile, seven seconds of warm-up\n"
    f"- Median PSS over 10 s idle: {pss:.2f} MiB\n"
    f"- Median RSS over 10 s idle: {rss:.2f} MiB\n"
    f"- 45–55 MiB stretch target: {'met' if pss <= 55 else 'missed'}\n"
    f"- 70 MiB ceiling: {'met' if pss <= 70 else 'missed'}\n"
    "\nPSS and RSS are medians of 20 samples at 500 ms intervals from `/proc/PID/smaps_rollup`.\n"
)
print(output.read_text())
