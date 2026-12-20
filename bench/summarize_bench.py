#!/usr/bin/env python3
"""Build bench/results.csv and a median summary from Quel benchmark run JSON files.

Usage:
  python3 bench/summarize_bench.py <results_dir> [--csv bench/results.csv]

Reads every `run-*.json` in <results_dir>, writes one CSV row per run with the
required columns and appends an explicit "not run" row for unsupported condition H, and writes `summary.json` with per-condition median/min/max values.
"""

from __future__ import annotations

import argparse
import csv
import json
import statistics
import sys
from pathlib import Path
from typing import Any, Optional

COLUMNS = [
    "date", "commit", "machine", "condition", "agents", "mode", "tasks_ok",
    "pss_mb", "min_mem_avail_mb", "mem_stall_ms", "io_stall_ms", "disk_write_mb",
    "process_count", "first_answer_s", "wall_time_s", "swap_mb", "notes",
]

NOT_RUN = [
    {
        "condition": "H",
        "agents": 5,
        "mode": "quel (sandbox off)",
        "notes": ("not run: current headless Quel launch path always enforces Warden "
                  "(fail-closed); no supported sandbox-off control arm without changing runtime behavior"),
    },
]

MEDIAN_KEYS = [
    "peak_total_pss_mib", "peak_total_rss_mib", "min_mem_available_mib",
    "psi_memory_some_stall_ms", "psi_memory_full_stall_ms", "psi_io_some_stall_ms",
    "disk_write_mb", "peak_process_count", "first_answer_s", "wall_time_s",
    "swap_delta_mib", "usability_max_lag_ms",
]


def load_meta(results_dir: Path) -> dict[str, Any]:
    meta_path = results_dir / "meta.json"
    if meta_path.is_file():
        return json.loads(meta_path.read_text())
    return {}


def row_for_run(doc: dict[str, Any], meta: dict[str, Any]) -> dict[str, Any]:
    s = doc.get("summary", {})
    arm = doc.get("arm", "?")
    cond = doc.get("condition") or arm
    agents = doc.get("agents") if isinstance(doc.get("agents"), int) else s.get("tasks_total")
    tasks_ok = s.get("tasks_ok", 0)
    tasks_total = s.get("tasks_total", agents)
    valid = bool(doc.get("valid"))
    failures = doc.get("failure_classes") or []
    retries = doc.get("task_retry_count", 0)
    usability = s.get("usability_note", "")
    timed_out = any(a.get("timed_out") for a in doc.get("agent_results", []))
    note_bits = [f"run={doc.get('run_id')}"]
    if valid:
        note_bits.append("valid")
    else:
        note_bits.append(f"INVALID tasks={tasks_ok}/{tasks_total}")
        if failures:
            note_bits.append(f"failures={','.join(failures)}")
        if timed_out:
            note_bits.append("timeout")
        failed_agents = [a for a in doc.get("agent_results", []) if not a.get("ok")]
        if failed_agents:
            outcomes = ",".join(
                f"{a.get('index')}:exit={a.get('exit_code')}" for a in failed_agents
            )
            note_bits.append(f"failed_agents=[{outcomes}]")
            raw = ""
            for a in failed_agents:
                raw = ((a.get("stderr_tail") or "") + "\n" + (a.get("stdout_tail") or ""))
                if raw.strip():
                    break
            low = raw.lower()
            if "free usage limit" in low or "freeusagelimiterror" in low:
                note_bits.append("raw_error=HTTP 429 FreeUsageLimitError: Free usage limit reached")
    if retries:
        note_bits.append(f"task_retries={retries}")
    if usability:
        note_bits.append(usability)
    if s.get("usability_max_lag_ms") is not None:
        note_bits.append(f"max_lag={s.get('usability_max_lag_ms')}ms")
    if arm == "base":
        mode = "base"
    elif cond == "G":
        mode = "quel+warden (pooled, idle reclaim)"
    else:
        mode = "quel+warden (pooled serve)"
    if doc.get("pool_enabled"):
        if s.get("pool_spawn_count") is not None:
            note_bits.append(f"daemons_spawned={s.get('pool_spawn_count')}")
        if s.get("pool_daemons") is not None:
            note_bits.append(f"daemons_live_at_end={s.get('pool_daemons')}")
        reclaim = s.get("pool_reclaim") or []
        if reclaim:
            freed = sum(float(r.get("freed_mib", 0.0)) for r in reclaim)
            note_bits.append(f"reclaim_calls={len(reclaim)}")
            note_bits.append(f"reclaim_freed_mib={freed:.2f}")
    started = doc.get("started_at", "")
    return {
        "date": started[:10] if started else meta.get("date", ""),
        "commit": meta.get("commit_short", meta.get("commit", "")),
        "machine": meta.get("machine", ""),
        "condition": cond,
        "agents": agents,
        "mode": mode,
        "tasks_ok": f"{tasks_ok}/{tasks_total}",
        "pss_mb": s.get("peak_total_pss_mib", ""),
        "min_mem_avail_mb": s.get("min_mem_available_mib", ""),
        "mem_stall_ms": s.get("psi_memory_some_stall_ms", ""),
        "io_stall_ms": s.get("psi_io_some_stall_ms", ""),
        "disk_write_mb": s.get("disk_write_mb", ""),
        "process_count": s.get("peak_process_count", ""),
        "first_answer_s": s.get("first_answer_s", ""),
        "wall_time_s": s.get("wall_time_s", ""),
        "swap_mb": s.get("swap_delta_mib", ""),
        "notes": "; ".join(note_bits),
    }


def not_run_row(entry: dict[str, Any], meta: dict[str, Any]) -> dict[str, Any]:
    row = {c: "" for c in COLUMNS}
    row.update({
        "date": meta.get("date", ""),
        "commit": meta.get("commit_short", meta.get("commit", "")),
        "machine": meta.get("machine", ""),
        "condition": entry["condition"],
        "agents": entry["agents"],
        "mode": entry["mode"],
        "notes": entry["notes"],
    })
    return row


def stats(vals: list[float]) -> Optional[dict[str, float]]:
    if not vals:
        return None
    return {
        "median": round(statistics.median(vals), 2),
        "min": round(min(vals), 2),
        "max": round(max(vals), 2),
        "n": len(vals),
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("results_dir", nargs="?", default="bench/results/2026-12-20-final")
    ap.add_argument("--csv", default="bench/results.csv")
    args = ap.parse_args()

    results_dir = Path(args.results_dir).resolve()
    meta = load_meta(results_dir)

    docs: list[dict[str, Any]] = []
    for p in sorted(results_dir.glob("run-*.json")):
        try:
            docs.append(json.loads(p.read_text()))
        except Exception as e:  # noqa: BLE001
            print(f"WARNING: could not read {p}: {e}", file=sys.stderr)

    rows = [row_for_run(d, meta) for d in docs]
    rows.extend(not_run_row(e, meta) for e in NOT_RUN)
    rows.sort(key=lambda r: (str(r["condition"]), str(r.get("date", ""))))

    csv_path = Path(args.csv).resolve()
    with open(csv_path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=COLUMNS)
        w.writeheader()
        for r in rows:
            w.writerow(r)

    conditions: dict[str, dict[str, Any]] = {}
    for cond in sorted({d.get("condition") or d.get("arm") for d in docs}):
        cdocs = [d for d in docs if (d.get("condition") or d.get("arm")) == cond]
        valid = [d for d in cdocs if d.get("valid")]
        summary: dict[str, Any] = {
            "mode": ("base" if cdocs[0].get("arm") == "base"
                     else ("quel+warden (pooled, idle reclaim)" if cond == "G"
                           else "quel+warden (pooled serve)")),
            "agents": cdocs[0].get("agents"),
            "runs_total": len(cdocs),
            "runs_valid": len(valid),
            "metrics": {},
            "runs": [],
        }
        for d in cdocs:
            s = d.get("summary", {})
            summary["runs"].append({
                "run_id": d.get("run_id"),
                "valid": d.get("valid"),
                "tasks_ok": s.get("tasks_ok"),
                "tasks_total": s.get("tasks_total"),
                "peak_total_pss_mib": s.get("peak_total_pss_mib"),
                "min_mem_available_mib": s.get("min_mem_available_mib"),
                "psi_memory_some_stall_ms": s.get("psi_memory_some_stall_ms"),
                "psi_io_some_stall_ms": s.get("psi_io_some_stall_ms"),
                "disk_write_mb": s.get("disk_write_mb"),
                "wall_time_s": s.get("wall_time_s"),
                "usability_note": s.get("usability_note"),
                "task_retry_count": d.get("task_retry_count", 0),
                "pool_spawn_count": s.get("pool_spawn_count"),
                "pool_daemons": s.get("pool_daemons"),
                "pool_reclaim": s.get("pool_reclaim"),
            })
        for key in MEDIAN_KEYS:
            vals = [float(d["summary"][key]) for d in valid
                    if d.get("summary", {}).get(key) is not None]
            sb = stats(vals)
            if sb:
                summary["metrics"][key] = sb
        conditions[cond] = summary

    out = {"results_dir": str(results_dir), "meta": meta, "conditions": conditions, "not_run": NOT_RUN}
    (results_dir / "summary.json").write_text(json.dumps(out, indent=2))

    print(f"Wrote {csv_path} ({len(rows)} rows)")
    print(f"{'Cond':<5} {'Mode':<28} {'N':>4} {'PSS med':>9} {'MemAvail':>9} {'MemPSI':>9} "
          f"{'IOPSI':>9} {'DiskWr':>8} {'Procs':>6} {'1stAns':>8} {'Wall':>8} {'Swap':>7}")
    for cond, c in conditions.items():
        m = c["metrics"]
        def med(k: str) -> str:
            return f"{m[k]['median']:.1f}" if k in m else "-"
        print(f"{cond:<5} {c['mode']:<28} {c['runs_valid']:>2}/{c['runs_total']:<2} "
              f"{med('peak_total_pss_mib'):>9} {med('min_mem_available_mib'):>9} "
              f"{med('psi_memory_some_stall_ms'):>9} {med('psi_io_some_stall_ms'):>9} "
              f"{med('disk_write_mb'):>8} {med('peak_process_count'):>6} "
              f"{med('first_answer_s'):>8} {med('wall_time_s'):>8} {med('swap_delta_mib'):>7}")
    for entry in NOT_RUN:
        print(f"{entry['condition']:<5} {entry['mode']:<28} NOT RUN")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
