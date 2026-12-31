"""Strict Warden smoke test with only disposable worktree paths and /usr/bin/make."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess as sp
import sys
import tempfile
import time


def wait_for(test):
    for _ in range(500):
        if test():
            return
        time.sleep(.01)
    raise TimeoutError('smoke test timed out')


def check(binaries, root):
    sock = root/'gate'
    shims = root/'shims'
    shims.mkdir()
    shutil.copy2(binaries/'quel-pool-bridge', shims/'make')
    (root/'Makefile').write_text('all:\n\t@echo built > result\n')
    daemon = sp.Popen([binaries/'build14_gate',sock])
    try:
        wait_for(sock.exists)
        with socket.socket(socket.AF_UNIX) as lease:
            lease.connect(str(sock))
            lease.sendall(b'quel-build-v2\n')
            decision = json.loads(lease.makefile('rb').readline())
            assert decision['status'] == 'run', decision
            cmd = ['target/release/examples/quel_safety_probe','exec','--strict','--worktree',
                   str(root),'--run-id','build14-'+str(os.getpid()),'--timeout-s','10','--',
                   '/usr/bin/sh','-c',
                   'export QUEL_BUILD_GATE_SOCK="$PWD/gate" QUEL_BUILD_SHIM_DIR="$PWD/shims" '
                   'PATH="$PWD/shims:/usr/bin"; echo ready > ready; exec make']
            proc = sp.Popen(cmd)
            wait_for(lambda: (root/'ready').exists() or proc.poll() is not None)
            time.sleep(.25)
            assert proc.poll() is None and not (root/'result').exists()
            lease.sendall(b'\x01')
            assert proc.wait(timeout=15) == 0
            assert (root/'result').read_text() == 'built\n'
            print('Strict Warden build waited for the occupied slot and completed.')
    finally:
        daemon.terminate()
        daemon.wait(3)


with tempfile.TemporaryDirectory() as worktree:
    check(Path(sys.argv[1]).resolve(), Path(worktree))
