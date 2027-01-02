//! Benchmark helper: run one or more `opencode` agents through Quel's real launch path
//! (`dispatch_cli_turn` -> Warden sandbox + protective env + nice/ionice + shared
//! Warden-sandboxed `opencode serve` daemon pool).
//!
//! Usage:
//!   quel_bench_agent --worktree <dir> --model <provider/model> --prompt <text>
//!                    [--runtime opencode] [--timeout 300] [--agents 1] [--linger-s 0]
//!
//! With `--agents N`, all N agents run concurrently in the same process and worktree, so they
//! share ONE sandboxed `opencode serve` daemon (the pool key is workspace + policy).
//! Text deltas are written to stdout as they arrive. Diagnostics go to stderr.

use quel_core::{
    AdmissionRequest, TurnEvent, WardenPolicySpec, dispatch_cli_turn, global_agent_scheduler,
};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

async fn run_agent(
    idx: usize,
    runtime: String,
    model: String,
    prompt: String,
    worktree: PathBuf,
    timeout_s: u64,
) -> (usize, bool, Option<String>) {
    let cancel = CancellationToken::new();
    let req = AdmissionRequest::new(
        format!("bench-{idx}"),
        format!("bench-thread-{idx}"),
        format!("@bench-{idx}"),
        runtime.clone(),
    );
    let q_start = std::time::Instant::now();
    let _permit = match global_agent_scheduler()
        .acquire_or_queue(req, &cancel, move |ticket| {
            eprintln!(
                "QUEUE_TICKET[{idx}] pos={} reason={}",
                ticket.position,
                ticket.reason.short_label()
            );
        })
        .await
    {
        Ok(p) => p,
        Err(err) => {
            eprintln!("AGENT_ERROR[{idx}]: admission failed: {err}");
            eprintln!("QUEL_AGENT_RESULT index={idx} ok=0 first_output_ms=-1 duration_ms=0");
            return (idx, false, Some(err.to_string()));
        }
    };
    let queue_wait_ms = q_start.elapsed().as_millis();
    eprintln!("QUEUE_WAIT_MS[{idx}]={queue_wait_ms}");

    let policy = WardenPolicySpec::for_worktree(Vec::new(), worktree.clone());
    let (tx, mut rx) = mpsc::channel::<TurnEvent>(512);
    let task = tokio::spawn(async move {
        dispatch_cli_turn(&runtime, &model, "", "", &prompt, worktree, policy, tx).await
    });

    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_s);
    let start = std::time::Instant::now();
    let mut got_finished = false;
    let mut first_output_ms: Option<u128> = None;
    let mut error: Option<String> = None;

    loop {
        tokio::select! {
            ev = rx.recv() => {
                match ev {
                    Some(TurnEvent::Delta(text)) => {
                        if first_output_ms.is_none() {
                            first_output_ms = Some(start.elapsed().as_millis());
                        }
                        let mut out = std::io::stdout().lock();
                        let _ = out.write_all(text.as_bytes());
                        let _ = out.flush();
                    }
                    Some(TurnEvent::Finished { .. }) => {
                        let mut out = std::io::stdout().lock();
                        let _ = out.write_all(b"\n");
                        let _ = out.flush();
                        got_finished = true;
                        break;
                    }
                    Some(TurnEvent::Error(err)) => {
                        eprintln!("AGENT_ERROR[{idx}]: {err}");
                    }
                    Some(TurnEvent::Cancelled { .. }) => {
                        error = Some("CANCELLED".into());
                        break;
                    }
                    Some(TurnEvent::Spawned { pid }) => {
                        eprintln!("SPAWNED_PID[{idx}]={pid}");
                    }
                    Some(TurnEvent::WardenEgressBlocked { host }) => {
                        eprintln!("EGRESS_BLOCKED[{idx}]={host}");
                    }
                    Some(_) => {}
                    None => break,
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                error = Some(format!("TIMEOUT after {timeout_s}s"));
                break;
            }
        }
    }

    if error.is_none() && !got_finished {
        match task.await {
            Ok(Ok(_)) => {}
            Ok(Err(err)) => error = Some(format!("{err:#}")),
            Err(err) => error = Some(format!("TASK_ERROR: {err}")),
        }
    } else if error.is_some() {
        task.abort();
    } else {
        let _ = task.await;
    }
    if let Some(ref e) = error {
        eprintln!("AGENT_ERROR[{idx}]: {e}");
    }
    let dur_ms = start.elapsed().as_millis();
    let ok = error.is_none() && got_finished;
    eprintln!(
        "QUEL_AGENT_RESULT index={idx} ok={} first_output_ms={} duration_ms={}",
        if ok { 1 } else { 0 },
        first_output_ms.map(|v| v as i64).unwrap_or(-1),
        dur_ms
    );
    (idx, ok, error)
}

#[tokio::main]
async fn main() {
    // Hidden mode: in-sandbox Unix-socket bridge for the shared `opencode serve` daemon pool.
    if let Some(code) = quel_core::maybe_run_pool_bridge().await {
        std::process::exit(code);
    }
    let args: Vec<String> = std::env::args().collect();
    let Some(worktree) = arg(&args, "--worktree") else {
        eprintln!("missing --worktree");
        std::process::exit(2);
    };
    let Some(model) = arg(&args, "--model") else {
        eprintln!("missing --model");
        std::process::exit(2);
    };
    let Some(prompt) = arg(&args, "--prompt") else {
        eprintln!("missing --prompt");
        std::process::exit(2);
    };
    let runtime = arg(&args, "--runtime").unwrap_or_else(|| "opencode".into());
    let timeout_s: u64 = arg(&args, "--timeout")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let agent_count: usize = arg(&args, "--agents")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let linger_s: u64 = arg(&args, "--linger-s")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let resume_after_linger = args.iter().any(|a| a == "--resume-after-linger");

    let worktree = PathBuf::from(worktree);
    let model = Arc::new(model);
    let prompt = Arc::new(prompt);
    let runtime = Arc::new(runtime);

    let mut handles = Vec::new();
    for idx in 1..=agent_count {
        let runtime = runtime.clone();
        let model = model.clone();
        let prompt = prompt.clone();
        let wt = worktree.clone();
        handles.push(tokio::spawn(async move {
            run_agent(
                idx,
                runtime.as_ref().clone(),
                model.as_ref().clone(),
                prompt.as_ref().clone(),
                wt,
                timeout_s,
            )
            .await
        }));
    }

    let mut all_ok = true;
    for h in handles {
        match h.await {
            Ok((_, ok, _)) => all_ok &= ok,
            Err(e) => {
                all_ok = false;
                eprintln!("TASK_ERROR: {e}");
            }
        }
    }

    // Optional linger so the idle-reclaim reaper (30s) and warm parking (45s) can run before shutdown.
    if linger_s > 0 {
        let daemon_pids = quel_core::global_workspace_pool().pids();
        let before_acc = quel_mux::process_trees_accounting(&daemon_pids);
        for &pid in &daemon_pids {
            let cg = std::fs::read_to_string(format!("/proc/{pid}/cgroup"))
                .unwrap_or_default()
                .trim()
                .to_string();
            eprintln!("DAEMON_CGROUP pid={pid} cgroup={cg}");
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        eprintln!(
            "POOL_LINGER_START ts={now:.3} before_pss_mib={:.2} source={:?}",
            before_acc.total_mem_mib, before_acc.source
        );
        tokio::time::sleep(Duration::from_secs(linger_s)).await;
        let after_acc = quel_mux::process_trees_accounting(&daemon_pids);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        eprintln!(
            "POOL_LINGER_END ts={now:.3} after_pss_mib={:.2} source={:?}",
            after_acc.total_mem_mib, after_acc.source
        );

        if resume_after_linger {
            let t_res = std::time::Instant::now();
            let (_, res_ok, res_err) = run_agent(
                agent_count + 1,
                runtime.as_ref().clone(),
                model.as_ref().clone(),
                prompt.as_ref().clone(),
                worktree.clone(),
                timeout_s,
            )
            .await;
            let resume_ms = t_res.elapsed().as_millis();
            eprintln!(
                "POOL_RESUME ok={} resume_turn_ms={} err={:?}",
                if res_ok { 1 } else { 0 },
                resume_ms,
                res_err
            );
            all_ok &= res_ok;
        }
    }
    let stats = quel_core::global_workspace_pool().reclaim_stats();
    for (pid, freed_bytes, active) in stats {
        eprintln!(
            "POOL_RECLAIM pid={pid} freed_bytes={freed_bytes} freed_mib={:.2} active_turns={active}",
            freed_bytes as f64 / (1024.0 * 1024.0)
        );
    }
    eprintln!(
        "POOL_STATS daemons={} spawn_count={}",
        quel_core::global_workspace_pool().active_daemon_count(),
        quel_core::global_workspace_pool().spawn_count()
    );
    quel_core::global_workspace_pool().shutdown_all().await;

    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    if !all_ok {
        std::process::exit(1);
    }
}
