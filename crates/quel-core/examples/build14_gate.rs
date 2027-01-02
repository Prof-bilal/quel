//! Local benchmark driver. No provider or agent is launched.
use quel_core::BuildGateDaemon;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let path = std::env::args_os().nth(1).expect("private socket path");
    let listener = BuildGateDaemon::bind_listener(path.as_ref()).await?;
    BuildGateDaemon::new().serve_listener(listener).await
}
