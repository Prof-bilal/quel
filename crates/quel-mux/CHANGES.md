# quel-mux Changes

This crate is structured to host the slimmed Apache-2.0 session/PTY/IPC & `OSC 7501` layer derived from `herdrdev/herdr`.

## 0.1.0 (Mock Foundation)
- Added `Osc7501State` emitter (`\x1b]7501;...\x07`) for Ghostty/WezTerm/Kitty terminal status integration.
- Added `PtySessionSnapshot` and `PoolTier` primitives for Hot/Warm/Cold PTY worker panes.
- Stripped standalone desktop/mobile GUI apps and telemetry.
