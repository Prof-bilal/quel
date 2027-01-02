#![cfg(target_os = "linux")]

use quel_core::{KeychainSecretStore, SecretBackendKind, SecretStore};
use std::process::Command;

// Run each case in a fresh process because keyring initializes its store once.
#[test]
#[ignore = "requires dbus-run-session, GNOME Keyring, secret-tool and gdbus"]
fn disposable_keyring() {
    for case in ["missing", "denied", "roundtrip"] {
        let home = tempfile::tempdir().unwrap();
        // No service activation, desktop prompt agent or inherited session sockets.
        let deny = if case == "denied" {
            r#"<deny send_destination="org.freedesktop.secrets"/>"#
        } else {
            ""
        };
        let config = home.path().join("bus.conf");
        std::fs::write(
            &config,
            format!(
                r#"<busconfig>
          <type>session</type><listen>unix:path={}/bus</listen>
          <policy context="default">
            <allow user="*"/><allow own="*"/><allow send_destination="*"/>
            <allow receive_sender="*"/>{deny}
          </policy></busconfig>"#,
                home.path().display()
            ),
        )
        .unwrap();
        let status = Command::new("timeout")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home.path())
            .env("XDG_RUNTIME_DIR", home.path())
            .env("QUEL_TEST_CASE", case)
            .args(["30", "dbus-run-session", "--config-file"])
            .arg(config)
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "private_bus_child", "--nocapture"])
            .status()
            .unwrap();
        assert!(status.success(), "{case}");
    }
}

#[tokio::test]
#[ignore = "child of disposable_keyring"]
async fn private_bus_child() {
    let Ok(case) = std::env::var("QUEL_TEST_CASE") else {
        return;
    };
    let home = std::env::var("HOME").unwrap();
    assert!(
        std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .unwrap()
            .starts_with(&format!("unix:path={home}/bus,"))
    );
    let run = |script: &str| {
        assert!(
            Command::new("sh")
                .args(["-ec", script])
                .status()
                .unwrap()
                .success()
        );
    };
    let store = KeychainSecretStore::new();
    assert_eq!(store.backend_kind(), SecretBackendKind::OsKeychain);
    if case != "missing" {
        run("printf disposable | gnome-keyring-daemon --unlock --components=secrets");
    }
    if case == "roundtrip" {
        assert!(store.get("fixture").await.unwrap().is_none());
        store
            .set("fixture", "first".to_owned().into())
            .await
            .unwrap();
        assert_eq!(
            store.get("fixture").await.unwrap().unwrap().as_str(),
            "first"
        );
        store
            .set("fixture", "second".to_owned().into())
            .await
            .unwrap();
        assert_eq!(
            store.get("fixture").await.unwrap().unwrap().as_str(),
            "second"
        );
        store.delete("fixture").await.unwrap();
        assert!(store.get("fixture").await.unwrap().is_none());
        // keyring 3 used the additional target=default attribute.
        run(
            "printf legacy | secret-tool store --label=fixture service dev.quel.secrets username fixture target default",
        );
        assert_eq!(
            store.get("fixture").await.unwrap().unwrap().as_str(),
            "legacy"
        );
        run(
            r#"gdbus call --session --dest org.freedesktop.secrets --object-path /org/freedesktop/secrets --method org.freedesktop.Secret.Service.Lock "['/org/freedesktop/secrets/collection/login']" | grep /collection/login"#,
        );
    }
    assert!(store.get("fixture").await.is_err());
    assert!(
        store
            .set("fixture", "rejected".to_owned().into())
            .await
            .is_err()
    );
    assert!(store.get("fixture").await.is_err());
    assert!(store.delete("fixture").await.is_err());
}
