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
                .env("QUEL_DAEMON_BIN", root.path().join("probe"))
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
output_mode = "acp"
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
    pooled_scope(&root, &ws, &runner).await;
}

async fn pooled_scope(root: &Path, ws: &Path, runner: &WardenRunner) {
    use quel_core::{
        PermissionMode, PoolDispatchOutcome, WorkspaceDaemonPool,
        runtime::pool::dispatch_acp_pooled_with_permission,
    };
    use std::os::unix::fs::PermissionsExt;
    let probe = root.join("probe");
    fs::write(&probe,r#"#!/usr/bin/python3
import json,sys,os,pathlib
P=pathlib.Path
def send(o):
    print(json.dumps(o),flush=True)
def write(p):
    try:
        p.write_text("test")
        return True
    except OSError:
        return False
for line in sys.stdin:
    m=json.loads(line)
    if 'id' not in m: continue
    method=m.get('method')
    result={}
    if method=='initialize':
        result={'protocolVersion':1,'agentCapabilities':{}}
    if method=='session/new':
        result={'sessionId':'ses_fixture'}
    if method=='session/prompt':
        assert P("input").read_text()=="ok"
        assert write(P(os.environ["XDG_STATE_HOME"])/"state")
        assert not write(P("../other/x")) and not write(P("../sibling/x"))
        assert not write(P.home()/".fixture/.credentials.json")
        assert not write(P.home()/".gemini/.credentials.json")
        text="write" if write(P("output")) else "read"
        for kind in ["execute","build","write"]:
            send({"jsonrpc":"2.0","id":"permission","method":"session/request_permission","params":{"toolCall":{"kind":kind},"options":[{"kind":"allow_once","optionId":"yes"}]}})
            answer=json.loads(next(sys.stdin))["result"]["outcome"]["outcome"]
            assert answer==("selected" if text=="write" else "cancelled")
        send({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_fixture","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":text}}}})
        result={"stopReason":"end_turn"}
    send({"jsonrpc":"2.0","id":m["id"],"result":result})
"#).unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
    fs::create_dir(root.join("home/.gemini")).unwrap();
    fs::write(root.join("home/.gemini/.credentials.json"), "synthetic").unwrap();
    for rt in ["fixture", "gemini"] {
        for network in [SandboxNetworkMode::Strict, SandboxNetworkMode::Dev] {
            let pool = WorkspaceDaemonPool::new();
            let sb = CliSandbox::new(
                ws.to_owned(),
                WardenPolicySpec::for_worktree(vec![], ws.to_owned()),
            )
            .with_network_mode(network);
            for (turn, mode) in [
                PermissionMode::FullAccess,
                PermissionMode::Plan,
                PermissionMode::Plan,
                PermissionMode::Plan,
            ]
            .into_iter()
            .enumerate()
            {
                if turn == 3 {
                    assert_eq!(pool.spawn_count(), 2);
                    let config = root.join(format!("home/.{rt}/.credentials.json"));
                    fs::remove_file(&config).unwrap();
                    fs::write(&config, "synthetic").unwrap();
                }
                let (tx, _rx) = tokio::sync::mpsc::channel(64);
                let result = dispatch_acp_pooled_with_permission(
                    &pool,
                    runner,
                    rt,
                    "default",
                    "low",
                    "",
                    "probe",
                    &sb,
                    mode,
                    None,
                    tx,
                    tokio_util::sync::CancellationToken::new(),
                )
                .await
                .unwrap();
                let text = match result {
                    PoolDispatchOutcome::Done(t) => t,
                    PoolDispatchOutcome::Unavailable(reason) => panic!("{reason}"),
                };
                let write = mode == PermissionMode::FullAccess;
                assert_eq!(text, if write { "write" } else { "read" });
                assert_eq!(ws.join("output").exists(), write);
                if write {
                    fs::remove_file(ws.join("output")).unwrap();
                }
            }
            assert_eq!(pool.spawn_count(), 3);
            pool.shutdown_all().await;
            assert_eq!(pool.active_daemon_count(), 0);
            assert_eq!(
                fs::read_to_string(root.join(format!("home/.{rt}/.credentials.json"))).unwrap(),
                "synthetic"
            );
            println!("{rt} {network:?} pooled downgrade and reuse passed");
        }
    }
}
