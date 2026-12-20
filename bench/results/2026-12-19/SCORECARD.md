# Benchmark Scorecard — 2026-12-19

Verdict: **INCOMPLETE: need 3 valid runs per arm**

Valid runs: base=['1'], quel=['1', '2']. Invalid runs: base=[{'run_id': '2', 'tasks_ok': 0, 'tasks_total': 5}, {'run_id': '3', 'reason': 'missing file'}], quel=[{'run_id': '3', 'reason': 'missing file'}].

| Metric | Arm A base median [min–max] | Arm B Quel median [min–max] | Delta (B vs A) | Beyond noise? |
|---|---|---|---|---|
| Peak total agent PSS (MiB) | 1904.09 [1904.09–1904.09] | 1716.36 [1466.13–1966.59] | 187.73 (+9.9%) | no |
| Peak total agent RSS (MiB) | 2786.83 [2786.83–2786.83] | 2676.46 [2358.55–2994.37] | 110.37 (+4.0%) | no |
| Min host MemAvailable (MiB) | 2373.6 [2373.6–2373.6] | 2479.6 [2425.5–2533.7] | 106.0 (+4.5%) | no |
| Memory PSI some stall (ms) | 218.6 [218.6–218.6] | 944.65 [431.9–1457.4] | -726.05 (-332.1%) | no |
| Memory PSI full stall (ms) | 142.4 [142.4–142.4] | 787.6 [424.0–1151.2] | -645.2 (-453.1%) | no |
| Memory PSI some max avg10 | 1.45 [1.45–1.45] | 3.32 [2.74–3.89] | -1.87 (-129.0%) | no |
| IO PSI some stall (ms) | 690.8 [690.8–690.8] | 23422.7 [475.8–46369.6] | -22731.9 (-3290.7%) | no |
| CPU PSI some stall (ms) | 902.4 [902.4–902.4] | 2505.05 [1760.2–3249.9] | -1602.65 (-177.6%) | no |
| Disk sectors read | 821824.0 [821824.0–821824.0] | 2230648.0 [838320.0–3622976.0] | -1408824.0 (-171.4%) | no |
| Disk sectors written | 102880.0 [102880.0–102880.0] | 2712360.0 [214784.0–5209936.0] | -2609480.0 (-2536.4%) | no |
| Time to first output (s/agent) | 7.95 [7.35–10.09] | 46.14 [15.53–94.67] | 38.19 (+480.4%) | YES |
| Time to complete (s/agent) | 21.82 [21.82–21.83] | 57.02 [19.32–94.71] | 35.2 (+161.3%) | no |

Notes: delta > 0 means Arm B is lower for RAM/pressure/disk rows, and slower for time rows.
