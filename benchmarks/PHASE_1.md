# Phase 1 · Hyprland release benchmark

2026-12-12 23:41 PKT

Startup to first UI evaluation took 0.043 seconds.

![Quel desktop frontend benchmark: PSS and CPU by UI state](phase-1-frontend-benchmark.png)

| View | Median PSS (MiB) | Median RSS (MiB) | CPU (% of one core) |
|---|---:|---:|---:|
| Rail | 38.43 | 75.64 | 0.00 |
| Idle 3 | 42.55 | 80.86 | 2.37 |
| Team chat | 44.26 | 82.57 | 4.74 |
| Agent bar | 44.41 | 82.71 | 0.30 |
| Creator | 44.44 | 82.78 | 4.15 |
| Idle 6 | 44.44 | 82.78 | 0.00 |
| Idle 10 | 44.44 | 82.78 | 0.30 |
| Hidden | 44.44 | 82.78 | 0.00 |

Three-agent idle PSS target (<45 MiB) passed.

Each stage lasted five seconds. Seven samples from /proc/PID/smaps_rollup were taken at 480 ms intervals. CPU uses process user and system ticks. GPU allocations outside the process mappings are excluded.

Largest mappings in the three-agent idle sample

- [heap]  12.00 MiB
- libLLVM.so.23.1  10.80 MiB
- anonymous  6.91 MiB
- libgallium-26.3.1-arch1.3.so  5.54 MiB
- quel-ui  5.44 MiB
- index  0.25 MiB
