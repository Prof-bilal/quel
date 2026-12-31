"""Linux release verification. Build quel and example build14_gate with pinned Warden on PATH."""
import os
from pathlib import Path
import shutil
import signal
import socket as network
import subprocess
import tempfile
import time

release = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "release"
warden = shutil.which("warden")
assert warden, "pinned Warden required"


def descendants(pid):
    children = {}
    for file in Path(f"/proc/{pid}/task").glob("*/children"):
        try:
            ids = file.read_text().split()
        except FileNotFoundError:
            continue
        for child in ids:
            try:
                children[child] = Path(f"/proc/{child}/comm").read_text().strip()
                children.update(descendants(child))
            except FileNotFoundError:
                pass
    return children


def wait_for(predicate, seconds=15):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = predicate()
        if result:
            return result
        time.sleep(0.05)
    raise AssertionError("condition timed out")


def check(root, port):
    project = root / "project"
    (project / "src").mkdir(parents=True)
    (project / "Cargo.toml").write_text('[package]\nname="fixture"\nversion="0.1.0"\nedition="2021"\n')
    (project / "src/main.rs").write_text("fn main(){}")
    (project / ".env").write_text("DUMMY_TOKEN=CANARY_PRIVATE")
    # A mount ancestor may exist as a writable sandbox-local directory. Probe an unmounted sibling.
    (root / "denied").mkdir()
    (root / "denied/dummy").write_text("CANARY_PRIVATE")
    build = project / "build.rs"
    build.write_text(f'''fn main() {{
        assert!(std::fs::read("{root}/denied/dummy").is_err());
        assert!(std::fs::write("{root}/denied/escaped", "dummy").is_err());
        assert!(std::fs::read(".env").is_err());
        assert!(std::env::var_os("DUMMY_TOKEN").is_none());
        assert!(std::net::TcpStream::connect("127.0.0.1:{port}").is_err());
        println!("cargo:warning=CANARY_PRIVATE{{}}", "a".repeat(100000));
    }}''')
    env = dict(HOME=str(Path.home()), PATH=str(Path(warden).parent),
               XDG_STATE_HOME=str(root), DUMMY_TOKEN="CANARY_PRIVATE")
    socket = root / "quel/build-gate.sock"
    pending = socket.with_suffix(".sock.pending")
    processes = []

    def start(path=env["PATH"]):
        proc = subprocess.Popen([release / "quel", "preflight", "--cargo-check"],
                                cwd=project, env=dict(env, PATH=path),
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        processes.append(proc)
        return proc

    def finish(proc, expected):
        out = proc.communicate(timeout=75)[0]
        assert len(out) < 512 and b"CANARY_PRIVATE" not in out and bytes(root) not in out
        assert proc.returncode in expected, (proc.returncode, out)
        assert not (root / "denied/escaped").exists() and not (project / "Cargo.lock").exists()
        print(proc.returncode, len(out), out.decode().strip(), flush=True)

    finish(start(), [125])  # No shared gate
    gate = subprocess.Popen([release / "examples/build14_gate", socket], env=env)
    try:
        wait_for(pending.is_dir)
        bad = root / "bin"
        bad.mkdir()
        finish(start(str(bad)), [125])
        fake = bad / "warden"
        fake.write_text(f"#!/bin/sh\n/usr/bin/touch {root}/denied/escaped\nexit 1\n")
        fake.chmod(0o700)
        finish(start(str(bad)), [125])
        finish(start(), [0])
        (project / "src/main.rs").write_text('compile_error!("CANARY_PRIVATE");')
        finish(start(), [101])
        (project / "src/main.rs").write_text("fn main(){}")
        build.write_text('fn main(){std::thread::sleep(std::time::Duration::from_secs(100));}')
        for case in ["cancel", "warden-loss", "timeout"]:
            started = time.monotonic()
            first = start()

            def running():
                assert first.poll() is None, first.communicate()
                tree = descendants(first.pid)
                return tree if "build-script-bu" in tree.values() else None

            owned = wait_for(running)
            assert len(list(pending.iterdir())) == 1
            if case == "cancel":
                queued = start()
                time.sleep(0.6)
                assert queued.poll() is None, queued.communicate()
                assert not descendants(queued.pid), descendants(queued.pid)
                queued.terminate()
                finish(queued, [125])
                assert len(list(pending.iterdir())) == 1
                first.terminate()
                finish(first, [125])
            elif case == "warden-loss":
                pid = next(pid for pid, name in owned.items() if name == "warden")
                fd = os.pidfd_open(int(pid))
                try:
                    assert descendants(first.pid).get(pid) == "warden"
                    signal.pidfd_send_signal(fd, signal.SIGKILL)
                finally:
                    os.close(fd)
                finish(first, [137])
            else:
                finish(first, [1, 124, 125, 137])
                assert 59 <= time.monotonic() - started < 75
            wait_for(lambda: not list(pending.iterdir()))
            assert not any(Path(f"/proc/{pid}").exists() for pid in owned)
            print(case, "cleaned", len(owned), "processes in",
                  round(time.monotonic() - started, 2), "s", flush=True)
        build.write_text("fn main(){}")
        finish(start(), [0])
    finally:
        for proc in processes:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)
        gate.terminate()
        gate.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, network.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        check(Path(directory), listener.getsockname()[1])
