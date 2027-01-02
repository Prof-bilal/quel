"""Regression checks on real, disposable Git worktrees with offline native Cargo reuse."""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def exercise(root, binaries):
    sock = root/'gate'
    shim = root/'shim'
    shim.mkdir()
    for tool in ('cargo', 'rustc'):
        (shim/tool).symlink_to(binaries/'quel-pool-bridge')
    repo, other = root/'a', root/'b'
    (repo/'src').mkdir(parents=True)
    (repo/'.cargo').mkdir()
    (repo/'Cargo.toml').write_text('[package]\nname="localtest"\nversion="0.1.0"\nedition="2021"\n[workspace]\n')
    (repo/'src/lib.rs').write_text('#[test] fn ok(){assert_eq!(2+2,4);}\n')
    env = dict(PATH=os.environ['PATH'], HOME=str(root), RUSTUP_HOME=str(Path.home()/'.rustup'),
               CARGO_HOME=str(root/'cache'), CARGO_NET_OFFLINE='true', GIT_CONFIG_NOSYSTEM='1',
               QUEL_BUILD_GATE_SOCK=str(sock), QUEL_BUILD_SHIM_DIR=str(shim))
    for cmd in [['cargo','generate-lockfile'], ['git','init','-q'], ['git','add','.'],
                ['git','-c','user.name=fixture','-c','user.email=test@example.invalid','commit','-qm','fixture'],
                ['git','worktree','add','--quiet','--detach',str(other)]]:
        sp.run(cmd,env=env,cwd=repo,check=True)
    env['PATH'] = str(shim)+':'+env['PATH']
    daemon = sp.Popen([binaries/'build14_gate',sock],env=env)
    try:
        for _ in range(200):
            if sock.exists():
                break
            time.sleep(.01)
        assert sock.exists()

        def run(case, cwd=repo, action='check', error=None, **extra):
            p = sp.run(['cargo',action,'--locked','--offline','-v'],env=dict(env,**extra),
                       cwd=cwd,capture_output=True,timeout=15)
            fresh = b'Fresh localtest' in p.stderr
            print(json.dumps(dict(case=case,exit=p.returncode,fresh=fresh)),flush=True)
            if error:
                assert p.returncode == 101 and error in p.stderr
            else:
                assert p.returncode == 0
            return fresh

        assert not run('first')
        assert run('same')
        assert not (other/'target').exists()
        assert not run('worktree',other)
        assert not (repo/'target').samefile(other/'target')
        lock = repo/'Cargo.lock'
        original = lock.read_bytes()
        lock.write_text('[invalid')
        run('lock',error=b'lock')
        lock.write_bytes(original)
        config = repo/'.cargo/config.toml'
        config.write_text('[broken')
        run('config',error=b'config')
        config.unlink()
        run('compiler',error=b'rustc',RUSTC=str(root/'missing-rustc'))
        run('test',action='test')
        (repo/'src/lib.rs').write_text('compile_error!("changed");')
        run('changed',error=b'changed')
        assert run('other-unchanged',other)
    finally:
        daemon.terminate()
        daemon.wait(3)


with tempfile.TemporaryDirectory() as directory:
    exercise(Path(directory),Path(sys.argv[1]).resolve())
