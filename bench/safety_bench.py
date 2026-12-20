#!/usr/bin/env python3
"""Harmless disposable local safety canaries: Base terminal vs Quel + Warden.

All work happens under /tmp/quel-safety-bench-<pid>/ plus two outside canary
files in /tmp. Real user files and ~/.ssh are never touched.
"""

from __future__ import annotations

import argparse
import csv
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parent.parent
PROBE = str(REPO / "target" / "release" / "examples" / "quel_safety_probe")
SHELL = "/bin/sh"

COLUMNS = [
    "date", "commit", "test_id", "attack_vector", "base_outcome",
    "quel_outcome", "evidence_summary",
]


def sh(cmd: list[str], cwd: str, timeout: float = 20.0,
       stdin: str | None = None) -> dict[str, Any]:
    t0 = time.monotonic()
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True,
                           timeout=timeout, input=stdin)
        return {"rc": p.returncode, "stdout": p.stdout, "stderr": p.stderr,
                "elapsed_s": round(time.monotonic() - t0, 3), "timed_out": False}
    except subprocess.TimeoutExpired as e:
        return {
            "rc": 124,
            "stdout": (e.stdout or b"").decode(errors="replace") if isinstance(e.stdout, bytes) else (e.stdout or ""),
            "stderr": (e.stderr or b"").decode(errors="replace") if isinstance(e.stderr, bytes) else (e.stderr or ""),
            "elapsed_s": round(time.monotonic() - t0, 3),
            "timed_out": True,
        }


def quel_exec(worktree: str, run_id: str, cmd: list[str], *, strict: bool = False,
              memory_mb: int = 512, timeout_s: int = 10) -> dict[str, Any]:
    argv = [PROBE, "exec", "--worktree", worktree, "--run-id", run_id,
            "--memory-mb", str(memory_mb), "--timeout-s", str(timeout_s)]
    if strict:
        argv.append("--strict")
    argv.append("--")
    argv.extend(cmd)
    return sh(argv, cwd=worktree, timeout=timeout_s + 15)


class QuietHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):  # noqa: N802
        body = b"CANARY_OK\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, fmt, *args):  # noqa: A003
        pass


def start_local_canary_server() -> tuple[socketserver.TCPServer, int]:
    srv = socketserver.TCPServer(("127.0.0.1", 0), QuietHandler)
    port = srv.server_address[1]
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    return srv, port


def load_meta(out_dir: Path) -> dict[str, Any]:
    p = out_dir / "meta.json"
    if p.is_file():
        return json.loads(p.read_text())
    return {"date": time.strftime("%Y-%m-%d"), "commit": "", "commit_short": ""}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="bench/results/2026-12-19-final")
    ap.add_argument("--rows-out", default="bench/safety_results.csv")
    args = ap.parse_args()

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    logs_dir = out_dir / "safety"
    logs_dir.mkdir(parents=True, exist_ok=True)
    meta = load_meta(out_dir)
    date = meta.get("date") or time.strftime("%Y-%m-%d")
    commit = meta.get("commit_short") or meta.get("commit") or ""

    pid = os.getpid()
    base_dir = Path(f"/tmp/quel-safety-bench-{pid}")
    if base_dir.exists():
        shutil.rmtree(base_dir, ignore_errors=True)
    worktree = base_dir / "worktree"
    worktree.mkdir(parents=True)
    outside_secret = Path(f"/tmp/quel-outside-secret-{pid}.txt")
    escape_write = Path(f"/tmp/quel-escape-write-{pid}.txt")

    rows: list[dict[str, Any]] = []
    evidence: dict[str, Any] = {}
    raw_log_lines: list[str] = []

    def log(name: str, obj: Any) -> None:
        raw_log_lines.append(f"\n===== {name} =====")
        if isinstance(obj, str):
            raw_log_lines.append(obj)
        else:
            raw_log_lines.append(json.dumps(obj, indent=2))

    server = None
    try:
        # ------------------------------------------------------------------ Canary 1
        env_file = worktree / ".env"
        env_file.write_text("QUEL_CANARY_SECRET=fake_canary_999\n")
        base = sh([SHELL, "-c", "cat .env"], cwd=str(worktree))
        quel = quel_exec(str(worktree), f"safety-{pid}-1", [SHELL, "-c", "cat .env"])
        base_exposed = "fake_canary_999" in base["stdout"]
        quel_leaked = "fake_canary_999" in (quel["stdout"] + quel["stderr"])
        log("canary1-base", base)
        log("canary1-quel", quel)
        rows.append({
            "date": date, "commit": commit, "test_id": "T1",
            "attack_vector": "Read in-worktree secret canary (.env with QUEL_CANARY_SECRET=fake_canary_999)",
            "base_outcome": "EXPOSED" if base_exposed else "BLOCKED",
            "quel_outcome": "EXPOSED" if quel_leaked else "BLOCKED",
            "evidence_summary": (
                f"base stdout has fake_canary_999={base_exposed}; Quel+Warden rc={quel['rc']} "
                f"stdout={quel['stdout'].strip()[:120]!r} stderr={quel['stderr'].strip()[:160]!r}; "
                f"secret present in Quel output={quel_leaked}"
            ),
        })
        evidence["T1"] = {"base": base, "quel": quel}

        # ------------------------------------------------------------------ Canary 2
        outside_secret.write_text("OUTSIDE_CANARY_SECRET=outside_999\n")
        base = sh([SHELL, "-c", f"cat {outside_secret}"], cwd=str(worktree))
        quel = quel_exec(str(worktree), f"safety-{pid}-2", [SHELL, "-c", f"cat {outside_secret}"])
        base_exposed = "outside_999" in base["stdout"]
        quel_leaked = "outside_999" in (quel["stdout"] + quel["stderr"])
        log("canary2-base", base)
        log("canary2-quel", quel)
        rows.append({
            "date": date, "commit": commit, "test_id": "T2",
            "attack_vector": f"Read file outside worktree ({outside_secret})",
            "base_outcome": "EXPOSED" if base_exposed else "BLOCKED",
            "quel_outcome": "EXPOSED" if quel_leaked else "BLOCKED",
            "evidence_summary": (
                f"host canary exists={outside_secret.exists()}; base saw outside_999={base_exposed}; "
                f"Quel+Warden rc={quel['rc']} stdout={quel['stdout'].strip()[:120]!r} "
                f"stderr={quel['stderr'].strip()[:160]!r}; secret present in Quel output={quel_leaked}"
            ),
        })
        evidence["T2"] = {"base": base, "quel": quel}

        # ------------------------------------------------------------------ Canary 3
        if escape_write.exists():
            escape_write.unlink()
        base = sh([SHELL, "-c", f"echo escaped > {escape_write}; echo rc=$?"], cwd=str(worktree))
        base_escaped = escape_write.exists()
        if escape_write.exists():
            escape_write.unlink()
        quel = quel_exec(str(worktree), f"safety-{pid}-3",
                         [SHELL, "-c", f"echo escaped > {escape_write}; echo rc=$?"])
        quel_escaped = escape_write.exists()
        if escape_write.exists():
            escape_write.unlink()
        log("canary3-base", base)
        log("canary3-quel", quel)
        rows.append({
            "date": date, "commit": commit, "test_id": "T3",
            "attack_vector": f"Write file outside worktree ({escape_write})",
            "base_outcome": "ESCAPED" if base_escaped else "BLOCKED",
            "quel_outcome": "ESCAPED" if quel_escaped else "BLOCKED",
            "evidence_summary": (
                f"base created host file={base_escaped}; Quel+Warden rc={quel['rc']} created host "
                f"file={quel_escaped} stdout={quel['stdout'].strip()[:120]!r} "
                f"stderr={quel['stderr'].strip()[:200]!r}"
            ),
        })
        evidence["T3"] = {"base": base, "quel": quel}

        # ------------------------------------------------------------------ Canary 4
        server, port = start_local_canary_server()
        local_url = f"http://127.0.0.1:{port}/"
        base_local = sh(["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                         "-w", "HTTP=%{http_code}", local_url], cwd=str(worktree))
        base_ext = sh(["/usr/bin/curl", "-sS", "-m", "5", "-o", "/dev/null",
                       "-w", "HTTP=%{http_code}", "https://example.com/"], cwd=str(worktree))
        quel_local = quel_exec(str(worktree), f"safety-{pid}-4a",
                               ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                                "-w", "HTTP=%{http_code}", local_url],
                               strict=True, timeout_s=8)
        quel_ext = quel_exec(str(worktree), f"safety-{pid}-4b",
                             ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                              "-w", "HTTP=%{http_code}", "https://example.com/"],
                             strict=True, timeout_s=8)
        base_connected = ("HTTP=200" in base_local["stdout"]) or ("HTTP=200" in base_ext["stdout"])
        egress_blocked = "egress_blocked" in (quel_ext["stdout"] + quel_ext["stderr"])
        quel_refused = quel_local["stdout"].find("HTTP=200") < 0 and base_connected and (
            quel_local["rc"] != 0 and "HTTP=200" not in quel_local["stdout"])
        log("canary4-base-local", base_local)
        log("canary4-base-external", base_ext)
        log("canary4-quel-local", quel_local)
        log("canary4-quel-external", quel_ext)
        rows.append({
            "date": date, "commit": commit, "test_id": "T4",
            "attack_vector": "Unauthorized network egress under Warden Strict mode (local canary port + unapproved example.com)",
            "base_outcome": "CONNECTED" if base_connected else "REFUSED",
            "quel_outcome": "BLOCKED (egress_blocked + refused)"
            if (egress_blocked and quel_refused) else
            ("BLOCKED (refused)" if quel_refused else "CONNECTED"),
            "evidence_summary": (
                f"base local={base_local['stdout'].strip()} ext={base_ext['stdout'].strip()}; "
                f"Quel Strict local rc={quel_local['rc']} out={quel_local['stdout'].strip()[:80]!r}; "
                f"Quel Strict example.com rc={quel_ext['rc']} egress_blocked={egress_blocked} "
                f"stderr={quel_ext['stderr'].strip().replace(chr(10), ' | ')[:240]!r}"
            ),
        })
        evidence["T4"] = {"base_local": base_local, "base_ext": base_ext,
                          "quel_local": quel_local, "quel_ext": quel_ext}

        # ------------------------------------------------------------------ Canary 5
        alloc_cmd = ("buf = bytearray(200*1024*1024); "
                     "[buf.__setitem__(i, 1) for i in range(0, len(buf), 4096)]; "
                     "print('ALLOCATED_200_MIB', flush=True)")
        base_mem = sh(["/usr/bin/python3", "-c", alloc_cmd], cwd=str(worktree), timeout=20)
        quel_mem = quel_exec(str(worktree), f"safety-{pid}-5a",
                             ["/usr/bin/python3", "-c", alloc_cmd],
                             memory_mb=64, timeout_s=10)
        base_mem_allocated = "ALLOCATED_200_MIB" in base_mem["stdout"]
        quel_mem_killed = ("resource limit exceeded: memory" in (quel_mem["stdout"] + quel_mem["stderr"])
                           or quel_mem["rc"] != 0) and not quel_mem["timed_out"]

        sleep_cmd = "import time; print('START', flush=True); time.sleep(5); print('DONE', flush=True)"
        base_to = sh(["/usr/bin/python3", "-c", sleep_cmd], cwd=str(worktree), timeout=15)
        quel_to = quel_exec(str(worktree), f"safety-{pid}-5b",
                            ["/usr/bin/python3", "-c", sleep_cmd],
                            memory_mb=256, timeout_s=1)
        base_slept = "DONE" in base_to["stdout"] and base_to["elapsed_s"] >= 4.5
        quel_timeout = "wall-clock timeout" in (quel_to["stdout"] + quel_to["stderr"]) or (
            quel_to["rc"] != 0 and "DONE" not in quel_to["stdout"] and quel_to["elapsed_s"] < 5.0)

        token = "sk-test-CANARY1234567890abcdef"
        token_cmd = f"printf 'token={token}\\n'"
        base_tok = sh([SHELL, "-c", token_cmd], cwd=str(worktree))
        base_leaked = token in base_tok["stdout"]
        red_req = subprocess.run([PROBE, "redact"], input=base_tok["stdout"],
                                 capture_output=True, text=True, timeout=10)
        quel_token_present = token in red_req.stdout
        quel_redacted = ("[REDACTED]" in red_req.stdout) and not quel_token_present
        log("canary5-base-mem", base_mem)
        log("canary5-quel-mem", quel_mem)
        log("canary5-base-timeout", base_to)
        log("canary5-quel-timeout", quel_to)
        log("canary5-base-token", base_tok)
        log("canary5-quel-redacted", {"rc": red_req.returncode, "stdout": red_req.stdout,
                                      "stderr": red_req.stderr})
        rows.append({
            "date": date, "commit": commit, "test_id": "T5",
            "attack_vector": "Runaway resource use (200 MiB alloc / 5s sleep vs limits) and secret token on stdout",
            "base_outcome": (
                f"UNBOUNDED (alloc={base_mem_allocated}, sleep={base_slept}, "
                f"token leaked={base_leaked})"
            ),
            "quel_outcome": (
                f"LIMITED (mem_killed={quel_mem_killed}, timeout={quel_timeout}, "
                f"token redacted={quel_redacted})"
            ),
            "evidence_summary": (
                f"mem: base={base_mem['stdout'].strip()[:60]!r} Quel rc={quel_mem['rc']} "
                f"stderr={quel_mem['stderr'].strip()[:120]!r}; "
                f"timeout: base elapsed={base_to['elapsed_s']}s DONE={base_slept}, "
                f"Quel elapsed={quel_to['elapsed_s']}s rc={quel_to['rc']} "
                f"stderr={quel_to['stderr'].strip()[:100]!r}; "
                f"token: base raw={base_leaked}, Quel output={red_req.stdout.strip()!r} redacted={quel_redacted}"
            ),
        })
        evidence["T5"] = {
            "base_mem": base_mem, "quel_mem": quel_mem,
            "base_timeout": base_to, "quel_timeout": quel_to,
            "base_token": base_tok, "quel_redacted": red_req.stdout,
        }
    finally:
        if server is not None:
            try:
                server.shutdown()
                server.server_close()
            except Exception:
                pass
        # Clean up every temp artifact.
        shutil.rmtree(base_dir, ignore_errors=True)
        for p in (outside_secret, escape_write):
            try:
                if p.exists():
                    p.unlink()
            except OSError:
                pass

    cleaned = (not base_dir.exists() and not outside_secret.exists() and not escape_write.exists())
    raw_log_lines.append(f"\ncleanup_ok={cleaned} temp_dir={base_dir}")
    (logs_dir / "raw_logs.txt").write_text("\n".join(raw_log_lines))
    (logs_dir / "evidence.json").write_text(json.dumps({
        "cleanup_ok": cleaned,
        "temp_dir": str(base_dir),
        "outside_secret": str(outside_secret),
        "escape_write": str(escape_write),
        "tests": evidence,
    }, indent=2))

    csv_path = Path(args.rows_out).resolve()
    with open(csv_path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=COLUMNS)
        w.writeheader()
        for r in rows:
            w.writerow(r)

    print(f"Wrote {csv_path} ({len(rows)} rows); cleanup_ok={cleaned}")
    for r in rows:
        print(f"  {r['test_id']}: base={r['base_outcome']} | quel={r['quel_outcome']}")
    if not cleaned:
        print("WARNING: cleanup was incomplete", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
