"""Print medians, full ranges and aggregate guards from the recorded JSONL."""
import json
from pathlib import Path
from statistics import median


def read(name):
    return [json.loads(line) for line in Path(__file__).with_name(name+'.jsonl').read_text().splitlines()]


rows = read('results')
for case in dict.fromkeys(r['case'] for r in rows):
    for version in 'AB':
        group = [r for r in rows if (r['version'],r['case']) == (version,case)]
        print(case, version, 'correct', sum(r['correct'] for r in group), '/', len(group))
        for key in ('seconds','cpu','pss_kib','write_bytes','artifact_bytes','active'):
            values = [r[key] for r in group]
            print(key, median(values), [min(values),max(values)])
        if case == 'pair-build':
            print('later start ms',median(max(r['start_ms']) for r in group))
            print('tasks/min',median(120/r['seconds'] for r in group if r['correct']))

for version in 'AB':
    group = [r for r in rows if r['version']==version]
    latencies = sorted(t for r in read('pty') if r['version']==version for t in r['ms'])
    print(version, 'PTY ms', [latencies[(len(latencies)*q+99)//100-1] for q in (50,95,99)])
    for key in ('cpu','write_bytes','swap_delta_kib'):
        print('sum',key,sum(r[key] for r in group))
    print('minimum MemAvailable KiB',min(r['available_kib'] for r in group))
    print('peak sampled write bytes',max(r['peak_sample_write_bytes'] for r in group))
    print('scope peak bytes',max(r['scope_bytes'] for r in group))
    print('PSI some us',list(map(sum,zip(*(r['psi_us'] for r in group)))))
