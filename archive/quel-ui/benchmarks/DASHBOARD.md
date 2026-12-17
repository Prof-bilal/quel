# Quel desktop memory benchmark

Measured: 2026-12-13 22:02 PKT

- Process: `/home/abullah/Documents/agent-lean/quel/ui/target/release/quel-ui` (PID 72390)
- Running the rebuilt installed checkout; attached directly, no second instance launched
- Seven-second warm-up, then 20 samples at 500 ms intervals
- Median PSS: 36.10 MiB
- Median RSS: 81.53 MiB
- 70 MiB PSS ceiling: met (33.90 MiB below)
- Under-45 MiB PSS stretch goal: met

Measurements come from `/proc/PID/smaps_rollup`; PSS is the budget metric. RSS includes shared mapped pages and can exceed PSS.
