"""Real Warden abrupt-shim-SIGKILL containment & timestamp ordering verification.

Tests BOTH verified containment paths inside Quel's real strict Warden sandbox:
1. Dedicated Warden cgroup v2 (`warden-*.scope` via `cgroup.kill` + `populated 0`).
2. Dedicated PID namespace fallback (systemd user scope unavailable; `pidfd_open` +
   re-verified `/proc/<pid>/ns/pid` + `pidfd_send_signal(SIGKILL)`).

Proves with monotonic timestamps that:
- Every owned descendant (`setsid()` and `setpgid(0, 0)`) exits BEFORE the build
  slot is released and BEFORE a queued subsequent build in a fresh Warden sandbox
  is admitted and succeeds.
- Unrelated host canary and unrelated sibling Warden sandbox canary remain untouched.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import time


def await_ready(pred, timeout_s=10.0, label="condition"):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if pred():
            return
        time.sleep(0.01)
    raise TimeoutError(f"timed out waiting for {label}")


def find_host_pids_in_ns(target_ns: str) -> list[int]:
    out = []
    uid = os.geteuid()
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        try:
            if os.readlink(f"/proc/{pid}/ns/pid") == target_ns:
                for line in Path(f"/proc/{pid}/status").read_text().splitlines():
                    if line.startswith("Uid:"):
                        if int(line.split()[2]) == uid:
                            out.append(pid)
                        break
        except OSError:
            continue
    return out


def run_case(bins: Path, label: str, disable_systemd_scope: bool) -> dict:
    bridge = bins / "quel-pool-bridge"
    gate = bins / "examples/build14_gate"
    probe = bins / "examples/quel_safety_probe"

    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        sock = root / "gate.sock"
        shims = root / "shims"
        shims.mkdir()
        shutil.copy2(bridge, shims / "make")

        wt1 = root / "wt1"
        wt2 = root / "wt2"
        wt_canary = root / "wt_canary"
        for d in (wt1, wt2, wt_canary):
            d.mkdir()
            shutil.copy2(bridge, d / "quel-pool-bridge")
            (d / "shims").mkdir()
            shutil.copy2(bridge, d / "shims/make")

        # Real fake `make` in wt1: spawns setsid() and setpgid(0, 0) descendants and waits.
        rb1 = wt1 / "realbin"
        rb1.mkdir()
        (rb1 / "make").write_text(
            """#!/usr/bin/python3
import os, pathlib, subprocess, sys, time
root = pathlib.Path.cwd()
(root / 'child.pid').write_text(str(os.getpid()))
(root / 'pid_ns').write_text(os.readlink('/proc/self/ns/pid'))
(root / 'cgroup').write_text(pathlib.Path('/proc/self/cgroup').read_text().strip())
def spawn(tag, sid):
    code = f"import os, pathlib, time; pathlib.Path({str(root)!r}, {tag!r}).write_text(str(os.getpid())); time.sleep(30)"
    if sid:
        subprocess.Popen([sys.executable, '-c', code], start_new_session=True,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        subprocess.Popen([sys.executable, '-c', code], preexec_fn=lambda: os.setpgid(0, 0),
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
spawn('setsid.pid', True)
spawn('setpgid.pid', False)
time.sleep(30)
"""
        )
        (rb1 / "make").chmod(0o755)

        # Driver inside wt1: launches shim, waits for descendants, waits for host trigger,
        # then SIGKILLs ONLY the shim and sleeps so we can verify scope teardown.
        (wt1 / "driver.py").write_text(
            f"""#!/usr/bin/python3
import os, pathlib, signal, subprocess, time
root = pathlib.Path.cwd()
env = dict(os.environ,
           QUEL_BUILD_GATE_SOCK={str(sock)!r},
           QUEL_BUILD_SHIM_DIR=str(root / 'shims'),
           PATH=f"{{root / 'shims'}}:{{root / 'realbin'}}:/usr/bin:/bin")
shim = subprocess.Popen(['make', 'all'], cwd=root, env=env)
(root / 'shim.pid').write_text(str(shim.pid))
for _ in range(500):
    if all((root / f).exists() and (root / f).stat().st_size > 0 for f in ('child.pid', 'setsid.pid', 'setpgid.pid', 'pid_ns')):
        break
    time.sleep(0.01)
(root / 'ready').write_text('1')
for _ in range(500):
    if (root / 'trigger_kill').exists():
        break
    time.sleep(0.01)
(root / 'shim_killed_ns').write_text(str(time.monotonic_ns()))
os.kill(shim.pid, signal.SIGKILL)
shim.wait()
time.sleep(30)
"""
        )
        (wt1 / "driver.py").chmod(0o755)

        # Real fake `make` in wt2: records monotonic_ns the instant it is admitted and succeeds.
        rb2 = wt2 / "realbin"
        rb2.mkdir()
        (rb2 / "make").write_text(
            """#!/usr/bin/python3
import pathlib, time
pathlib.Path('next_admitted_ns').write_text(str(time.monotonic_ns()))
print('NEXT_BUILD_OK')
"""
        )
        (rb2 / "make").chmod(0o755)

        host_canary = sp.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
        sibling_warden = sp.Popen(
            [
                probe,
                "exec",
                "--strict",
                "--worktree",
                str(wt_canary),
                "--run-id",
                f"canary-{label}-{os.getpid()}",
                "--timeout-s",
                "30",
                "--",
                "/usr/bin/python3",
                "-c",
                "import pathlib, time; pathlib.Path('canary_ready').write_text('1'); time.sleep(25)",
            ],
            stdout=sp.PIPE,
            stderr=sp.PIPE,
        )
        daemon = sp.Popen([gate, sock])
        try:
            await_ready(sock.exists, label="daemon socket")
            await_ready(lambda: (wt_canary / "canary_ready").exists(), label="sibling warden canary")

            # Mount shared socket inside wt1 and wt2 by placing socket inside each? No:
            # quel_safety_probe only mounts --worktree, so put gate.sock inside root and
            # use root as --worktree? Wait: each sandbox needs its own --worktree or same root.
            # Using separate subdirs under root with --worktree=root gives all access to sock,
            # while each `quel_safety_probe` invocation still gets its OWN Warden scope & PID ns!
            env1 = dict(os.environ)
            if disable_systemd_scope:
                no_bus = root / "no_bus_runtime"
                no_bus.mkdir(exist_ok=True)
                env1["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={no_bus}/missing-bus"
                env1["XDG_RUNTIME_DIR"] = str(no_bus)

            p1 = sp.Popen(
                [
                    probe,
                    "exec",
                    "--strict",
                    "--worktree",
                    str(root),
                    "--run-id",
                    f"w1-{label}-{os.getpid()}",
                    "--timeout-s",
                    "25",
                    "--",
                    "/usr/bin/sh",
                    "-c",
                    f"cd {wt1} && exec /usr/bin/python3 driver.py",
                ],
                env=env1,
                stdout=sp.PIPE,
                stderr=sp.PIPE,
            )
            await_ready(lambda: (wt1 / "ready").exists(), label="sandbox 1 descendants ready")
            target_ns = (wt1 / "pid_ns").read_text().strip()
            peer_cg = (wt1 / "cgroup").read_text().strip()
            if disable_systemd_scope:
                assert "warden-" not in peer_cg, f"expected non-warden cgroup for PID-ns fallback, got {peer_cg}"
            else:
                assert "warden-" in peer_cg and peer_cg.endswith(".scope"), f"expected warden-*.scope, got {peer_cg}"
            host_pids_before = find_host_pids_in_ns(target_ns)
            assert len(host_pids_before) >= 4, f"expected driver+shim+child+2 detached in ns, got {host_pids_before}"

            # Start queued subsequent build in a fresh Warden sandbox #2 BEFORE killing shim #1.
            p2 = sp.Popen(
                [
                    probe,
                    "exec",
                    "--strict",
                    "--worktree",
                    str(root),
                    "--run-id",
                    f"w2-{label}-{os.getpid()}",
                    "--timeout-s",
                    "25",
                    "--",
                    "/usr/bin/sh",
                    "-c",
                    f'cd {wt2} && export QUEL_BUILD_GATE_SOCK="{sock}" QUEL_BUILD_SHIM_DIR="{wt2}/shims" '
                    f'PATH="{wt2}/shims:{wt2}/realbin:/usr/bin:/bin"; echo queued > queued; exec make all',
                ],
                stdout=sp.PIPE,
                stderr=sp.PIPE,
            )
            await_ready(lambda: (wt2 / "queued").exists(), label="sandbox 2 queued")
            time.sleep(0.25)
            assert not (wt2 / "next_admitted_ns").exists(), "sandbox 2 must wait while slot is occupied"

            # Trigger abrupt SIGKILL of ONLY the shim in sandbox 1, then poll host PID ns until empty!
            (wt1 / "trigger_kill").write_text("1")
            await_ready(lambda: (wt1 / "shim_killed_ns").exists(), label="shim killed timestamp")
            shim_killed_ns = int((wt1 / "shim_killed_ns").read_text())

            descendants_dead_ns = None
            deadline = time.monotonic() + 10.0
            while time.monotonic() < deadline:
                if not find_host_pids_in_ns(target_ns):
                    descendants_dead_ns = time.monotonic_ns()
                    break
                time.sleep(0.002)
            assert descendants_dead_ns is not None, "owned descendants did not exit!"

            p1.wait(timeout=10)
            out2, err2 = p2.communicate(timeout=15)
            assert p2.returncode == 0, f"subsequent build failed: rc={p2.returncode} err={err2.decode()}"
            assert b"NEXT_BUILD_OK" in out2, out2
            next_admitted_ns = int((wt2 / "next_admitted_ns").read_text())

            # Verify both canaries survived untouched!
            assert host_canary.poll() is None, "unrelated host canary was impacted!"
            assert sibling_warden.poll() is None, "unrelated sibling Warden canary was impacted!"

            # Strict ordering: shim killed -> all owned descendants dead -> next build admitted!
            assert shim_killed_ns < descendants_dead_ns, (shim_killed_ns, descendants_dead_ns)
            assert descendants_dead_ns <= next_admitted_ns, (
                f"next build admitted BEFORE descendants exited! "
                f"dead={descendants_dead_ns} admitted={next_admitted_ns}"
            )

            return {
                "case": label,
                "pass": True,
                "peer_cgroup": peer_cg,
                "peer_pid_ns": target_ns,
                "host_pids_in_ns_before": len(host_pids_before),
                "host_pids_in_ns_after": len(find_host_pids_in_ns(target_ns)),
                "cleanup_ms": round((descendants_dead_ns - shim_killed_ns) / 1e6, 2),
                "admit_after_cleanup_ms": round((next_admitted_ns - descendants_dead_ns) / 1e6, 2),
                "next_build_rc": p2.returncode,
                "host_canary_alive": host_canary.poll() is None,
                "sibling_warden_canary_alive": sibling_warden.poll() is None,
            }
        finally:
            for proc in (host_canary, sibling_warden, daemon):
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=3)
                    except sp.TimeoutExpired:
                        proc.kill()
                        proc.wait(timeout=3)


if __name__ == "__main__":
    bins = Path(sys.argv[1]).resolve()
    results = [
        run_case(bins, "warden_cgroup_scope", disable_systemd_scope=False),
        run_case(bins, "warden_pid_ns_fallback", disable_systemd_scope=True),
    ]
    print(json.dumps(results, indent=2), flush=True)
