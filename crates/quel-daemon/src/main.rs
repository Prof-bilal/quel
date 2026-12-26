use anyhow::Result;
use quel_daemon::{DaemonConfig, run_daemon};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Notify;

#[tokio::main]
async fn main() -> Result<()> {
    let mut cfg = DaemonConfig::default();
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" if i + 1 < args.len() => {
                cfg.socket_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--db" if i + 1 < args.len() => {
                cfg.db_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--enable-pin-http" => {
                cfg.enable_pin_http = true;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    if std::env::var("QUEL_PIN_HTTP").ok().as_deref() == Some("1") {
        cfg.enable_pin_http = true;
    }

    let shutdown = Arc::new(Notify::new());
    let sd = shutdown.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        sd.notify_waiters();
    });

    run_daemon(cfg, shutdown).await
}
