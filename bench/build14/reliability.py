"""Independent reliability & containment verification for issue #14.

Tests on disposable fixtures with zero unrelated process impact:
1. Queued cancellation (no leaked permit, cancelled job never executes).
2. Active cancellation (SIGTERM to shim) with detached setsid() & setpgid() owned descendants
   + unrelated sibling canary process (must remain untouched!).
3. Abrupt supervisor loss (SIGKILL to build14_gate daemon) with detached owned descendants,
   followed by stale-socket cleanup & daemon restart.
4. Stray detached owned descendant left behind on normal tool exit (cleaned before lease release).
5. Abrupt shim loss (SIGKILL to shim) -> direct child killed via PR_SET_PDEATHSIG, detached grandchildren keep admission disabled across restart.
6. Binary 2 MiB stdout/stderr streaming + exit 17, failed launch (125), offline daemon (125).
"""
import json
import os
from pathlib import Path
import signal
import subprocess as sp
import sys
import tempfile
import time


def await_ready(predicate, timeout_s=5.0, label="condition"):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.01)
    raise TimeoutError(f"timed out waiting for {label}")


def pid_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        stat = Path(f"/proc/{pid}/stat").read_text()
        # Zombie ('Z') is dead/unreaped, not running.
        state = stat.rsplit(")", 1)[1].split()[0]
        return state != "Z"
    except (OSError, IndexError):
        return False


def exercise(binaries: Path, root: Path):
    sock = root / "gate.sock"
    shim = root / "shims"
    shim.mkdir()
    (shim / "cargo").symlink_to(binaries / "quel-pool-bridge")

    tool = root / "cargo"
    tool.write_text(
        """#!/usr/bin/python3
import os, pathlib, subprocess, sys, time
root = pathlib.Path(os.environ['FIXTURE_ROOT'])
mode = os.environ['MODE']

def spawn_detached(tag, use_setsid):
    code = f'''
import os, pathlib, time
pathlib.Path({str(root)!r}, {tag!r}).write_text(str(os.getpid()))
for _ in range(3000):
    if pathlib.Path({str(root)!r}, 'finish').exists():
        break
    time.sleep(.01)
'''
    if use_setsid:
        subprocess.Popen([sys.executable, '-c', code], start_new_session=True,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        subprocess.Popen([sys.executable, '-c', code], preexec_fn=lambda: os.setpgid(0, 0),
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

if mode == 'hold-detached':
    (root / 'leader.pid').write_text(str(os.getpid()))
    spawn_detached('detached-setsid.pid', True)
    spawn_detached('detached-setpgid.pid', False)
    time.sleep(30)
elif mode == 'exit-with-detached':
    spawn_detached('stray-setsid.pid', True)
    for _ in range(200):
        if (root / 'stray-setsid.pid').exists() and (root / 'stray-setsid.pid').stat().st_size:
            break
        time.sleep(0.01)
    print('exiting-with-stray')
elif mode == 'output':
    sys.stdout.buffer.write(bytes(range(256)) * 8192)
    sys.stderr.buffer.write(b'end')
    sys.exit(17)
else:
    with open(root / 'runs', 'a') as f:
        print(mode, file=f)
    print(f'ok:{mode}')
"""
    )
    tool.chmod(0o700)

    env = dict(
        HOME=str(root),
        PATH=f"{shim}:{root}:/usr/bin:/bin",
        QUEL_BUILD_GATE_SOCK=str(sock),
        QUEL_BUILD_SHIM_DIR=str(shim),
        FIXTURE_ROOT=str(root),
    )

    def req(mode: str):
        return sp.Popen(
            ["cargo", "build"],
            env=dict(env, MODE=mode),
            cwd=root,
            stdout=sp.PIPE,
            stderr=sp.PIPE,
        )

    def sock_connectable():
        import socket
        if not sock.exists():
            return False
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            s.connect(str(sock))
            return True
        except OSError:
            return False
        finally:
            s.close()

    def start_daemon():
        gate = binaries / "build14_gate"
        if not gate.exists():
            gate = binaries / "examples/build14_gate"
        p = sp.Popen([gate, sock], env=env)
        await_ready(sock_connectable, label="daemon socket connectable")
        return p

    def check_disabled():
        denied = req("must-not-run")
        _, err = denied.communicate(timeout=3)
        assert denied.returncode == 125 and b"previous cleanup unverified" in err, err

    def retire_verified_fixture():
        # Only after accounting for every known fixture process with the daemon stopped.
        markers = list((root / "gate.sock.pending").iterdir())
        assert len(markers) == 1
        markers[0].unlink()

    # Start an unrelated sibling process that must NEVER be affected by shim cleanup.
    canary = sp.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
    results = {}
    daemon = start_daemon()
    try:
        # 1. Active cancel + queued cancel + detached setsid/setpgid owned descendants
        for f in ("leader.pid", "detached-setsid.pid", "detached-setpgid.pid"):
            (root / f).unlink(missing_ok=True)
        lead = req("hold-detached")
        await_ready(
            lambda: all((root / f).exists() and (root / f).stat().st_size > 0
                        for f in ("leader.pid", "detached-setsid.pid", "detached-setpgid.pid")),
            label="leader and detached descendants",
        )
        lead_pid = int((root / "leader.pid").read_text())
        setsid_pid = int((root / "detached-setsid.pid").read_text())
        setpgid_pid = int((root / "detached-setpgid.pid").read_text())

        queued = req("should-not-run")
        time.sleep(0.1)
        assert queued.poll() is None, "queued job should wait behind leader"
        queued.terminate()
        queued.wait(timeout=3)
        assert not (root / "runs").exists(), "cancelled queued job must not execute"

        t0 = time.monotonic()
        lead.terminate()
        lead_rc = lead.wait(timeout=5)
        await_ready(
            lambda: not pid_alive(lead_pid) and not pid_alive(setsid_pid) and not pid_alive(setpgid_pid),
            timeout_s=3.0,
            label="active cancel cleanup of detached descendants",
        )
        assert lead_rc == 125, f"expected 125 on active cancel, got {lead_rc}"
        assert canary.poll() is None and pid_alive(canary.pid), "unrelated canary process was impacted!"

        rec = req("after-active-cancel")
        out, err = rec.communicate(timeout=5)
        assert rec.returncode == 0 and out.strip() == b"ok:after-active-cancel", (rec.returncode, out, err)
        results["active_and_queued_cancel"] = {
            "pass": True,
            "leader_rc": lead_rc,
            "queued_rc": queued.returncode,
            "detached_setsid_killed": not pid_alive(setsid_pid),
            "detached_setpgid_killed": not pid_alive(setpgid_pid),
            "canary_untouched": pid_alive(canary.pid),
            "recovery_ms": round((time.monotonic() - t0) * 1000, 2),
        }

        # 2. Abrupt supervisor loss (SIGKILL to daemon) with detached descendants + restart
        for f in ("leader.pid", "detached-setsid.pid", "detached-setpgid.pid"):
            (root / f).unlink(missing_ok=True)
        live = req("hold-detached")
        await_ready(
            lambda: all((root / f).exists() and (root / f).stat().st_size > 0
                        for f in ("leader.pid", "detached-setsid.pid", "detached-setpgid.pid")),
            label="abrupt supervisor loss fixture",
        )
        lead_pid2 = int((root / "leader.pid").read_text())
        setsid_pid2 = int((root / "detached-setsid.pid").read_text())
        setpgid_pid2 = int((root / "detached-setpgid.pid").read_text())

        t0 = time.monotonic()
        os.kill(daemon.pid, signal.SIGKILL)
        daemon.wait(timeout=3)
        live_rc = live.wait(timeout=5)
        await_ready(
            lambda: not pid_alive(lead_pid2) and not pid_alive(setsid_pid2) and not pid_alive(setpgid_pid2),
            timeout_s=3.0,
            label="abrupt daemon SIGKILL cleanup of detached descendants",
        )
        assert live_rc == 125, f"expected 125 on abrupt daemon SIGKILL, got {live_rc}"
        assert req("while-offline").wait(timeout=3) == 125, "offline daemon must fail closed (125)"
        daemon = start_daemon()
        check_disabled()
        daemon.terminate()
        daemon.wait(timeout=3)
        retire_verified_fixture()
        daemon = start_daemon()
        post_restart = req("after-daemon-sigkill")
        out, err = post_restart.communicate(timeout=5)
        assert post_restart.returncode == 0 and out.strip() == b"ok:after-daemon-sigkill", (post_restart.returncode, out, err)
        assert canary.poll() is None and pid_alive(canary.pid), "unrelated canary process was impacted!"
        results["abrupt_daemon_sigkill_and_restart"] = {
            "pass": True,
            "live_rc": live_rc,
            "detached_setsid_killed": not pid_alive(setsid_pid2),
            "detached_setpgid_killed": not pid_alive(setpgid_pid2),
            "stale_socket_recovered": True,
            "canary_untouched": pid_alive(canary.pid),
            "recovery_ms": round((time.monotonic() - t0) * 1000, 2),
        }

        # 3. Normal exit leaving behind a stray detached descendant -> cleaned before lease release
        (root / "stray-setsid.pid").unlink(missing_ok=True)
        stray = req("exit-with-detached")
        out, err = stray.communicate(timeout=5)
        assert stray.returncode == 0 and b"exiting-with-stray" in out, (stray.returncode, out, err)
        stray_pid = int((root / "stray-setsid.pid").read_text())
        assert not pid_alive(stray_pid), "stray detached descendant survived normal exit!"
        results["stray_detached_cleaned_on_exit"] = {
            "pass": True,
            "stray_killed_before_release": not pid_alive(stray_pid),
        }

        # 4. Neither EOF nor restart accounts for detached orphan processes.
        files = [root / f for f in ("leader.pid", "detached-setsid.pid", "detached-setpgid.pid")]
        for f in files:
            f.unlink(missing_ok=True)
        shim_proc = req("hold-detached")
        await_ready(lambda: all(f.exists() and f.stat().st_size for f in files),
                    label="uncontained direct and detached children")
        direct, sid, group = [int(f.read_text()) for f in files]
        assert os.getsid(sid) == sid and os.getpgid(group) == group
        shim_proc.kill()
        shim_proc.wait(timeout=3)
        await_ready(lambda: not pid_alive(direct), label="direct child death")
        assert pid_alive(sid) and pid_alive(group)
        waiter = req("blocked-by-quarantine")
        time.sleep(.25)
        assert waiter.poll() is None
        waiter.terminate()
        waiter.wait(timeout=3)
        daemon.terminate()
        daemon.wait(timeout=3)
        daemon = start_daemon()
        check_disabled()
        assert pid_alive(sid) and pid_alive(group)
        assert canary.poll() is None
        # Cooperatively retire just the two disposable orphans. Never signal a PID from disk.
        (root / "finish").touch()
        await_ready(lambda: not pid_alive(sid) and not pid_alive(group), label="fixture exit")
        check_disabled()
        daemon.terminate()
        daemon.wait(timeout=3)
        retire_verified_fixture()
        daemon = start_daemon()
        assert req("after-shim-sigkill").wait(timeout=5) == 0
        assert canary.poll() is None
        results["abrupt_shim_sigkill_uncontained_fail_closed"] = {
            "pass": True,
            "detached_survivors_at_restart": 2,
            "automatic_recovery": False,
            "canary_untouched": True,
        }

        # 5. 2 MiB binary output stream + exit 17 + bad launch (125)
        big = req("output")
        out, err = big.communicate(timeout=5)
        assert big.returncode == 17 and out == bytes(range(256)) * 8192 and err == b"end"
        tool.chmod(0o600)
        bad_rc = req("bad-launch").wait(timeout=3)
        tool.chmod(0o700)
        assert bad_rc == 125
        results["binary_stream_and_bad_launch"] = {
            "pass": True,
            "binary_bytes": len(out),
            "exit_code": big.returncode,
            "bad_launch_rc": bad_rc,
        }

        runs = (root / "runs").read_text().splitlines()
        assert runs == ["after-active-cancel", "after-daemon-sigkill", "after-shim-sigkill"], runs
        results["all_passed"] = True
        print(json.dumps(results, indent=2), flush=True)
    finally:
        (root / "finish").touch()
        canary.terminate()
        canary.wait(timeout=3)
        if daemon.poll() is None:
            daemon.terminate()
            daemon.wait(timeout=3)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        exercise(Path(sys.argv[1]).resolve(), Path(d))
