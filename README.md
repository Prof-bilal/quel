# Quel

**A local-first terminal multi-agent studio written in Rust (`ratatui`).**
Built to run 10+ AI coding, research and growth agents on an 8 GB Linux laptop.

<!-- TODO: add a fresh capture at docs/assets/quel-tui-preview.png after the next TUI capture, then embed:
![Quel TUI](docs/assets/quel-tui-preview.png) -->
_Screenshot placeholder: `docs/assets/quel-tui-preview.png` (coming after the next TUI capture)._

## Benchmarks

Measured on 7.2 GiB RAM, Linux x86_64, using `/proc/<pid>/smaps_rollup` PSS across process trees
(source: [bench/BENCHMARK_REPORT.md](bench/BENCHMARK_REPORT.md)). The numbers are for the
`omarchy_botd` proof-of-concept daemon that Quel's runtime design is based on, not for the full TUI.

| Component | PSS (MB) | Processes |
|---|---:|---:|
| Rust daemon, idle (hibernated) | 0.00 | 0 |
| Rust daemon, awake, 10 bot actors | 0.47 | 1 |
| `bwrap` sandbox | 0.40 | 2 |
| `tmux` server (1 PTY) | 1.90 | 2 |
| Python 3 minimal HTTP server | 10.89 | 1 |
| Node.js minimal HTTP server | 47.48 | 1 |
| Chromium headless, 1 blank tab | 261.89 | 13 |

**Reproduce:** scripts are in [bench/](bench/) (`run_bench.py`, `probe_freebuff.sh`, `competitor_bench.py`).
Some contain absolute paths that you must edit for your machine.

## Architecture

| Crate | Role |
|---|---|
| `quel-tui` | `ratatui` UI and the `quel` binary |
| `quel-core` | Bots, orchestrator, runtimes, store, auth |
| `quel-mux` | PTY/process multiplexing and resource governor |
| `quel-rea` | Reverse-engineering / analysis tooling |

**Warden** sandboxes every agent process (fail-closed, allowlist policy). **agent-lean** is the
memory-lean agent-runtime approach that keeps many agents within a small RAM budget.

## Quickstart

```bash
git clone https://github.com/Prof-bilal/quel && cd quel
cargo run -p quel-tui              # real mode
cargo run -p quel-tui -- --demo    # demo mode, no keys needed
```

| Key / command | Action |
|---|---|
| `/create-bot` | Create a bot with the wizard |
| `@botname` | Address a bot |
| `@model` | Choose the model |
| `t` | Toggle thinking / tool details |
| `Esc` | Cancel |

## License

Open-source use is under **AGPL-3.0-only** (see [LICENSE](LICENSE)). Commercial licensing is available
separately for organizations that cannot comply with AGPL-3.0.

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md).
