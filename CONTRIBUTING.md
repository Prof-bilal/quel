# Contributing to Quel

## Quickstart

```bash
cargo run -p quel-tui              # run the terminal UI
cargo run -p quel-tui -- --demo    # demo mode with mock data, no keys needed
cargo test --workspace             # run all tests
```

## Crate map

| Crate | Role |
|---|---|
| `quel-core` | Domain logic: bots, orchestrator, runtimes, Warden sandbox integration, store, auth |
| `quel-mux` | Process/PTY multiplexing and resource governor |
| `quel-rea` | Reverse-engineering / analysis tooling |
| `quel-tui` | `ratatui` terminal UI (binary: `quel`) |

The legacy egui GUI lives in `archive/quel-ui/` (not built). Old design notes are in `docs/archive/`.

## PR checklist

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo deny check` (new dependencies must be permissively licensed)
- [ ] **Zero idle CPU**: no busy loops or polling timers; block on events
- [ ] **Local-first**: no required cloud service, no telemetry, secrets never logged

## Contributor License

By submitting a contribution you agree that it is licensed under **AGPL-3.0-only**, the project license.
We may ask contributors to sign a CLA in the future to allow commercial dual-licensing of Quel.
