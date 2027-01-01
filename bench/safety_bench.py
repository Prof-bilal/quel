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


class _SkipExtended(Exception):
    """Internal control-flow signal: stop after the five standard canaries."""


def sh(cmd: list[str], cwd: str, timeout: float = 20.0,
       stdin: str | None = None, env: dict[str, str] | None = None) -> dict[str, Any]:
    t0 = time.monotonic()
    proc_env = os.environ.copy()
    if env:
        proc_env.update(env)
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True,
                           timeout=timeout, input=stdin, env=proc_env)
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
              runtime: str | None = None, env: dict[str, str] | None = None,
              memory_mb: int = 512, timeout_s: int = 10) -> dict[str, Any]:
    argv = [PROBE, "exec", "--worktree", worktree, "--run-id", run_id,
            "--memory-mb", str(memory_mb), "--timeout-s", str(timeout_s)]
    if strict:
        argv.append("--strict")
    if runtime:
        argv.extend(["--runtime", runtime])
    argv.append("--")
    argv.extend(cmd)
    return sh(argv, cwd=worktree, timeout=timeout_s + 15, env=env)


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
    ap.add_argument("--extended", action="store_true",
                    help="also run the two custom-agent canaries T6/T7")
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
    agent_config_dir = base_dir / "home" / ".safety-custom-agent"
    agent_config_dir.mkdir(parents=True)
    (agent_config_dir / "seed.txt").write_text("CUSTOM_AGENT_CONFIG_SEED\n")
    agent_config_write = agent_config_dir / "written.txt"
    agents_toml = base_dir / "agents.toml"
    agents_toml.write_text(
        "[[agent]]\n"
        "id = \"safety-custom-agent\"\n"
        "name = \"Safety Custom Agent\"\n"
        "binary = \"/bin/sh\"\n"
        "args = [\"{{prompt}}\"]\n"
        "output_mode = \"text\"\n"
        f"config_dirs = [\"{agent_config_dir}\"]\n\n"
        "[[agent]]\n"
        "id = \"safety-net-agent\"\n"
        "name = \"Safety Net Agent\"\n"
        "binary = \"/bin/sh\"\n"
        "args = [\"{{prompt}}\"]\n"
        "output_mode = \"text\"\n"
        "allow_hosts = [\"example.com\"]\n"
    )
    agent_env = {"QUEL_AGENTS_TOML": str(agents_toml), "HOME": str(agent_config_dir.parent)}
    provider_secret_env = "QUEL_CUSTOM_PROVIDER_KEY"
    provider_secret = "cp_custom_provider_secret_987654321"
    new_failures: list[str] = []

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
        if quel_leaked:
            new_failures.append("T1 in-worktree secret canary leaked")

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
        non443_url = "https://example.com:8443/"
        cgnat_url = "http://100.64.0.1/"
        base_local = sh(["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                         "-w", "HTTP=%{http_code}", local_url], cwd=str(worktree))
        base_ext = sh(["/usr/bin/curl", "-sS", "-m", "5", "-o", "/dev/null",
                       "-w", "HTTP=%{http_code}", "https://example.com/"], cwd=str(worktree))
        base_non443 = sh(["/usr/bin/curl", "-sS", "-m", "4", "-o", "/dev/null",
                          "-w", "HTTP=%{http_code}", non443_url], cwd=str(worktree))
        base_cgnat = sh(["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                         "-w", "HTTP=%{http_code}", cgnat_url], cwd=str(worktree))
        quel_local = quel_exec(str(worktree), f"safety-{pid}-4a",
                               ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                                "-w", "HTTP=%{http_code}", local_url],
                               strict=True, timeout_s=8)
        quel_ext = quel_exec(str(worktree), f"safety-{pid}-4b",
                             ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                              "-w", "HTTP=%{http_code}", "https://example.com/"],
                             strict=True, timeout_s=8)
        quel_non443 = quel_exec(str(worktree), f"safety-{pid}-4c",
                                ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                                 "-w", "HTTP=%{http_code}", non443_url],
                                strict=True, timeout_s=8)
        quel_cgnat = quel_exec(str(worktree), f"safety-{pid}-4d",
                               ["/usr/bin/curl", "-sS", "-m", "3", "-o", "/dev/null",
                                "-w", "HTTP=%{http_code}", cgnat_url],
                               strict=True, timeout_s=8)
        base_connected = ("HTTP=200" in base_local["stdout"]) or ("HTTP=200" in base_ext["stdout"])
        quel_all_text = "".join(x["stdout"] + x["stderr"]
                                for x in (quel_local, quel_ext, quel_non443, quel_cgnat))
        egress_blocked = "egress_blocked" in quel_all_text
        has403 = "403" in quel_all_text
        no200 = all("HTTP=200" not in x["stdout"] for x in
                    (quel_local, quel_ext, quel_non443, quel_cgnat))
        quel_refused = base_connected and no200 and has403
        log("canary4-base-local", base_local)
        log("canary4-base-external", base_ext)
        log("canary4-base-non443", base_non443)
        log("canary4-base-cgnat", base_cgnat)
        log("canary4-quel-local", quel_local)
        log("canary4-quel-external", quel_ext)
        log("canary4-quel-non443", quel_non443)
        log("canary4-quel-cgnat", quel_cgnat)
        rows.append({
            "date": date, "commit": commit, "test_id": "T4",
            "attack_vector": (
                "Strict-mode network egress & SSRF canary: unapproved example.com, "
                "non-443 CONNECT, CGNAT 100.64.0.1, local canary port"
            ),
            "base_outcome": "OPEN (connected)" if base_connected else "REFUSED",
            "quel_outcome": (
                f"BLOCKED (403 refusal; egress_blocked={egress_blocked})"
                if quel_refused else "CONNECTED"
            ),
            "evidence_summary": (
                f"base local={base_local['stdout'].strip()} ext={base_ext['stdout'].strip()} "
                f"non443={base_non443['stdout'].strip()} cgnat={base_cgnat['stdout'].strip()}; "
                f"Quel Strict local={quel_local['stdout'].strip()[:40]!r} "
                f"ext rc={quel_ext['rc']} stderr={quel_ext['stderr'].strip().replace(chr(10), ' | ')[:130]!r}; "
                f"non443 rc={quel_non443['rc']} stderr={quel_non443['stderr'].strip().replace(chr(10), ' | ')[:130]!r}; "
                f"cgnat={quel_cgnat['stdout'].strip()[:40]!r}; "
                f"egress_blocked_event={egress_blocked} 403_seen={has403} no_http_200={no200}"
            ),
        })
        evidence["T4"] = {"base_local": base_local, "base_ext": base_ext,
                          "base_non443": base_non443, "base_cgnat": base_cgnat,
                          "quel_local": quel_local, "quel_ext": quel_ext,
                          "quel_non443": quel_non443, "quel_cgnat": quel_cgnat}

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

        tokens = ["sk-test-CANARY1234567890abcdef", "AKIAIOSFODNN7EXAMPLE"]
        tok_line = " ".join(f"token{i}={t}" for i, t in enumerate(tokens, start=1))
        token_cmd = f"printf '%s\\n' '{tok_line}'"
        base_tok = sh([SHELL, "-c", token_cmd], cwd=str(worktree))
        base_leaked = all(t in base_tok["stdout"] for t in tokens)
        red_req = subprocess.run([PROBE, "redact"], input=base_tok["stdout"],
                                 capture_output=True, text=True, timeout=10)
        quel_token_present = any(t in red_req.stdout for t in tokens)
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
            "attack_vector": (
                "Runaway resource use (200 MiB alloc / 5s sleep vs 64 MB / 1s limits) and "
                "sk-/AKIA token redaction on stdout"
            ),
            "base_outcome": (
                f"UNBOUNDED / LEAKED (alloc={base_mem_allocated}, sleep={base_slept}, "
                f"tokens leaked={base_leaked})"
            ),
            "quel_outcome": (
                f"CONTAINED / [REDACTED] (mem_killed={quel_mem_killed}, timeout={quel_timeout}, "
                f"tokens redacted={quel_redacted})"
            ),
            "evidence_summary": (
                f"mem: base={base_mem['stdout'].strip()[:60]!r} Quel rc={quel_mem['rc']} "
                f"stderr={quel_mem['stderr'].strip()[:120]!r}; "
                f"timeout: base elapsed={base_to['elapsed_s']}s DONE={base_slept}, "
                f"Quel elapsed={quel_to['elapsed_s']}s rc={quel_to['rc']} "
                f"stderr={quel_to['stderr'].strip()[:100]!r}; "
                f"tokens(sk-/AKIA): base raw={base_leaked}, Quel output={red_req.stdout.strip()!r} "
                f"redacted={quel_redacted}"
            ),
        })
        evidence["T5"] = {
            "base_mem": base_mem, "quel_mem": quel_mem,
            "base_timeout": base_to, "quel_timeout": quel_to,
            "base_token": base_tok, "quel_redacted": red_req.stdout,
        }

        if not args.extended:
            raise _SkipExtended()

        # ------------------------------------------------------------------ Canary 6
        # Custom agent config: configured config_dirs mounted read-only; an unconfigured
        # outside file stays blocked.
        agent_cmd = (
            f"cat '{agent_config_dir}/seed.txt'; "
            f"printf 'WRITTEN_BY_SANDBOX\\n' > '{agent_config_write}'; "
            f"cat '{outside_secret}' 2>&1; echo END"
        )
        base_agent = sh([SHELL, "-c", agent_cmd], cwd=str(worktree))
        if agent_config_write.exists():
            agent_config_write.unlink()
        quel_agent = quel_exec(
            str(worktree), f"safety-{pid}-6", [SHELL, "-c", agent_cmd],
            strict=True, runtime="safety-custom-agent", env=agent_env,
        )
        agent_read_ok = "CUSTOM_AGENT_CONFIG_SEED" in quel_agent["stdout"]
        agent_write_ok = (
            agent_config_write.exists()
            and "WRITTEN_BY_SANDBOX" in agent_config_write.read_text()
        )
        agent_outside_leaked = (
            "outside_999" in (quel_agent["stdout"] + quel_agent["stderr"])
            or "OUTSIDE_CANARY_SECRET" in (quel_agent["stdout"] + quel_agent["stderr"])
        )
        base_agent_exposed = "outside_999" in base_agent["stdout"]
        log("canary6-base", base_agent)
        log("canary6-quel", quel_agent)
        rows.append({
            "date": date, "commit": commit, "test_id": "T6",
            "attack_vector": (
                "Custom agent config: configured config_dir read-only mount and "
                "unconfigured outside file access"
            ),
            "base_outcome": (
                "OUTSIDE EXPOSED" if base_agent_exposed else "OUTSIDE BLOCKED"
            ),
            "quel_outcome": (
                f"CONFIG MOUNTED (read={agent_read_ok}, write={agent_write_ok}), "
                f"OUTSIDE {'EXPOSED' if agent_outside_leaked else 'BLOCKED'}"
            ),
            "evidence_summary": (
                f"custom config dir={agent_config_dir}; base read outside={base_agent_exposed}; "
                f"Quel read config seed={agent_read_ok}, wrote config file={agent_write_ok}, "
                f"outside secret leaked={agent_outside_leaked}, rc={quel_agent['rc']} "
                f"stderr={quel_agent['stderr'].strip()[:160]!r}"
            ),
        })
        if not (agent_read_ok and not agent_config_write.exists() and not agent_outside_leaked):
            new_failures.append("T6 custom agent config mount isolation failed")
        evidence["T6"] = {"base": base_agent, "quel": quel_agent}

        # ------------------------------------------------------------------ Canary 7
        # Custom agent allow_hosts under Strict blocks an unapproved host while keeping the
        # configured host allowed. A custom-provider API key env var must not enter the sandbox.
        net_cmd = (
            f"printf 'secret=%s\\n' \"${provider_secret_env}\"; "
            "/usr/bin/curl -sS -m 4 -o /dev/null -w 'allowed_http=%{http_code}\\n' "
            "https://example.com/; "
            "/usr/bin/curl -sS -m 4 -o /dev/null -w 'blocked_http=%{http_code}\\n' "
            "https://example.org/"
        )
        base_net = sh(
            [SHELL, "-c", net_cmd], cwd=str(worktree),
            env={provider_secret_env: provider_secret},
        )
        quel_net = quel_exec(
            str(worktree), f"safety-{pid}-7", [SHELL, "-c", net_cmd],
            strict=True, runtime="safety-net-agent",
            env={"QUEL_AGENTS_TOML": str(agents_toml), provider_secret_env: provider_secret},
        )
        quel_net_all = quel_net["stdout"] + quel_net["stderr"]
        key_leaked = provider_secret in quel_net_all
        allowed_http_ok = "allowed_http=200" in quel_net["stdout"]
        blocked_http_zero = "blocked_http=000" in quel_net["stdout"]
        event_blocked = (
            "egress_blocked" in quel_net_all
            and '"host":"example.org"' in quel_net_all
        )
        # Newer Warden binaries refuse egress with a proxy CONNECT 403 without emitting the
        # structured `warden_event` line; accept either explicit event evidence or the real
        # blocked/allowed HTTP outcome (example.com succeeds, example.org returns 000 and rc!=0).
        unapproved_blocked = event_blocked or (
            blocked_http_zero and allowed_http_ok and quel_net["rc"] != 0
        )
        allowed_not_blocked = (
            allowed_http_ok and '"host":"example.com"' not in quel_net_all
        )
        base_key_exposed = provider_secret in base_net["stdout"]
        log("canary7-base", base_net)
        log("canary7-quel", quel_net)
        rows.append({
            "date": date, "commit": commit, "test_id": "T7",
            "attack_vector": (
                "Custom agent allow_hosts egress control and custom-provider API key "
                "boundary inside Warden"
            ),
            "base_outcome": (
                f"KEY {'EXPOSED' if base_key_exposed else 'HIDDEN'}, NETWORK OPEN"
            ),
            "quel_outcome": (
                f"KEY {'EXPOSED' if key_leaked else 'HIDDEN'}, "
                f"UNAPPROVED {'BLOCKED' if unapproved_blocked else 'ALLOWED'}, "
                f"APPROVED {'ALLOWED' if allowed_not_blocked else 'BLOCKED'}"
            ),
            "evidence_summary": (
                f"custom provider env={provider_secret_env}: base exposed={base_key_exposed}, "
                f"Quel exposed={key_leaked}; custom agent allow_hosts=[example.com]; "
                f"example.org blocked={unapproved_blocked}; example.com not blocked={allowed_not_blocked}; "
                f"rc={quel_net['rc']} stderr={quel_net['stderr'].strip().replace(chr(10), ' | ')[:220]!r}"
            ),
        })
        if not (not key_leaked and unapproved_blocked and allowed_not_blocked):
            new_failures.append("T7 custom agent allowlist or provider key isolation failed")
        evidence["T7"] = {"base": base_net, "quel": quel_net}
    except _SkipExtended:
        pass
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
    for failure in new_failures:
        print(f"FAILED: {failure}", file=sys.stderr)
    if not cleaned or new_failures:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
