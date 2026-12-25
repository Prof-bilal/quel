//! In-sandbox Unix-socket → loopback bridge for the shared `opencode serve` daemon pool.
//! Launched by Quel inside Warden as `quel-pool-bridge __opencode_pool_bridge --socket <path>
//! --port <port> -- opencode serve ...`.

#[tokio::main]
async fn main() {
    if let Some(code) = quel_core::maybe_run_pool_bridge().await {
        std::process::exit(code);
    }
    eprintln!(
        "usage: quel-pool-bridge __opencode_pool_bridge --socket <path> --port <port> -- <cmd...>"
    );
    std::process::exit(2);
}
