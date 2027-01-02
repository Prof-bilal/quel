"""Exercise the release bridge with local disposable executables."""
import json
import os
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile
import time


def await_ready(predicate):
    for _ in range(300):
        if predicate():
            return
        time.sleep(.01)
    raise TimeoutError('fixture failed to become ready')


def await_listening(proc, sock):
    def ready():
        if proc.poll() is not None:
            raise RuntimeError(f'build gate exited early with {proc.returncode}')
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as probe:
                probe.settimeout(0.2)
                probe.connect(str(sock))
                return True
        except OSError:
            return False

    await_ready(ready)


def exercise(binaries, root, version):
    sock = root/'gate'
    shim = root/'shims'
    shim.mkdir()
    (shim/'cargo').symlink_to(binaries/'quel-pool-bridge')
    tool = root/'cargo'
    tool.write_text("""#!/usr/bin/python3
import os, sys, time, pathlib
p = pathlib.Path
mode = os.environ['MODE']
if mode == 'hold':
    p('leader').write_text(str(os.getpid()))
    time.sleep(2)
elif mode == 'output':
    sys.stdout.buffer.write(bytes(range(256))*8192)
    sys.stderr.buffer.write(b'end')
    sys.exit(17)
else:
    with open('runs','a') as f:
        print(mode, file=f)
    print(mode, p('lock').read_text(), p('config').read_text())
""")
    tool.chmod(0o700)
    env = dict(HOME=str(root), PATH=f'{shim}:{root}:/usr/bin', QUEL_BUILD_GATE_SOCK=str(sock),
               QUEL_BUILD_SHIM_DIR=str(shim))
    for name in ['lock', 'config']:
        (root/name).write_text('one')

    def request(mode):
        return sp.Popen(['cargo','check'],env=dict(env, MODE=mode),cwd=root,
                        stdout=sp.PIPE,stderr=sp.PIPE)

    def start():
        proc = sp.Popen([binaries/'build14_gate',sock],env=env)
        await_listening(proc, sock)
        return proc

    daemon = start()
    try:
        lead = request('hold')
        await_ready(lambda: (root/'leader').exists() and (root/'leader').stat().st_size)
        queued = request('cancel')
        time.sleep(.1)
        assert queued.poll() is None
        queued.terminate()
        queued.wait(3)
        assert not (root/'runs').exists()
        start_time = time.monotonic()
        if version == 'B':
            lead.terminate()
        lead.wait(4)
        assert not Path('/proc', (root/'leader').read_text()).exists()
        recovery = request('recovered')
        assert recovery.communicate(timeout=4)[0] == b'recovered one one\n'
        assert (root/'runs').read_text() == 'recovered\n'
        print(json.dumps(dict(version=version, queued_exit=queued.returncode,
                              leader_cancel=version=='B', leader_exit=lead.returncode,
                              recovery_ms=(time.monotonic()-start_time)*1000)),flush=True)
        if version == 'A':
            return
        assert lead.returncode == 125
        for name in ['lock', 'config']:
            (root/name).write_text('two')
            for owner in ['one','two']:
                expected = f"{owner} two {(root/'config').read_text()}\n".encode()
                assert request(owner).communicate(timeout=3)[0] == expected
        big = request('output')
        assert big.communicate(timeout=5) == (bytes(range(256))*8192,b'end')
        assert big.returncode == 17
        tool.chmod(0o600)
        assert request('bad-launch').wait(3) == 125
        tool.chmod(0o700)
        (root/'leader').unlink()
        live = request('hold')
        await_ready((root/'leader').exists)
        daemon.terminate()
        daemon.wait(3)
        assert live.wait(3) == 125
        assert request('offline').wait(3) == 125
        daemon = start()
        denied = request('restart')
        _, message = denied.communicate(timeout=3)
        assert denied.returncode == 125 and b'previous cleanup unverified' in message
        assert (root/'runs').read_text().splitlines() == ['recovered','one','two','one','two']
        print(json.dumps(dict(version=version, binary_bytes=2097152, exit=17,
                              restart_disabled=True, failed_launch=True, disconnect=True)))
    finally:
        daemon.terminate()
        daemon.wait(3)


for i, path in enumerate(sys.argv[1:]):
    with tempfile.TemporaryDirectory() as d:
        exercise(Path(path).resolve(), Path(d), 'AB'[i])
