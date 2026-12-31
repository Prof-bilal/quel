"""Summarize ab_rep.jsonl medians, full ranges, throughput, and aggregate guards."""
import json
from pathlib import Path
from statistics import median
import sys

path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_name("ab_rep.jsonl")
rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
cases = list(dict.fromkeys(r["case"] for r in rows))

for case in cases:
    print(f"=== {case} ===")
    for v in ("A", "B"):
        g = [r for r in rows if r["version"] == v and r["case"] == case]
        if not g:
            continue
        ok = sum(1 for r in g if r.get("correct"))
        secs = [r["seconds"] for r in g]
        tpss = [r["total_pss_kib"] / 1024.0 for r in g]
        dpss = [r["daemon_pss_kib"] / 1024.0 for r in g]
        tcpu = [r["total_cpu_s"] for r in g]
        act = [r["active"] for r in g]
        line = (
            f"  {v}: ok={ok}/{len(g)} "
            f"s={median(secs):.3f} [{min(secs):.3f}-{max(secs):.3f}] "
            f"pss={median(tpss):.1f}MiB [{min(tpss):.1f}-{max(tpss):.1f}] (daemon={median(dpss):.1f}MiB) "
            f"cpu={median(tcpu):.3f}s active={max(act)}"
        )
        if case == "pair-rust-cold":
            waits = [max(w for w in r["start_ms"] if w is not None) for r in g if any(r["start_ms"])]
            tputs = [r["throughput_tasks_per_min"] for r in g if "throughput_tasks_per_min" in r]
            if waits:
                line += f" wait_ms={median(waits):.1f}"
            if tputs:
                line += f" tput={median(tputs):.2f}/min"
        if case == "mixed-interactive":
            probes = [x for r in g for x in r.get("light_probe_ms", [])]
            if probes:
                line += f" light_ms={median(probes):.1f} [{min(probes):.1f}-{max(probes):.1f}] (n={len(probes)})"
        print(line)

print("=== AGGREGATE GUARDS ===")
for v in ("A", "B"):
    g = [r for r in rows if r["version"] == v]
    psi = [sum(r["psi_us"][i] for r in g if r["psi_us"][i] is not None) for i in range(3)]
    cg = [r["cgroup_peak_bytes"] for r in g if r.get("cgroup_peak_bytes") is not None]
    avail = [r["available_kib"] for r in g if r.get("available_kib") is not None]
    swaps = [r["swap_delta_kib"] for r in g if r.get("swap_delta_kib") is not None]
    print(
        f"  {v}: total_cpu={sum(r['total_cpu_s'] for r in g):.3f}s "
        f"(daemon={sum(r['daemon_cpu_s'] for r in g):.3f}s) "
        f"writes={sum(r['write_bytes'] for r in g)}B "
        f"min_avail={min(avail) if avail else None}KiB "
        f"swap_delta={sum(swaps)}KiB "
        f"cg_peak={max(cg) if cg else None}B "
        f"psi_us={psi}"
    )
