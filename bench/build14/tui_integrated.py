"""Integrated release TUI input-to-frame latency under an active gated build.

Usage: python3 bench/build14/tui_integrated.py <bins_dir>

Launches the REAL release `quel` binary (not --demo) in a PTY with isolated XDG/HOME
and zero AI provider calls. Waits for `quel`'s own BuildGateDaemon socket & shims,
runs a real medium offline Rust build through that socket while measuring TUI
input-to-frame latency, host pressure, and build progress, and verifies cancellation
and continued responsiveness.
"""
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import shutil
import subprocess as sp
import sys
import tempfile
import termios
import time

from ab_rep import RUST_CARGO_TOML, RUST_LIB_RS, RUST_MAIN_RS, generate_seed_lock, host_stats


def await_ready(predicate, timeout_s=10.0, label="ready"):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.02)
    raise TimeoutError(f"timed out waiting for {label}")


def percentile(sorted_vals, pct):
    if not sorted_vals:
        return None
    idx = (len(sorted_vals) * pct + 99) // 100 - 1
    return sorted_vals[max(0, min(idx, len(sorted_vals) - 1))]


def run_integrated(binaries: Path, root: Path):
    home = root / "home"
    state = root / "state"
    config = root / "config"
    data = root / "data"
    proj = root / "proj"
    for d in (home, state, config, data, proj / "src"):
        d.mkdir(parents=True, exist_ok=True)

    cargo_home = os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))
    rustup_home = os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup"))
    seed_env = dict(
        os.environ,
        CARGO_NET_OFFLINE="true",
        CARGO_HOME=cargo_home,
        RUSTUP_HOME=rustup_home,
    )
    lock_src = generate_seed_lock(root / "seed", seed_env)
    (proj / "Cargo.toml").write_text(RUST_CARGO_TOML)
    shutil.copy2(lock_src, proj / "Cargo.lock")
    (proj / "src/lib.rs").write_text(RUST_LIB_RS)
    (proj / "src/main.rs").write_text(RUST_MAIN_RS)

    # Copy release binaries into a private bin dir so `quel` finds sibling `quel-pool-bridge`.
    bin_dir = root / "bin"
    bin_dir.mkdir()
    for name in ("quel", "quel-pool-bridge"):
        shutil.copy2(binaries / name, bin_dir / name)

    master, slave = pty.openpty()
    termios.tcsetwinsize(slave, (35, 120))
    tui_env = dict(
        HOME=str(home),
        TERM="xterm-256color",
        PATH=f"{bin_dir}:{os.environ['PATH']}",
        XDG_CONFIG_HOME=str(config),
        XDG_STATE_HOME=str(state),
        XDG_DATA_HOME=str(data),
    )

    def controlling_terminal():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    ui = sp.Popen(
        [bin_dir / "quel"],
        stdin=slave,
        stdout=slave,
        stderr=slave,
        cwd=proj,
        env=tui_env,
        preexec_fn=controlling_terminal,
    )
    os.close(slave)

    sock = state / "quel" / "build-gate.sock"
    shims = state / "quel" / "shims"
    try:
        # Answer terminal cursor-position query if emitted during startup.
        startup_deadline = time.monotonic() + 5.0
        buf = b""
        while time.monotonic() < startup_deadline:
            if select.select([master], [], [], 0.05)[0]:
                chunk = os.read(master, 65536)
                buf += chunk
                if b"\x1b[6n" in buf:
                    os.write(master, b"\x1b[1;1R")
                    buf = b""
            if sock.exists() and (shims / "cargo").exists():
                break
        await_ready(lambda: sock.exists() and (shims / "cargo").exists(), timeout_s=5.0, label="TUI build-gate socket and shims")
        time.sleep(0.3)
        # Dismiss first-run welcome by quick-creating local @builder record (zero provider calls) so composer echoes keys.
        os.write(master, b"1")
        time.sleep(0.3)
        while select.select([master], [], [], 0)[0]:
            os.read(master, 65536)

        build_env = dict(
            PATH=f"{shims}:{os.environ['PATH']}",
            HOME=str(home),
            QUEL_BUILD_GATE_SOCK=str(sock),
            QUEL_BUILD_SHIM_DIR=str(shims),
            CARGO_NET_OFFLINE="true",
            CARGO_HOME=cargo_home,
            RUSTUP_HOME=rustup_home,
        )

        # Phase 1: Measure input-to-frame latency WHILE a real gated medium Rust release build runs.
        build_log = root / "build.log"
        before_host = host_stats()
        t_build_start = time.monotonic()
        with build_log.open("wb") as f:
            build = sp.Popen(
                ["cargo", "build", "--release", "--offline", "--locked", "-j1"],
                cwd=proj,
                env=build_env,
                stdout=f,
                stderr=sp.STDOUT,
            )

        samples = []
        misses = 0
        # Avoid 'q' or control keys that could trigger quit/modal shortcuts.
        keys = b"zxkvwybg"
        k_idx = 0
        min_avail = before_host[0]
        while build.poll() is None:
            while select.select([master], [], [], 0)[0]:
                os.read(master, 65536)
            key = keys[k_idx % len(keys)]
            k_idx += 1
            t0 = time.monotonic()
            os.write(master, bytes([key]))
            matched = False
            while select.select([master], [], [], 0.5)[0] and time.monotonic() - t0 < 0.5:
                chunk = os.read(master, 65536)
                if key in chunk:
                    samples.append(round((time.monotonic() - t0) * 1000, 3))
                    matched = True
                    break
            if not matched:
                misses += 1
            if k_idx % 16 == 0:
                os.write(master, b"\x15")  # Ctrl-U to keep composer input short
            cur = host_stats()[0]
            if cur is not None:
                min_avail = cur if min_avail is None else min(min_avail, cur)
            time.sleep(0.025)
        build_elapsed_s = round(time.monotonic() - t_build_start, 3)
        after_host = host_stats()
        assert build.returncode == 0, f"integrated build failed: {build.returncode}\n{build_log.read_text()}"
        assert sp.check_output(["target/release/repbench"], cwd=proj, env=build_env).strip() == b"42"

        # Phase 2: Active cancellation while TUI is live + follow-up build + responsiveness check
        shutil.rmtree(proj / "target")
        # Wait briefly if host PSI memory/io full is transiently elevated right after Phase 1.
        for _ in range(30):
            try:
                m_full = float(Path("/proc/pressure/memory").read_text().splitlines()[1].split("avg10=")[1].split()[0])
                io_full = float(Path("/proc/pressure/io").read_text().splitlines()[1].split("avg10=")[1].split()[0])
                if m_full < 1.8 and io_full < 9.0:
                    break
            except (OSError, IndexError, ValueError):
                break
            time.sleep(0.5)
        with (root / "cancel.log").open("wb") as f:
            cancel_build = sp.Popen(
                ["cargo", "build", "--release", "--offline", "--locked", "-j1"],
                cwd=proj,
                env=build_env,
                stdout=f,
                stderr=sp.STDOUT,
            )
        time.sleep(0.5)
        assert cancel_build.poll() is None, (
            f"build exited before cancellation (rc={cancel_build.returncode}): "
            f"{(root / 'cancel.log').read_text(errors='replace')}"
        )
        cancel_build.terminate()
        cancel_rc = cancel_build.wait(timeout=5)
        assert cancel_rc == 125, f"expected 125 on cancelled build, got {cancel_rc}"

        # Probe TUI responsiveness after cancellation
        post_cancel_samples = []
        for key in b"zxkvwybg":
            while select.select([master], [], [], 0)[0]:
                os.read(master, 65536)
            t0 = time.monotonic()
            os.write(master, bytes([key]))
            while select.select([master], [], [], 0.5)[0] and time.monotonic() - t0 < 0.5:
                if key in os.read(master, 65536):
                    post_cancel_samples.append(round((time.monotonic() - t0) * 1000, 3))
                    break
            time.sleep(0.02)

        # Follow-up build must immediately acquire the slot and succeed.
        followup = sp.run(
            ["cargo", "check", "--offline", "--locked", "-j1"],
            cwd=proj,
            env=build_env,
            capture_output=True,
            timeout=60,
        )
        assert followup.returncode == 0, followup.stderr.decode(errors="replace")
        assert ui.poll() is None, "TUI exited unexpectedly"
        assert len(samples) >= 20, f"expected >=20 integrated TUI samples, got {len(samples)}"
        assert len(post_cancel_samples) == 8, f"expected 8 post-cancel samples, got {len(post_cancel_samples)}"

        s_sorted = sorted(samples)
        psi_delta = [
            (a - b) if (a is not None and b is not None) else None
            for a, b in zip(after_host[2], before_host[2])
        ]
        result = {
            "pass": True,
            "tui_alive": ui.poll() is None,
            "build_elapsed_s": build_elapsed_s,
            "build_exit": build.returncode,
            "sample_count": len(samples),
            "missed_samples": misses,
            "p50_ms": percentile(s_sorted, 50),
            "p95_ms": percentile(s_sorted, 95),
            "p99_ms": percentile(s_sorted, 99),
            "max_ms": s_sorted[-1] if s_sorted else None,
            "min_mem_available_kib": min_avail,
            "psi_delta_us": psi_delta,
            "cancel_exit": cancel_rc,
            "post_cancel_samples_ms": post_cancel_samples,
            "followup_check_exit": followup.returncode,
        }
        print(json.dumps(result, indent=2), flush=True)
    finally:
        if ui.poll() is None:
            ui.terminate()
            try:
                ui.wait(timeout=3)
            except sp.TimeoutExpired:
                ui.kill()
                ui.wait(timeout=3)
        os.close(master)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        run_integrated(Path(sys.argv[1]).resolve(), Path(d))
