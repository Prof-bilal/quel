# Benchmark run notes

- Date: 2026-12-21
- Commit: `f0c6b6f` (dirty=True)
- Supplement: 2026-12-22 opencode quota-reset reruns, commit `3ba8720` (dirty=True); After the free opencode quota reset (2026-12-22 00:00 UTC), rerun conditions with fewer than 3 valid runs (new run IDs 4-5; old quota-invalid rows kept and excluded from medians). The quota ran out again before the final OC-G attempt, so OC-G remains at 2 valid runs.
- Machine: AMD Ryzen 5 7430U with Radeon Graphics / 12 vCPU / 7.2 GiB RAM / Linux 7.2.15-4-omarchy / Omarchy
- Models: `{'opencode': 'opencode/deepseek-v4.1-flash-free', 'devin': 'swe-2-flash-medium'}`
- Timeout: 120 s per agent; runs/condition: 3; cooldown: 20 s
- Task retries: 2 (backoff 5.0 s); whole-run attempts: up to 3
- Tools: {"quel_commit": "f0c6b6f8bc24e33fba3bf436612f4a7b9e3211f6", "quel_release_path": "/home/abullah/Documents/agent-lean/quel/target/release/quel", "opencode": {"path": "/home/abullah/.local/bin/opencode", "exists": true, "mode": "-rwxr-xr-x", "size": 270481584, "mtime": "2026-12-19T10:10:01"}, "opencode_path": "/home/abullah/.local/bin/opencode", "opencode_version": "opencode v2.6.4", "devin": {"path": "/home/abullah/.local/bin/devin", "exists": true, "mode": "-rwxr-xr-x", "size": 263453800, "mtime": "2026-12-20T08:17:24"}, "devin_path": "/home/abullah/.local/bin/devin", "devin_version": "devin 3000.17.27 (42de450d5a72)", "devin_auth_ok": true, "devin_auth_status": "Logged in (via Devin).", "devin_doctor_ok": true, "warden": {"path": "/home/abullah/.local/bin/warden", "exists": true, "mode": "-rwxr-xr-x", "size": 10514592, "mtime": "2026-12-20T17:48:53"}, "warden_path": "/home/abullah/.local/bin/warden", "warden_version": "warden version v0.2.0-beta.12-25-g651257d", "warden_mtime": "2026-12-20T17:48:53", "warden_doctor_ready": true, "WARDEN_AUDIT_TRACE": null, "WARDEN_TRACE": null, "cgroup": {"v2": true, "fs_type": "cgroup2fs", "controllers": ["cpuset", "cpu", "io", "memory", "hugetlb", "pids", "rdma", "misc", "dmem"], "memory_controller": true, "pids_controller": true, "proc_self_cgroup": "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-freebuff-4971.scope", "leaf_cgroup": "/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/app.slice/app-freebuff-4971.scope", "memory_max_supported": true, "pids_max_supported": true, "memory_reclaim_present": true, "memory_reclaim_writable": true}, "zram_present": false}

## Runs and retries

| Runtime | Condition | Run | Valid | Tasks | Attempts | Task retries | Failure classes | Notes |
|---|---|---|---|---|---:|---:|---|---|
| devin | DV-A | 1 | True | 1/1 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.7ms; zram_delta=0.0MiB |
| devin | DV-A | 2 | True | 1/1 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.4ms; zram_delta=0.0MiB |
| devin | DV-A | 3 | True | 1/1 | 1 | 0 | - | run=3; valid; smooth; max_lag=0.1ms; zram_delta=0.0MiB |
| devin | DV-B | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=2.4ms; zram_delta=0.0MiB |
| devin | DV-B | 2 | True | 5/5 | 1 | 0 | - | run=2; valid; smooth; max_lag=4.8ms; zram_delta=0.0MiB |
| devin | DV-B | 3 | True | 5/5 | 1 | 0 | - | run=3; valid; smooth; max_lag=4.7ms; zram_delta=0.0MiB |
| devin | DV-C | 1 | True | 1/1 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.5ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-C | 2 | True | 1/1 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.5ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-C | 3 | True | 1/1 | 1 | 0 | - | run=3; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-D | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.7ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-D | 2 | True | 5/5 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.6ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-D | 3 | True | 5/5 | 1 | 0 | - | run=3; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| devin | DV-E | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.6ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=64.37; idle_pss_before=321.71MiB; idle_pss_after=298.46MiB; idle_pss_delta=-23.25MiB; zram_delta=0.0MiB |
| devin | DV-E | 2 | True | 5/5 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.7ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; idle_pss_before=351.56MiB; idle_pss_after=326.93MiB; idle_pss_delta=-24.63MiB; zram_delta=0.0MiB |
| devin | DV-E | 3 | True | 5/5 | 1 | 0 | - | run=3; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; idle_pss_before=342.88MiB; idle_pss_after=311.88MiB; idle_pss_delta=-31.0MiB; zram_delta=0.0MiB |
| opencode | OC-A | 1 | True | 1/1 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.5ms; zram_delta=0.0MiB |
| opencode | OC-A | 2 | True | 1/1 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.1ms; zram_delta=0.0MiB |
| opencode | OC-A | 3 | False | 0/1 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1]; smooth; max_lag=0.8ms; zram_delta=0.0MiB |
| opencode | OC-A | 4 | True | 1/1 | 1 | 0 | - | run=4; valid; smooth; max_lag=0.1ms; zram_delta=0.0MiB |
| opencode | OC-B | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=1.6ms; zram_delta=0.0MiB |
| opencode | OC-B | 2 | True | 5/5 | 1 | 0 | - | run=2; valid; smooth; max_lag=15.9ms; zram_delta=0.0MiB |
| opencode | OC-B | 3 | False | 0/5 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1]; smooth; max_lag=2.7ms; zram_delta=0.0MiB |
| opencode | OC-B | 4 | True | 5/5 | 1 | 0 | - | run=4; valid; smooth; max_lag=6.0ms; zram_delta=0.0MiB |
| opencode | OC-C | 1 | True | 10/10 | 1 | 0 | - | run=1; valid; smooth; max_lag=10.2ms; zram_delta=0.0MiB |
| opencode | OC-C | 2 | False | 0/10 | 1 | 0 | provider_quota | run=2; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1,6:exit=1,7:exit=1,8:exit=1,9:exit=1,10:exit=1]; smooth; max_lag=24.4ms; zram_delta=0.0MiB |
| opencode | OC-C | 3 | False | 0/10 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1,6:exit=1,7:exit=1,8:exit=1,9:exit=1,10:exit=1]; smooth; max_lag=77.7ms; zram_delta=0.0MiB |
| opencode | OC-C | 4 | True | 10/10 | 1 | 0 | - | run=4; valid; smooth; max_lag=29.4ms; zram_delta=0.0MiB |
| opencode | OC-C | 5 | True | 10/10 | 1 | 0 | - | run=5; valid; smooth; max_lag=14.7ms; zram_delta=0.0MiB |
| opencode | OC-D | 1 | True | 1/1 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.5ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-D | 2 | True | 1/1 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-D | 3 | False | 0/1 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1]; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-D | 4 | True | 1/1 | 1 | 0 | - | run=4; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-E | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.5ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-E | 2 | True | 5/5 | 1 | 0 | - | run=2; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-E | 3 | False | 0/5 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1]; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-E | 4 | True | 5/5 | 1 | 0 | - | run=4; valid; smooth; max_lag=2.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-F | 1 | True | 10/10 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-F | 2 | False | 0/10 | 1 | 0 | provider_quota | run=2; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1,6:exit=1,7:exit=1,8:exit=1,9:exit=1,10:exit=1]; smooth; max_lag=0.4ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-F | 3 | False | 0/10 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1,6:exit=1,7:exit=1,8:exit=1,9:exit=1,10:exit=1]; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-F | 4 | True | 10/10 | 1 | 0 | - | run=4; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-F | 5 | True | 10/10 | 1 | 0 | - | run=5; valid; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; zram_delta=0.0MiB |
| opencode | OC-G | 1 | True | 5/5 | 1 | 0 | - | run=1; valid; smooth; max_lag=0.5ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=64.36; idle_pss_before=515.0MiB; idle_pss_after=492.74MiB; idle_pss_delta=-22.26MiB; zram_delta=0.0MiB |
| opencode | OC-G | 2 | False | 0/5 | 1 | 0 | provider_quota | run=2; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1]; smooth; max_lag=0.6ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; idle_pss_before=494.12MiB; idle_pss_after=478.92MiB; idle_pss_delta=-15.2MiB; zram_delta=0.0MiB |
| opencode | OC-G | 3 | False | 0/5 | 1 | 0 | provider_quota | run=3; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1]; smooth; max_lag=0.7ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; idle_pss_before=502.71MiB; idle_pss_after=444.66MiB; idle_pss_delta=-58.05MiB; zram_delta=0.0MiB |
| opencode | OC-G | 4 | True | 5/5 | 1 | 0 | - | run=4; valid; smooth; max_lag=0.7ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=63.62; idle_pss_before=555.38MiB; idle_pss_after=0.0MiB; idle_pss_delta=-555.38MiB; zram_delta=0.0MiB |
| opencode | OC-G | 5 | False | 0/5 | 1 | 0 | provider_quota | run=5; INVALID (quota); failures=provider_quota; failed_agents=[1:exit=1,2:exit=1,3:exit=1,4:exit=1,5:exit=1]; smooth; max_lag=0.1ms; daemons_spawned=1; daemons_live_at_end=1; reclaim_calls=1; reclaim_freed_mib=0.00; idle_pss_before=550.37MiB; idle_pss_after=519.03MiB; idle_pss_delta=-31.34MiB; zram_delta=0.0MiB |

## Condition summary

- `DV-A` (devin, base): 3/3 valid runs
- `DV-B` (devin, base): 3/3 valid runs
- `DV-C` (devin, quel+warden (pooled acp)): 3/3 valid runs
- `DV-D` (devin, quel+warden (pooled acp)): 3/3 valid runs
- `DV-E` (devin, quel+warden (pooled acp, idle reclaim)): 3/3 valid runs
- `OC-A` (opencode, base): 3/4 valid runs
- `OC-B` (opencode, base): 3/4 valid runs
- `OC-C` (opencode, base): 3/5 valid runs
- `OC-D` (opencode, quel+warden (pooled serve)): 3/4 valid runs
- `OC-E` (opencode, quel+warden (pooled serve)): 3/4 valid runs
- `OC-F` (opencode, quel+warden (pooled serve)): 3/5 valid runs
- `OC-G` (opencode, quel+warden (pooled serve, idle reclaim)): 2/5 valid runs
