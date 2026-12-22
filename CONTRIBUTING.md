# Contributing to Quel

Thanks for helping improve Quel. The project is under active development, so small focused changes are easier to review, test, and maintain than large rewrites.

## Local setup

Quel needs a recent Rust stable toolchain and Cargo. On Debian/Ubuntu, install the keyring and D-Bus build dependencies used by CI:

```bash
sudo apt-get update && sudo apt-get install -y libdbus-1-dev pkg-config
```

Then clone and try demo mode:

```bash
git clone https://github.com/Prof-bilal/quel && cd quel
cargo run -p quel-tui -- --demo
cargo run -p quel-tui
```

Live agent turns use a separate [Warden](https://github.com/Prof-bilal/Warden) binary on `PATH`. Check it with `warden doctor`. Quel is fail-closed when Warden is missing or not ready; do not use `--allow-unsandboxed` as a development shortcut for normal work.

## Crate map

| Crate | Role |
|---|---|
| `quel-core` | Domain logic: bots, orchestrator, runtimes, Warden policy, store, auth, Studio, skills, scheduling |
| `quel-mux` | PTY/process multiplexing, ring buffers, worker pool, memory governor |
| `quel-rea` | Reverse-engineering and analysis tooling |
| `quel-tui` | `ratatui` terminal UI and the `quel` binary |

Old design notes are in `docs/archive/`.

## Checks to run before opening a PR

CI runs these commands in `.github/workflows/ci.yml`. Run them locally when your change touches them:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

For one end-to-end verification command (core tests, TUI tests, release builds, and the Warden safety suite), run:

```bash
bash scripts/verify.sh
```

Useful focused checks while developing the TUI:

```bash
cargo run -p quel-tui -- --demo
cargo run -p quel-tui -- --render-check
```

The benchmark reproduction command is documented in [README.md](README.md#benchmarks) and produces [docs/BENCHMARK_REPORT.md](docs/BENCHMARK_REPORT.md).

## Coding rules

Keep these project invariants in mind for every change:

- **Fail closed:** never silently run agent CLIs without Warden unless the user explicitly requested it.
- **Keep file and secret isolation strict:** do not widen mounts, env vars, or host allowlists without a clear need and a test.
- **Local-first:** no required cloud service, no telemetry, and no secret logging.
- **Zero idle CPU:** no busy loops or polling timers. Block on events or use one-shot deadlines.
- **Small memory budget:** prefer bounded buffers, lazy loading, and existing pool/reclaim hooks.
- **Preserve permission boundaries:** Manual mode must never become automatic or full-auto. Read-only roles and Plan mode must stay read-only.
- **Keep docs in sync with code:** commands, flags, defaults, and config paths must match the implementation. Do not document planned features as shipped.
- **Test changed behavior:** add or update focused unit tests for bug fixes, provider payload changes, Warden rules, and UI rendering rules.

## Pull request process

1. Open an issue first for large features or behavior changes.
2. Create a branch from the current main development branch.
3. Keep commits and pull requests focused. Follow the existing commit style, for example:
   ```text
   feat(core,tui): add a focused feature
   fix(warden): block a sandbox escape
   docs: update README and security notes
   ```
4. Include a short **What changed**, **Why**, and **How tested** section in the pull request.
5. Update tests and docs in the same change.
6. For UI changes, include a terminal screenshot or a short recording when possible.

### PR checklist

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo deny check` when dependencies change
- [ ] No secrets, tokens, personal paths, or private data in code, tests, logs, or screenshots
- [ ] README or `docs/` updated when user-facing behavior, commands, or options change

## Reporting bugs and security issues

- Use GitHub issues for normal bugs and feature requests. Include your commit, OS, steps to reproduce, and expected versus actual behavior.
- **Do not open a public issue for a security vulnerability.** Follow [SECURITY.md](SECURITY.md) and use GitHub private vulnerability reporting.

## License and contributions

By submitting a contribution, you agree that it is licensed under **AGPL-3.0-only**, the project license. We may ask contributors to sign a contributor license agreement in the future to support commercial dual-licensing of Quel.
