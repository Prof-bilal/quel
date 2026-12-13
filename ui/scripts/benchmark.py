"""Run in an active Wayland session after quitting any other Quel instance."""
from pathlib import Path
import os, time, subprocess, sys, statistics
root=Path(__file__).resolve().parents[1]
start=time.monotonic()
proc=subprocess.Popen([root/'target/release/quel-ui','--benchmark'],stdout=subprocess.PIPE,text=True)
base=Path('/proc')/str(proc.pid)
hz=os.sysconf('SC_CLK_TCK')
def cpu():
    fields=(base/'stat').read_text().split()
    return (int(fields[13])+int(fields[14]))/hz
def memory():
    stats={l.split(':')[0]:int(l.split()[1])/1024 for l in (base/'smaps_rollup').read_text().splitlines()[1:]}
    return stats['Pss'],stats['Rss']
lines=['# Phase 1 · Hyprland release benchmark','',time.strftime('%Y-%m-%d %H:%M %Z'),'']
try:
    for stage in proc.stdout:
        stage=stage.strip()
        if stage=='Rail':
            lines.extend([f'Startup to first UI evaluation took {time.monotonic()-start:.3f} seconds.','',
            '| View | Median PSS (MiB) | Median RSS (MiB) | CPU (% of one core) |','|---|---:|---:|---:|'])
        time.sleep(0.65)
        if stage in ('Agent bar','Creator') and '--capture' in sys.argv:
            subprocess.run(['grim','-g','90,37 350x696','/tmp/quel-'+stage.split()[0]+'.png'],check=True)
        samples=[]
        begin=time.monotonic()
        before=cpu()
        for _ in range(7):
            time.sleep(0.48)
            samples.append(memory())
        percent=100*(cpu()-before)/(time.monotonic()-begin)
        pss,rss=map(statistics.median,zip(*samples))
        lines.append(f'| {stage} | {pss:.2f} | {rss:.2f} | {percent:.2f} |')
        print(lines[-1],flush=True)
        if stage=='Idle 3':
            maps={}
            for l in (base/'smaps').read_text().splitlines():
                if '-' in l.split()[0]:name=l.split()[-1] if len(l.split())>5 else 'anonymous'
                if l.startswith('Pss:'):maps[name]=maps.get(name,0)+int(l.split()[1])
            top=sorted(maps.items(),key=lambda x:-x[1])[:6]
            passed=pss<45
    if proc.wait(timeout=8) or len(lines)<14:
        raise SystemExit('Benchmark incomplete. Quit Quel before running the benchmark.')
finally:
    if proc.poll() is None:proc.terminate()
lines.extend(['',f'Three-agent idle PSS target (<45 MiB) {"passed" if passed else "missed"}.',
'','Each stage lasted five seconds. Seven samples from /proc/PID/smaps_rollup were taken at 480 ms intervals. CPU uses process user and system ticks. GPU allocations outside the process mappings are excluded.',
'','Largest mappings in the three-agent idle sample',''])
lines.extend(f'- {Path(name).name}  {kb/1024:.2f} MiB' for name,kb in top)
(root/'benchmarks/PHASE_1.md').write_text('\n'.join(lines)+'\n')
