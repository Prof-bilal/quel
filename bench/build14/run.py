"""Linux local builds. Pass directories containing build14_gate and quel-pool-bridge."""
import json, os, resource, shutil, subprocess as sp, sys, tempfile, time
from pathlib import Path

clock = time.monotonic


def host():
    mem = {s.split(':')[0]: int(s.split()[1]) for s in
           Path('/proc/meminfo').read_text().splitlines()}
    return (mem['MemAvailable'], mem['SwapFree'],
            [int(Path('/proc/pressure', k).read_text().splitlines()[0].split('total=')[1])
             for k in ('memory', 'io', 'cpu')])


def sample(pid, seen, writes):
    if pid in seen:
        return 0
    seen.add(pid)
    p = Path('/proc', pid)
    try:
        total = int((p/'smaps_rollup').read_text().split('\nPss:')[1].split()[0])
        writes[pid] = int((p/'io').read_text().split('\nwrite_bytes:')[1].split()[0])
        for f in p.glob('task/*/children'):
            for child in f.read_text().split():
                total += sample(child, seen, writes)
        return total
    except (OSError, IndexError):
        return 0


def usage():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime, r.ru_oublock * 512


def trial(version, binaries, run, root):
    sock = root/'gate'
    shim = root/'shims'
    shim.mkdir()
    tools = root/'tools'
    tools.mkdir()
    for name in ['cargo', 'npm']:
        (shim/name).symlink_to(binaries/'quel-pool-bridge')
        wrapper = tools/name
        wrapper.write_text('#!/bin/sh\ndate +%s%N > "$START"\nexec "' +
                           shutil.which(name) + '" "$@"\n')
        wrapper.chmod(0o700)
    env = dict(PATH=f"{shim}:{tools}:{os.environ['PATH']}", HOME=str(root),
               QUEL_BUILD_GATE_SOCK=str(sock), QUEL_BUILD_SHIM_DIR=str(shim),
               NODE_OPTIONS='--max-old-space-size=512', npm_config_offline='true',
               CARGO_NET_OFFLINE='true', RUSTUP_HOME=str(Path.home()/'.rustup'),
               CARGO_HOME=str(root/'cargo-home'), GIT_CONFIG_NOSYSTEM='1')
    dirs = [root/'one', root/'two']
    for d in dirs:
        (d/'src').mkdir(parents=True)
        (d/'Cargo.toml').write_text('[package]\nname="sample"\nversion="0.1.0"\nedition="2021"\n[workspace]\n')
        (d/'src/main.rs').write_text('fn main(){println!("42");}')
        (d/'package.json').write_text('{"scripts":{"build":"node build.cjs"}}')
        (d/'build.cjs').write_text('const fs=require("fs");fs.writeFileSync("out.js",'
                                   'require("module").stripTypeScriptTypes(fs.readFileSync("in.ts","utf8")))')
        (d/'in.ts').write_text('const answer:number=42;console.log(answer)')
        for args in [['init','-q'], ['add','.'], ['-c','user.name=fixture',
                     '-c','user.email=test@example.invalid','commit','-qm','fixture']]:
            sp.run(['git',*args],cwd=d,env=env,check=True)
    daemon = sp.Popen([binaries/'build14_gate',sock],env=env)
    try:
        for _ in range(200):
            if sock.exists():
                break
            time.sleep(.01)
        assert sock.exists()

        def measure(label, command, count=1):
            before = host()
            if before[0] < 1200000:
                raise RuntimeError("memory guard")
            cpu, disk = usage()
            start = clock()
            jobs = []
            for i,d in enumerate(dirs[:count]):
                stamp = root/f'start{i}'
                stamp.unlink(missing_ok=True)
                out = root/f'log{i}'
                with out.open('wb') as f:
                    t = time.time_ns()
                    p = sp.Popen(command.split(),cwd=d,env=dict(env,START=str(stamp)),
                                 stdout=f,stderr=sp.STDOUT)
                jobs.append((p,t,stamp,out))
            low, peak, active = before[0], 0, 0
            cgroup = Path('/sys/fs/cgroup'+Path('/proc/self/cgroup').read_text().strip().split('::')[-1])/'memory.current'
            cg_peak = None
            previous = {}
            burst = 0
            while any(j[0].poll() is None for j in jobs):
                seen = set()
                current = {}
                peak = max(peak,sum(sample(str(p.pid),seen,current) for p,*_ in jobs))
                burst = max(burst,sum(max(0,v-previous.get(k,0)) for k,v in current.items()))
                previous = current
                if cgroup.exists():
                    cg_peak = max(cg_peak or 0,int(cgroup.read_text()))
                active = max(active,sum(stamp.exists() and p.poll() is None
                                        for p,_,stamp,_ in jobs))
                low = min(low,host()[0])
                if clock()-start > 30:
                    for proc, *_ in jobs:
                        if proc.poll() is None:
                            proc.terminate()
                        proc.wait(5)
                    print(json.dumps(dict(version=version,run=run,case=label,abort='timeout')),flush=True)
                    raise TimeoutError(label)
                time.sleep(.01)
            elapsed = clock()-start
            after = host()
            cost, writes = usage()
            logs = [j[3].read_text() for j in jobs]
            waits = [(int(s.read_text())-t)/1e6 if s.exists() else None for _,t,s,_ in jobs]
            codes = [p.returncode for p,*_ in jobs]
            valid = all(c == 101 and "missing" in logs[0] if label=='invalid' else c == 0 for c in codes)
            if valid and 'build' in label:
                for d in dirs[:count]:
                    cmd = ['node','out.js'] if label.startswith('js') else ['target/release/sample']
                    valid &= sp.check_output(cmd,cwd=d,env=env).strip()==b'42'
            print(json.dumps(dict(version=version,run=run,case=label,seconds=round(elapsed,4),
                  cpu=round(cost-cpu,4),write_bytes=writes-disk,pss_kib=peak,available_kib=low,
                  swap_delta_kib=before[1]-after[1],psi_us=[x-y for x,y in zip(after[2],before[2])],
                  scope_bytes=cg_peak,peak_sample_write_bytes=burst,active=active,start_ms=waits,exit=codes,correct=valid,
                  fresh=['Fresh sample' in log for log in logs],
                  artifact_bytes=sum(f.stat().st_blocks*512 for d in dirs for f in
                                     (d/'target').rglob('*') if f.is_file())+
                                 sum((d/'out.js').stat().st_size for d in dirs if (d/'out.js').exists()))),
                  flush=True)

        for mode in ['cold','warm']:
            measure('rust-build-'+mode,'cargo build --release --offline -j1 -v')
            measure('js-build-'+mode,'npm run build')
        for d in dirs:
            if (d/'target').exists():
                (d/'target').rename(d/'previous')
        measure('pair-build','cargo build --release --offline -j1',2)
        source = dirs[0]/'src/main.rs'
        source.write_text('fn main(){}')
        for mode in ['cold','warm','repeat','invalid']:
            if mode=='invalid':
                source.write_text('fn main(){missing();}')
            measure(mode,'cargo check --offline -j1 -v')
    finally:
        daemon.terminate()
        daemon.wait()


if __name__ == '__main__':
    variants = list(enumerate(map(lambda p: Path(p).resolve(),sys.argv[1:])))
    for n in range(2 if len(variants)==1 else 5):
        for i,b in variants[::(-1)**n]:
            with tempfile.TemporaryDirectory(dir=Path('target').resolve()) as tmp:
                trial('AB'[i],b,n,Path(tmp))
