"""Measure a key until its glyph appears in the release TUI demo PTY."""
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import subprocess as sp
import sys
import tempfile
import termios
import time


def measure(binary, home):
    master, slave = pty.openpty()
    termios.tcsetwinsize(slave, (35, 120))
    env = dict(HOME=home, TERM='xterm-256color', PATH='/nonexistent',
               XDG_CONFIG_HOME=home, XDG_STATE_HOME=home)
    def controlling_terminal():
        os.setsid()
        fcntl.ioctl(0,termios.TIOCSCTTY,0)
    ui = sp.Popen([binary,'--demo'],stdin=slave,stdout=slave,stderr=slave,
                  cwd=home, env=env, preexec_fn=controlling_terminal)
    os.close(slave)
    samples = []
    try:
        startup = b''
        while b'\x1b[6n' not in startup:
            if not select.select([master],[],[],2)[0]:
                raise TimeoutError("expected cursor query")
            startup += os.read(master,65536)
        os.write(master,b'\x1b[1;1R')
        time.sleep(.5)
        for key in b'zxkvwybgzxkvwybgzxkvwybg':
            while select.select([master],[],[],0)[0]:
                os.read(master,65536)
            t = time.monotonic()
            os.write(master,bytes([key]))
            while select.select([master],[],[],.5)[0] and time.monotonic()-t<.5:
                if key in os.read(master,65536):
                    samples.append(round((time.monotonic()-t)*1000,3))
                    break
            else:
                samples.append(None)
            time.sleep(.025)
    finally:
        ui.terminate()
        ui.wait(3)
        os.close(master)
    return samples


for run in range(5):
    for i in [0,1][::(-1)**run]:
        with tempfile.TemporaryDirectory() as home:
            print(json.dumps(dict(version='AB'[i],run=run,
                  ms=measure(Path(sys.argv[1+i]).resolve()/'quel',home))),flush=True)
