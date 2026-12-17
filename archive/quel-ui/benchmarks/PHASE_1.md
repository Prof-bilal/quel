# Phase 1 · Hyprland release benchmark

2026-12-13 21:29 PKT

Startup to first UI evaluation took 0.471 seconds.

| View | Median PSS (MiB) | Median RSS (MiB) | CPU (% of one core) |
|---|---:|---:|---:|
| Rail | 33.04 | 76.61 | 0.00 |
| Idle 3 | 36.70 | 81.86 | 5.32 |
| Team chat | 39.03 | 84.20 | 10.64 |
| Agent bar | 39.03 | 84.20 | 0.00 |
| Creator | 40.40 | 85.62 | 10.32 |
| Idle 6 | 40.40 | 85.62 | 6.20 |
| Idle 10 | 40.40 | 85.62 | 0.88 |
| Hidden | 40.40 | 85.62 | 0.00 |

Three-agent idle PSS target (<45 MiB) passed.

Each stage lasted five seconds. Seven samples from /proc/PID/smaps_rollup were taken at 480 ms intervals. CPU uses process user and system ticks. GPU allocations outside the process mappings are excluded.

Largest mappings in the three-agent idle sample

- [heap]  11.94 MiB
- anonymous  7.17 MiB
- quel-ui  6.23 MiB
- libLLVM.so.23.1  5.73 MiB
- libgallium-26.3.1-arch1.3.so  4.09 MiB
- index  0.22 MiB
