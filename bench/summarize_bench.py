#!/usr/bin/env python3
"""Build bench/results.csv, summary.json and NOTES.md from benchmark run JSON files.

Usage:
  python3 bench/summarize_bench.py <results_dir> [--csv bench/results.csv]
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
    "date", "commit", "machine", "runtime", "condition", "agents", "mode", "tasks_ok",
    "pss_mb", "swap_mb", "total_mem_mb", "min_mem_avail_mb", "mem_stall_ms", "io_stall_ms",
    "disk_write_mb", "process_count", "first_answer_s", "wall_time_s", "notes",
]

MEDIAN_KEYS = [
    "peak_total_pss_mib", "peak_total_rss_mib", "swap_delta_mib", "zram_delta_mib",
    "total_mem_mb", "min_mem_available_mib", "psi_memory_some_stall_ms",
    "psi_memory_full_stall_ms", "psi_io_some_stall_ms", "disk_write_mb",
    "peak_process_count", "first_answer_s", "wall_time_s", "usability_max_lag_ms",
    "idle_reclaim_before_pss_mib", "idle_reclaim_after_pss_mib", "idle_reclaim_delta_mib",
]


def load_meta(results_dir: Path) -> dict[str, Any]:
    meta_path = results_dir / "meta.json"
    if meta_path.is_file():
        return json.loads(meta_path.read_text())
    return {}


def meta_date(meta: dict[str, Any]) -> str:
    return str(meta.get("date") or "")


def meta_commit(meta: dict[str, Any]) -> str:
    return str(meta.get("commit_short", meta.get("commit", "")))


def meta_machine(meta: dict[str, Any]) -> str:
    return str(meta.get("machine", ""))


def commit_for_run(doc: dict[str, Any], meta: dict[str, Any]) -> str:
    date = str(doc.get("started_at") or "")[:10]
    sup = meta.get("supplement") or {}
    if date and str(sup.get("date") or "") == date and sup.get("commit_short"):
        return str(sup["commit_short"])
    return meta_commit(meta)


def runtime_for(doc: dict[str, Any]) -> str:
    rt = doc.get("runtime")
    if rt in ("opencode", "devin"):
        return str(rt)
    cond = str(doc.get("condition") or "")
    if cond.startswith("DV"):
        return "devin"
    return "opencode"


def reclaim_active(doc: dict[str, Any]) -> bool:
    cond = str(doc.get("condition") or "")
    s = doc.get("summary", {})
    return cond in ("OC-G", "DV-E") or s.get("idle_reclaim_before_pss_mib") is not None


def mode_for(doc: dict[str, Any]) -> str:
    arm = doc.get("arm", "?")
    if arm == "base":
        return "base"
    rt = runtime_for(doc)
    proto = "pooled serve" if rt == "opencode" else "pooled acp"
    if reclaim_active(doc):
        return f"quel+warden ({proto}, idle reclaim)"
    return f"quel+warden ({proto})"


def build_notes(doc: dict[str, Any]) -> str:
    s = doc.get("summary", {})
    cond = doc.get("condition") or doc.get("arm")
    agents = doc.get("agents")
    tasks_ok = s.get("tasks_ok", 0)
    tasks_total = s.get("tasks_total", agents)
    valid = bool(doc.get("valid"))
    failures = doc.get("failure_classes") or []
    attempts = doc.get("attempts") or []
    task_retries = int(doc.get("task_retry_count", 0) or 0)
    whole_attempts = len(attempts) if attempts else int(doc.get("attempt_used", 1) or 1)
    note_bits = [f"run={doc.get('run_id')}"]
    if valid:
        note_bits.append("valid")
    else:
        if "provider_quota" in failures:
            note_bits.append("INVALID (quota)")
        elif "oom" in failures:
            note_bits.append("INVALID (OOM)")
        elif any(a.get("timed_out") for a in doc.get("agent_results", [])):
            note_bits.append("INVALID (timeout)")
        else:
            note_bits.append(f"INVALID tasks={tasks_ok}/{tasks_total}")
        if failures:
            note_bits.append(f"failures={','.join(failures)}")
        failed_agents = [a for a in doc.get("agent_results", []) if not a.get("ok")]
        if failed_agents:
            outcomes = ",".join(
                f"{a.get('index')}:exit={a.get('exit_code')}" for a in failed_agents
            )
            note_bits.append(f"failed_agents=[{outcomes}]")
    if whole_attempts > 1:
        note_bits.append(f"whole_run_attempts={whole_attempts}")
    if task_retries:
        note_bits.append(f"task_retries={task_retries}")
    usefulness = s.get("usability_note", "")
    if usefulness:
        note_bits.append(usefulness)
    if s.get("usability_max_lag_ms") is not None:
        note_bits.append(f"max_lag={s.get('usability_max_lag_ms')}ms")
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
        if s.get("idle_reclaim_before_pss_mib") is not None:
            note_bits.append(f"idle_pss_before={s.get('idle_reclaim_before_pss_mib')}MiB")
        if s.get("idle_reclaim_after_pss_mib") is not None:
            note_bits.append(f"idle_pss_after={s.get('idle_reclaim_after_pss_mib')}MiB")
        if s.get("idle_reclaim_delta_mib") is not None:
            note_bits.append(f"idle_pss_delta={s.get('idle_reclaim_delta_mib')}MiB")
    if s.get("zram_delta_mib") is not None:
        note_bits.append(f"zram_delta={s.get('zram_delta_mib')}MiB")
    return "; ".join(note_bits)


def row_for_run(doc: dict[str, Any], meta: dict[str, Any]) -> dict[str, Any]:
    s = doc.get("summary", {})
    arm = doc.get("arm", "?")
    cond = doc.get("condition") or arm
    agents = doc.get("agents") if isinstance(doc.get("agents"), int) else s.get("tasks_total")
    tasks_ok = s.get("tasks_ok", 0)
    tasks_total = s.get("tasks_total", agents)
    started = doc.get("started_at", "")
    return {
        "date": started[:10] if started else meta_date(meta),
        "commit": commit_for_run(doc, meta),
        "machine": meta_machine(meta),
        "runtime": runtime_for(doc),
        "condition": cond,
        "agents": agents,
        "mode": mode_for(doc),
        "tasks_ok": f"{tasks_ok}/{tasks_total}",
        "pss_mb": s.get("peak_total_pss_mib", ""),
        "swap_mb": s.get("swap_delta_mib", ""),
        "total_mem_mb": s.get("total_mem_mb", ""),
        "min_mem_avail_mb": s.get("min_mem_available_mib", ""),
        "mem_stall_ms": s.get("psi_memory_some_stall_ms", ""),
        "io_stall_ms": s.get("psi_io_some_stall_ms", ""),
        "disk_write_mb": s.get("disk_write_mb", ""),
        "process_count": s.get("peak_process_count", ""),
        "first_answer_s": s.get("first_answer_s", ""),
        "wall_time_s": s.get("wall_time_s", ""),
        "notes": build_notes(doc),
    }


def not_run_rows(results_dir: Path, meta: dict[str, Any]) -> list[dict[str, Any]]:
    p = results_dir / "not_run.json"
    if not p.is_file():
        return []
    entries = json.loads(p.read_text())
    rows: list[dict[str, Any]] = []
    for entry in entries:
        row = {c: "" for c in COLUMNS}
        row.update({
            "date": meta_date(meta),
            "commit": meta_commit(meta),
            "machine": meta_machine(meta),
            "runtime": entry.get("runtime", ""),
            "condition": entry.get("condition", ""),
            "agents": entry.get("agents", ""),
            "mode": entry.get("mode", ""),
            "notes": entry.get("notes", "not run"),
        })
        rows.append(row)
    return rows


def stats(vals: list[float]) -> Optional[dict[str, float]]:
    if not vals:
        return None
    mean = statistics.fmean(vals)
    stdev = statistics.stdev(vals) if len(vals) > 1 else 0.0
    return {
        "median": round(statistics.median(vals), 2),
        "min": round(min(vals), 2),
        "max": round(max(vals), 2),
        "mean": round(mean, 2),
        "stdev": round(stdev, 2),
        "cv_pct": round((stdev / mean) * 100.0, 1) if mean else 0.0,
        "n": len(vals),
    }


def write_notes(results_dir: Path, meta: dict[str, Any], docs: list[dict[str, Any]],
                rows: list[dict[str, Any]], conditions: dict[str, Any],
                not_run: list[dict[str, Any]]) -> None:
    lines: list[str] = ["# Benchmark run notes", ""]
    run_meta = meta.get("run", {})
    lines += [
        f"- Date: {meta.get('date', '')}",
        f"- Commit: `{meta_commit(meta)}` (dirty={meta.get('git_dirty')})",
        f"- Machine: {meta_machine(meta)}",
        f"- Models: `{run_meta.get('models_by_runtime', run_meta.get('model', ''))}`",
        f"- Timeout: {run_meta.get('timeout_s')} s per agent; runs/condition: "
        f"{run_meta.get('runs_per_condition')}; cooldown: {run_meta.get('cooldown_s')} s",
        f"- Task retries: {run_meta.get('task_retries')} (backoff "
        f"{run_meta.get('task_retry_delay_s')} s); whole-run attempts: up to 3",
        f"- Tools: {json.dumps(meta.get('tools', {}), default=str)}",
        "",
        "## Runs and retries",
        "",
        "| Runtime | Condition | Run | Valid | Tasks | Attempts | Task retries | Failure classes | Notes |",
        "|---|---|---|---|---|---:|---:|---|---|",
    ]
    sup = meta.get("supplement") or {}
    if sup:
        lines.insert(4, (
            f"- Supplement: {sup.get('date', '')} opencode quota-reset reruns, "
            f"commit `{sup.get('commit_short', '')}` (dirty={sup.get('git_dirty')}); "
            f"{sup.get('reason', '')}"
        ))
    for d in sorted(docs, key=lambda x: (runtime_for(x), str(x.get("condition")), str(x.get("run_id")))):
        s = d.get("summary", {})
        attempts = d.get("attempts") or []
        lines.append(
            f"| {runtime_for(d)} | {d.get('condition')} | {d.get('run_id')} | "
            f"{d.get('valid')} | {s.get('tasks_ok')}/{s.get('tasks_total')} | "
            f"{len(attempts) if attempts else d.get('attempt_used', 1)} | "
            f"{d.get('task_retry_count', 0)} | "
            f"{','.join(d.get('failure_classes') or []) or '-'} | {build_notes(d)} |"
        )
    lines += ["", "## Condition summary", ""]
    for cond, c in conditions.items():
        lines.append(
            f"- `{cond}` ({c.get('runtime')}, {c.get('mode')}): "
            f"{c.get('runs_valid')}/{c.get('runs_total')} valid runs"
        )
    if not_run:
        lines += ["", "## Not run / aborted conditions", ""]
        for entry in not_run:
            lines.append(
                f"- `{entry.get('condition')}` ({entry.get('runtime')}, "
                f"{entry.get('agents')} agents): {entry.get('notes')}"
            )
    retry_lines: list[str] = []
    for d in docs:
        attempts = d.get("attempts") or []
        if len(attempts) > 1 or d.get("retry_events"):
            retry_lines.append(
                f"- `{runtime_for(d)}/{d.get('condition')}/{d.get('run_id')}`: "
                f"whole_run_attempts={len(attempts) if attempts else 1}, "
                f"task_retry_events={json.dumps(d.get('retry_events') or [])}"
            )
    if retry_lines:
        lines += ["", "## Transparent retry log", ""] + retry_lines
    (results_dir / "NOTES.md").write_text("\n".join(lines) + "\n")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("results_dir", nargs="?", default="bench/results/2026-12-21-multi-runtime")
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
    extra_rows = not_run_rows(results_dir, meta)
    rows.extend(extra_rows)
    rows.sort(key=lambda r: (str(r.get("runtime", "")), str(r["condition"]),
                             str(r.get("notes", ""))))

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
        first = cdocs[0]
        summary: dict[str, Any] = {
            "runtime": runtime_for(first),
            "mode": mode_for(first),
            "agents": first.get("agents"),
            "runs_total": len(cdocs),
            "runs_valid": len(valid),
            "metrics": {},
            "runs": [],
        }
        for d in cdocs:
            s = d.get("summary", {})
            attempts = d.get("attempts") or []
            summary["runs"].append({
                "run_id": d.get("run_id"),
                "valid": d.get("valid"),
                "failure_classes": d.get("failure_classes") or [],
                "tasks_ok": s.get("tasks_ok"),
                "tasks_total": s.get("tasks_total"),
                "peak_total_pss_mib": s.get("peak_total_pss_mib"),
                "swap_delta_mib": s.get("swap_delta_mib"),
                "zram_delta_mib": s.get("zram_delta_mib"),
                "total_mem_mb": s.get("total_mem_mb"),
                "min_mem_available_mib": s.get("min_mem_available_mib"),
                "psi_memory_some_stall_ms": s.get("psi_memory_some_stall_ms"),
                "psi_io_some_stall_ms": s.get("psi_io_some_stall_ms"),
                "disk_write_mb": s.get("disk_write_mb"),
                "peak_process_count": s.get("peak_process_count"),
                "first_answer_s": s.get("first_answer_s"),
                "wall_time_s": s.get("wall_time_s"),
                "usability_note": s.get("usability_note"),
                "task_retry_count": d.get("task_retry_count", 0),
                "attempts_used": len(attempts) if attempts else d.get("attempt_used", 1),
                "pool_spawn_count": s.get("pool_spawn_count"),
                "pool_daemons": s.get("pool_daemons"),
                "pool_reclaim": s.get("pool_reclaim"),
                "idle_reclaim_before_pss_mib": s.get("idle_reclaim_before_pss_mib"),
                "idle_reclaim_after_pss_mib": s.get("idle_reclaim_after_pss_mib"),
                "idle_reclaim_delta_mib": s.get("idle_reclaim_delta_mib"),
            })
        for key in MEDIAN_KEYS:
            vals = [float(d["summary"][key]) for d in valid
                    if d.get("summary", {}).get(key) is not None]
            sb = stats(vals)
            if sb:
                summary["metrics"][key] = sb
        conditions[cond] = summary

    not_run: list[dict[str, Any]] = []
    p_nr = results_dir / "not_run.json"
    if p_nr.is_file():
        try:
            not_run = json.loads(p_nr.read_text())
        except Exception:  # noqa: BLE001
            not_run = []

    out = {"results_dir": str(results_dir), "meta": meta, "conditions": conditions, "not_run": not_run}
    (results_dir / "summary.json").write_text(json.dumps(out, indent=2))
    write_notes(results_dir, meta, docs, extra_rows, conditions, not_run)

    print(f"Wrote {csv_path} ({len(rows)} rows), summary.json and NOTES.md")
    print(f"{'Runtime':<8} {'Cond':<5} {'Mode':<36} {'N':>4} {'PSS med':>9} {'Swap':>7} "
          f"{'Total':>8} {'MemAvail':>9} {'MemPSI':>8} {'IOPSI':>8} {'Procs':>6} "
          f"{'1stAns':>7} {'Wall':>7}")
    for cond, c in conditions.items():
        m = c["metrics"]
        def med(k: str) -> str:
            return f"{m[k]['median']:.1f}" if k in m else "-"
        print(f"{c['runtime']:<8} {cond:<5} {c['mode']:<36} {c['runs_valid']:>2}/{c['runs_total']:<2} "
              f"{med('peak_total_pss_mib'):>9} {med('swap_delta_mib'):>7} "
              f"{med('total_mem_mb'):>8} {med('min_mem_available_mib'):>9} "
              f"{med('psi_memory_some_stall_ms'):>8} {med('psi_io_some_stall_ms'):>8} "
              f"{med('peak_process_count'):>6} {med('first_answer_s'):>7} {med('wall_time_s'):>7}")
    for entry in not_run:
        print(f"{entry.get('runtime', ''):<8} {entry.get('condition', ''):<5} "
              f"{entry.get('mode', ''):<36} NOT RUN: {entry.get('notes', '')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
