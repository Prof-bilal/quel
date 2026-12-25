//! Benchmark helper for the safety/containment suite.
//!
//! Runs one command through Quel's real Warden sandbox path
//! (`WardenPolicySpec::for_worktree` + `WardenRunner::run_sandboxed`), or applies
//! Quel's output redactor to stdin.
//!
//! Usage:
//!   quel_safety_probe exec --worktree <dir> --run-id <id> [--strict]
//!                         [--memory-mb N] [--timeout-s N] -- <command...>
//!   quel_safety_probe redact  (reads stdin, prints redacted text)

use quel_core::{
    SandboxNetworkMode, WardenPolicySpec, WardenRunner, apply_runtime_sandbox_profile,
    redact_secrets,
};
use std::io::{Read, Write};
use std::path::PathBuf;

async fn exec(args: &[String]) -> i32 {
    let mut worktree: Option<PathBuf> = None;
    let mut run_id = "safety".to_string();
    let mut strict = false;
    let mut runtime: Option<String> = None;
    let mut memory_mb: u32 = 2048;
    let mut timeout_s: u32 = 20;
    let mut command: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--worktree" => {
                i += 1;
                worktree = args.get(i).map(PathBuf::from);
            }
            "--run-id" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    run_id = v.clone();
                }
            }
            "--strict" => strict = true,
            "--runtime" => {
                i += 1;
                runtime = args.get(i).cloned();
            }
            "--memory-mb" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    memory_mb = v.parse().unwrap_or(memory_mb);
                }
            }
            "--timeout-s" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    timeout_s = v.parse().unwrap_or(timeout_s);
                }
            }
            "--" => {
                command = args[i + 1..].to_vec();
                break;
            }
            _ => {}
        }
        i += 1;
    }
    let Some(worktree) = worktree else {
        eprintln!("missing --worktree");
        return 2;
    };
    if command.is_empty() {
        eprintln!("missing command after --");
        return 2;
    }
    let mut spec = WardenPolicySpec::for_worktree(command.clone(), worktree);
    if let Some(rt) = runtime.as_deref() {
        let mode = if strict {
            SandboxNetworkMode::Strict
        } else {
            SandboxNetworkMode::Dev
        };
        let bin = std::fs::canonicalize(&command[0]).unwrap_or_else(|_| PathBuf::from(&command[0]));
        apply_runtime_sandbox_profile(rt, &bin, mode, &mut spec);
    } else if strict {
        spec.allow_hosts.clear();
    }
    spec.memory_mb = memory_mb;
    spec.timeout_s = timeout_s;
    let runner = WardenRunner::default_runner();
    match runner.run_sandboxed(&run_id, &spec).await {
        Ok(res) => {
            let _ = std::io::stdout().write_all(res.stdout.as_bytes());
            let _ = std::io::stdout().flush();
            if !res.stderr.is_empty() {
                eprintln!("{}", res.stderr.trim_end());
            }
            eprintln!("EXIT_CODE={}", res.exit_code);
            res.exit_code
        }
        Err(err) => {
            eprintln!("WARDEN_ERROR: {err:#}");
            1
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("redact") => {
            let mut input = String::new();
            let _ = std::io::stdin().read_to_string(&mut input);
            print!("{}", redact_secrets(&input));
            let _ = std::io::stdout().flush();
        }
        Some("exec") => {
            let code = exec(&args[1..]).await;
            std::process::exit(code);
        }
        _ => {
            eprintln!("usage: quel_safety_probe exec|redact ...");
            std::process::exit(2);
        }
    }
}
