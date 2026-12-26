use quel_core::daemon_client::{call_daemon, daemon_list_threads, daemon_status};
use quel_daemon::{DaemonConfig, run_daemon};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

#[tokio::test]
async fn daemon_socket_permissions_threads_approvals_and_lazy_studio() {
    let tmp = std::env::temp_dir().join(format!("quel-daemon-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let sock = tmp.join("daemon.sock");
    let db = tmp.join("quel.db");

    let shutdown = Arc::new(Notify::new());
    let cfg = DaemonConfig {
        socket_path: sock.clone(),
        db_path: Some(db.clone()),
        enable_pin_http: false,
    };
    let sd = shutdown.clone();
    let task = tokio::spawn(async move { run_daemon(cfg, sd).await });

    // Wait briefly for socket bind.
    for _ in 0..40 {
        if sock.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(sock.exists(), "daemon socket was not created");

    let mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "daemon socket must be mode 0600");

    let st = tokio::task::spawn_blocking({
        let s = sock.clone();
        move || daemon_status(&s)
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(st["api_version"], "1");
    assert_eq!(st["mode"], "daemon");
    assert_eq!(st["quel_studio"]["spawned"], false);
    assert_eq!(st["quel_studio"]["lazy"], true);
    assert_eq!(st["pin_http"]["enabled"], false);

    // Create thread via client 1, read from client 2 (simultaneous shared store).
    let created = tokio::task::spawn_blocking({
        let s = sock.clone();
        move || {
            call_daemon(
                &s,
                "threads.create",
                json!({
                    "project_path": "/tmp/demo-project",
                    "default_bot_handle": "@lead",
                    "title": "Shared thread smoke"
                }),
            )
        }
    })
    .await
    .unwrap()
    .unwrap();
    let tid = created["thread"]["id"].as_str().unwrap().to_string();

    let list_a = tokio::task::spawn_blocking({
        let s = sock.clone();
        move || daemon_list_threads(&s, "/tmp/demo-project")
    })
    .await
    .unwrap()
    .unwrap();
    let list_b = tokio::task::spawn_blocking({
        let s = sock.clone();
        move || daemon_list_threads(&s, "/tmp/demo-project")
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(list_a.len(), 1);
    assert_eq!(list_b.len(), 1);
    assert_eq!(list_a[0].id, tid);
    assert_eq!(list_b[0].id, tid);

    // Fail-closed approval check.
    let bad = tokio::task::spawn_blocking({
        let s = sock.clone();
        move || {
            call_daemon(
                &s,
                "security.approvals.decide",
                json!({ "approval_id": "APR-1", "status": "maybe" }),
            )
        }
    })
    .await
    .unwrap();
    assert!(bad.is_err(), "invalid approval decision must fail closed");

    shutdown.notify_waiters();
    let _ = tokio::time::timeout(Duration::from_secs(2), task).await;
    let _ = std::fs::remove_dir_all(&tmp);
}
