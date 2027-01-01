#![cfg(target_os = "linux")]
use quel_core::{
    CliSandbox, SandboxNetworkMode, WardenPolicySpec, WardenRunner, build_launch_command,
};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

#[tokio::test]
#[ignore = "requires pinned Linux Warden and user namespaces"]
async fn runtime_scope() {
    if std::env::var_os("QUEL_FIXTURE_CHILD").is_none() {
        let root = tempfile::tempdir_in("/tmp").unwrap();
        let binary = std::env::var("QUEL_FIXTURE_WARDEN").expect("set QUEL_FIXTURE_WARDEN");
        assert_eq!(
            format!("{:x}", Sha256::digest(fs::read(&binary).unwrap())),
            "5d8a74766581584cfdc67ad5fabb4166136a6db4f5493f4e3e6951565d10837e"
        );
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--nocapture"])
                .env_clear()
                .env("PATH", "/usr/bin")
                .env("HOME", root.path().join("home"))
                .env("QUEL_FIXTURE_CHILD", root.path())
                .env("QUEL_FIXTURE_WARDEN", binary)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let root = std::path::PathBuf::from(std::env::var_os("QUEL_FIXTURE_CHILD").unwrap());
    let ws = root.join("project");
    for dir in [
        "project",
        "home/.config/quel",
        "home/.fixture",
        "home/.claude",
        "other",
        "sibling",
    ] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::write(
        root.join("home/.config/quel/agents.toml"),
        r#"[[agent]]
id = "fixture"
name = "Fixture"
binary = "fixture"
args = ["{{prompt}}"]
config_dirs = ["~/.fixture"]
"#,
    )
    .unwrap();
    fs::write(ws.join("input"), "ok").unwrap();
    let runner = WardenRunner::new(
        std::env::var("QUEL_FIXTURE_WARDEN").unwrap(),
        root.join("policies"),
    );
    runner.preflight().await.unwrap();
    for rt in ["fixture", "claude"] {
        let config = root.join(format!("home/.{rt}/.credentials.json"));
        fs::write(&config, "synthetic").unwrap();
        for mode in [SandboxNetworkMode::Strict, SandboxNetworkMode::Dev] {
            for builder in [false, true] {
                let mut policy = WardenPolicySpec::for_worktree(vec![], ws.clone());
                if !builder {
                    policy.write_paths.clear();
                    policy.run_shell = false;
                }
                let sb = CliSandbox::new(ws.clone(), policy).with_network_mode(mode);
                let script = r#"
test "$(cat input)" = ok || exit 11
test "$(cat "$1")" = synthetic || exit 12
echo ok >"$XDG_STATE_HOME/state" || exit 13
(echo x >../parent) 2>/dev/null || :
for p in "$1" ../other/x ../sibling/x; do
  if (echo x >"$p") 2>/dev/null; then echo "wrote $p" >&2; exit 14; fi
done
if (echo x >output) 2>/dev/null; then echo writable; else echo readonly; fi
"#;
                let args = [
                    "-c".into(),
                    script.into(),
                    "probe".into(),
                    config.display().to_string(),
                ];
                let (mut cmd, path) = build_launch_command(
                    rt,
                    Path::new("/usr/bin/sh"),
                    &args,
                    &sb,
                    Some(&runner),
                    "scope",
                )
                .unwrap();
                let yaml = fs::read_to_string(path.unwrap()).unwrap();
                let grants = yaml
                    .split_once("  write:\n")
                    .unwrap()
                    .1
                    .split("\nnetwork:")
                    .next()
                    .unwrap();
                assert!(!grants.contains("home/"));
                assert_eq!(grants.contains(&ws.display().to_string()), builder);
                let state = cmd
                    .as_std()
                    .get_envs()
                    .find(|(k, _)| *k == "XDG_STATE_HOME")
                    .unwrap()
                    .1
                    .map(std::path::PathBuf::from)
                    .unwrap();
                assert!(grants.contains(&state.display().to_string()));
                let out = cmd.output().await.unwrap();
                assert!(
                    out.status.success(),
                    "{rt} {mode:?} {builder} {:?} {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr)
                );
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    if builder { "writable" } else { "readonly" }
                );
                assert_eq!(fs::read_to_string(&config).unwrap(), "synthetic");
                assert_eq!(ws.join("output").exists(), builder);
                if builder {
                    fs::remove_file(ws.join("output")).unwrap();
                }
                // Warden can materialize private ancestor directories. Check actual host effects.
                for name in ["parent", "other/x", "sibling/x"] {
                    assert!(!root.join(name).exists());
                }
                assert!(state.join("state").exists());
                drop(cmd);
                assert!(!state.exists());
                println!("{rt} {mode:?} builder={builder} passed");
            }
        }
    }
}
