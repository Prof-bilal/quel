//! Lightweight single-threaded helper binary for in-sandbox bridges:
//! 1. `__opencode_pool_bridge`: Unix-socket -> loopback proxy for shared `opencode serve` daemons.
//! 2. `__build_gate_shim` (or invoked via tool symlink `cargo`/`tsc`/`npm`/etc.): global build-gate
//!    and build-coalescing `$PATH` shim.
//!
//! Uses `flavor = "current_thread"` (O5) to save 12+ OS threads and 2-4 MiB of stacks per daemon.

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Some(code) = quel_core::maybe_run_mcp_bridge().await {
        std::process::exit(code);
    }
    if let Some(code) = quel_core::maybe_run_pool_bridge().await {
        std::process::exit(code);
    }
    if let Some(code) = quel_core::maybe_run_build_gate_shim().await {
        std::process::exit(code);
    }
    eprintln!(
        "usage: quel-pool-bridge __opencode_pool_bridge --socket <path> --port <port> -- <cmd...>"
    );
    std::process::exit(2);
}
