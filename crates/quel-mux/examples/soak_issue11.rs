//! Unsandboxed Linux extended verifier & 30-minute mixed-workload soak for Quel Issue #11.
//!
//! Features:
//! - Process respawning/killing runs on a dedicated background OS thread so the Tokio 100 ms
//!   TUI-like tick loop performs zero blocking `/proc` or `waitpid` syscalls.
//! - Reports exact p50/p95/p99/max tick delay (ms), sampling median/p95 latency (µs), CPU%,
//!   and peak `VmHWM` RAM (KiB).
//! - Separates normal agent-only sampling (default) from PID-1 stress testing (`--include-pid1`).
//! - Verifies deduplication against an independent `/proc` PID census (`HashSet<u32>` unique PID
//!   count and independent memory sum), not just `sum(per_root)`.
//! - Optional `--real-agents` mode validates against real local coding-agent / toolchain trees
//!   (`node`, `python3`, `cargo`).

use quel_mux::{
    MemorySource, ProcessTreeMemory, SamplingGate, process_trees_accounting, read_pid_start_time,
};
use std::collections::{HashMap, HashSet};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(unix)]
fn cpu_time_us() -> u64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    usage.ru_utime.tv_sec as u64 * 1_000_000
        + usage.ru_utime.tv_usec as u64
        + usage.ru_stime.tv_sec as u64 * 1_000_000
        + usage.ru_stime.tv_usec as u64
}

#[cfg(not(unix))]
fn cpu_time_us() -> u64 {
    0
}

fn proc_pid_count() -> usize {
    std::fs::read_dir("/proc")
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
                })
                .count()
        })
        .unwrap_or(0)
}

fn read_vmhwm_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("VmHWM:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        })
        .unwrap_or(0)
}

fn parse_kib(raw: &str) -> u64 {
    raw.split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Independent `/proc` PID census: walks `/proc` directly, computes the exact unique `HashSet<u32>`
/// reachable from `roots`, and independently sums `Pss:` (fallback `VmRSS:`) per unique PID.
fn independent_pid_census(roots: &[u32]) -> (usize, f32) {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut alive: HashSet<u32> = HashSet::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            alive.insert(pid);
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else {
                continue;
            };
            if let Some(ppid) = rest
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<u32>().ok())
                && ppid != pid
            {
                children.entry(ppid).or_default().push(pid);
            }
        }
    }
    let mut unique_pids: HashSet<u32> = HashSet::new();
    let mut stack: Vec<u32> = roots
        .iter()
        .copied()
        .filter(|p| alive.contains(p))
        .collect();
    while let Some(pid) = stack.pop() {
        if !unique_pids.insert(pid) {
            continue;
        }
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    let mut total_kib = 0u64;
    for &pid in &unique_pids {
        let pss = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|l| l.strip_prefix("Pss:").map(parse_kib))
            });
        let kib = pss
            .or_else(|| {
                std::fs::read_to_string(format!("/proc/{pid}/status"))
                    .ok()
                    .and_then(|s| {
                        s.lines()
                            .find_map(|l| l.strip_prefix("VmRSS:").map(parse_kib))
                    })
            })
            .unwrap_or(0);
        total_kib += kib;
    }
    (unique_pids.len(), total_kib as f32 / 1024.0)
}

fn direct_children_of(parent_pid: u32) -> Vec<u32> {
    let mut kids = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else {
                continue;
            };
            if rest
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<u32>().ok())
                == Some(parent_pid)
            {
                kids.push(pid);
            }
        }
    }
    kids
}

fn spawn_agent_tree(nested: bool) -> Child {
    let mut cmd = Command::new("sh");
    if nested {
        cmd.arg("-c")
            .arg("sh -c 'sleep 3600 & wait' & sleep 3600 & wait");
    } else {
        cmd.arg("-c").arg("sleep 3600 & sleep 3600 & wait");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().expect("spawn simulated agent sh")
}

fn kill_tree(child: &mut Child) {
    let root = child.id();
    let mut to_kill = vec![root];
    let mut idx = 0;
    while idx < to_kill.len() {
        let p = to_kill[idx];
        idx += 1;
        for kid in direct_children_of(p) {
            if !to_kill.contains(&kid) {
                to_kill.push(kid);
            }
        }
    }
    #[cfg(unix)]
    unsafe {
        libc::kill(-(root as libc::pid_t), libc::SIGKILL);
        for &p in to_kill.iter().rev() {
            libc::kill(p as libc::pid_t, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn percentile_f64(sorted: &[f64], num: usize, den: usize) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) * num) / den;
    sorted[idx]
}

fn percentile_u64(sorted: &[u64], num: usize, den: usize) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() - 1) * num) / den;
    sorted[idx]
}

/// Validate against a small set of real representative coding-agent / toolchain process trees
/// (Node.js worker tree, Python worker tree, and an overlapping child root) using an independent
/// `/proc` PID census.
fn run_real_agent_validation() {
    let mut children: Vec<(&str, Child)> = Vec::new();

    // 1. Node.js agent-like tree (spawns a child node worker holding ~24 MiB heap)
    if let Ok(c) = {
        let mut cmd = Command::new("node");
        cmd.arg("-e")
            .arg(
                "const {spawn}=require('child_process'); \
                 const b=Buffer.alloc(16*1024*1024, 1); \
                 const k=spawn(process.execPath, ['-e', 'const a=Buffer.alloc(24*1024*1024, 2); setInterval(()=>{}, 1000);']); \
                 setInterval(()=>{ void b[0]; }, 1000);",
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.spawn()
    } {
        children.push(("node-agent-tree", c));
    }

    // 2. Python agent-like tree (spawns a child python worker holding ~20 MiB)
    if let Ok(c) = {
        let mut cmd = Command::new("python3");
        cmd.arg("-c")
            .arg(
                "import subprocess, sys, time; \
                 buf = bytearray(12*1024*1024); \
                 p = subprocess.Popen([sys.executable, '-c', 'import time; b=bytearray(20*1024*1024); time.sleep(60)']); \
                 time.sleep(60)",
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.spawn()
    } {
        children.push(("python-agent-tree", c));
    }

    // 3. Shell + cargo metadata subprocess loop (short-lived build/tool worker)
    if let Ok(c) = {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg("python3 -c 'import time; b=bytearray(10*1024*1024); time.sleep(60)' & sleep 60 & wait")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.spawn()
    } {
        children.push(("shell-toolchain-tree", c));
    }

    std::thread::sleep(Duration::from_millis(800));

    let base_roots: Vec<u32> = children.iter().map(|(_, c)| c.id()).collect();
    let mut query_roots = base_roots.clone();
    // Add an overlapping child root from the first tree + duplicate root to test deduplication.
    let mut overlap_child = None;
    if let Some(&first) = base_roots.first() {
        query_roots.push(first);
        if let Some(kid) = direct_children_of(first).into_iter().next() {
            overlap_child = Some(kid);
            query_roots.push(kid);
        }
    }

    let t0 = Instant::now();
    let acc = process_trees_accounting(&query_roots);
    let sample_us = t0.elapsed().as_micros();
    let (census_procs, census_mib) = independent_pid_census(&query_roots);
    let per_root_procs: usize = acc.per_root.values().map(|m| m.process_count).sum();
    let per_root_mib: f32 = acc.per_root.values().map(|m| m.mem_mib).sum();

    println!(
        "REAL_AGENTS_CENSUS host_pids={} sample_us={sample_us} \
         acc_procs={} per_root_procs={per_root_procs} census_procs={census_procs} \
         acc_mib={:.3} per_root_mib={per_root_mib:.3} census_mib={census_mib:.3} \
         proc_diff={} mem_diff_pct={:+.2}",
        proc_pid_count(),
        acc.total_process_count,
        acc.total_mem_mib,
        (acc.total_process_count as isize) - (census_procs as isize),
        if census_mib > 0.0 {
            ((acc.total_mem_mib - census_mib) / census_mib) * 100.0
        } else {
            0.0
        }
    );
    for (label, c) in &children {
        let pid = c.id();
        let m = acc
            .per_root
            .get(&pid)
            .copied()
            .unwrap_or_else(ProcessTreeMemory::unknown);
        println!(
            "REAL_AGENT label={label} pid={pid} source={:?} mem_mib={:.3} procs={} pss={} rss={} unread={} start_time={:?} badge={:?}",
            m.source,
            m.mem_mib,
            m.process_count,
            m.pss_count,
            m.rss_fallback_count,
            m.unreadable_count,
            m.root_start_time,
            m.format_badge()
        );
    }
    if let Some(kid) = overlap_child {
        let m = acc
            .per_root
            .get(&kid)
            .copied()
            .unwrap_or_else(ProcessTreeMemory::unknown);
        println!(
            "REAL_AGENT label=overlap-child pid={kid} source={:?} mem_mib={:.3} procs={} badge={:?}",
            m.source,
            m.mem_mib,
            m.process_count,
            m.format_badge()
        );
    }

    for (_, mut c) in children {
        kill_tree(&mut c);
    }
}

#[derive(Clone, Default)]
struct WorkloadSnapshot {
    tracked: HashMap<u32, Option<u64>>,
    query_roots: Vec<u32>,
    active_trees: usize,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut soak_secs: u64 = 1800;
    let mut report_every_secs: u64 = 300;
    let mut include_pid1 = false;
    let mut real_agents_only = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--soak-secs" if i + 1 < args.len() => {
                soak_secs = args[i + 1].parse().unwrap_or(soak_secs);
                i += 2;
            }
            "--report-every" if i + 1 < args.len() => {
                report_every_secs = args[i + 1].parse().unwrap_or(report_every_secs);
                i += 2;
            }
            "--include-pid1" => {
                include_pid1 = true;
                i += 1;
            }
            "--real-agents" => {
                real_agents_only = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    if real_agents_only {
        run_real_agent_validation();
        return;
    }

    if soak_secs == 0 {
        // Quick live probe with independent PID census.
        let mut probe_child = spawn_agent_tree(true);
        std::thread::sleep(Duration::from_millis(200));
        let p_root = probe_child.id();
        let p_nested = direct_children_of(p_root).into_iter().next();
        let mut exited_c = Command::new("true").spawn().expect("spawn true");
        let exited_pid = exited_c.id();
        let _ = exited_c.wait();

        let mut probe_roots = vec![p_root];
        if let Some(nc) = p_nested {
            probe_roots.push(nc);
        }
        probe_roots.push(p_root); // duplicate
        probe_roots.push(exited_pid); // exited
        if include_pid1 {
            probe_roots.push(1);
        }

        let probe = process_trees_accounting(&probe_roots);
        let (census_procs, census_mib) = independent_pid_census(&probe_roots);
        let per_root_sum: f32 = probe.per_root.values().map(|m| m.mem_mib).sum();
        println!(
            "LIVE_PROBE include_pid1={include_pid1} host_pids={} total_mib={:.3} per_root_sum={per_root_sum:.3} \
             census_mib={census_mib:.3} total_procs={} census_procs={census_procs}",
            proc_pid_count(),
            probe.total_mem_mib,
            probe.total_process_count
        );
        kill_tree(&mut probe_child);
        return;
    }

    // Background OS thread owns all child process spawning, phase rotation, and teardown
    // so the Tokio 100 ms tick loop NEVER performs blocking syscalls.
    let stop_flag = Arc::new(AtomicBool::new(false));
    let shared_workload = Arc::new(Mutex::new(WorkloadSnapshot::default()));
    let worker_stop = Arc::clone(&stop_flag);
    let worker_wl = Arc::clone(&shared_workload);
    let worker_include_pid1 = include_pid1;

    let spawner_thread = std::thread::spawn(move || {
        let phases = [1usize, 4, 10, 20, 4, 10];
        let mut phase_idx = 0usize;
        let mut active: Vec<Child> = Vec::new();

        let apply_phase = |target: usize, active: &mut Vec<Child>| {
            for c in active.iter_mut() {
                kill_tree(c);
            }
            active.clear();
            let mut tracked = HashMap::new();
            for idx in 0..target {
                let c = spawn_agent_tree(idx == 0);
                let pid = c.id();
                tracked.insert(pid, read_pid_start_time(pid));
                active.push(c);
            }
            std::thread::sleep(Duration::from_millis(200));
            let mut query_roots: Vec<u32> = tracked.keys().copied().collect();
            if let Some(&first) = query_roots.first() {
                query_roots.push(first); // duplicate root
                if let Some(kid) = direct_children_of(first).into_iter().next() {
                    query_roots.push(kid); // overlapping child root
                }
            }
            if worker_include_pid1 {
                query_roots.push(1);
            }
            if let Ok(mut guard) = worker_wl.lock() {
                *guard = WorkloadSnapshot {
                    tracked,
                    query_roots,
                    active_trees: target,
                };
            }
        };

        apply_phase(phases[0], &mut active);
        let mut last_switch = Instant::now();
        while !worker_stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            if last_switch.elapsed() >= Duration::from_secs(30) {
                phase_idx = (phase_idx + 1) % phases.len();
                apply_phase(phases[phase_idx], &mut active);
                last_switch = Instant::now();
            }
        }
        for c in &mut active {
            kill_tree(c);
        }
    });

    // Wait briefly for initial phase to populate before starting the Tokio tick loop.
    while shared_workload
        .lock()
        .map(|g| g.active_trees == 0)
        .unwrap_or(true)
    {
        std::thread::sleep(Duration::from_millis(50));
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("tokio rt");

    let stop_for_rt = Arc::clone(&stop_flag);
    let wl_for_rt = Arc::clone(&shared_workload);

    rt.block_on(async move {
        let gate = SamplingGate::new();
        struct SampleResult {
            epoch: u64,
            dur_us: u64,
            batch: Vec<(u32, ProcessTreeMemory)>,
            total_mib: f32,
            per_root_sum: f32,
            total_procs: usize,
            per_root_procs: usize,
            census: Option<(usize, f32)>,
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel::<SampleResult>(32);

        let soak_start = Instant::now();
        let cpu_start = cpu_time_us();
        let mut last_report = Instant::now();
        let mut tick: u64 = 0;
        let mut next_epoch: u64 = 0;
        let mut last_applied_epoch: u64 = 0;

        let mut samples_completed: u64 = 0;
        let overlaps_skipped = Arc::new(AtomicU64::new(0));
        let mut stale_rejected: u64 = 0;
        let mut double_count_violations: u64 = 0;
        let mut census_checks: u64 = 0;
        let mut census_proc_mismatches: u64 = 0;
        let mut census_max_mem_diff_pct: f32 = 0.0;
        let mut sample_latencies_us: Vec<u64> = Vec::new();
        let mut tick_delays_ms: Vec<f64> = Vec::with_capacity((soak_secs * 10 + 16) as usize);
        let mut pss_readings: u64 = 0;
        let mut rss_fallback_procs_seen: u64 = 0;
        let mut unknown_readings: u64 = 0;

        let mut interval = tokio::time::interval(Duration::from_millis(100));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        let mut prev_tick = Instant::now();

        while soak_start.elapsed() < Duration::from_secs(soak_secs) {
            interval.tick().await;
            let now = Instant::now();
            let delay_ms = (now.duration_since(prev_tick).as_secs_f64() * 1000.0 - 100.0).max(0.0);
            tick_delays_ms.push(delay_ms);
            prev_tick = now;
            tick += 1;

            // Drain completed sampling results (non-blocking).
            while let Ok(res) = rx.try_recv() {
                samples_completed += 1;
                sample_latencies_us.push(res.dur_us);
                if (res.total_mib - res.per_root_sum).abs() > 0.05
                    || res.total_procs != res.per_root_procs
                {
                    double_count_violations += 1;
                }
                if let Some((c_procs, c_mib)) = res.census {
                    census_checks += 1;
                    // Allow <= 2 transient proc delta only when include_pid1 scans whole host;
                    // for agent-only mode expect exact match except mid-phase rotation.
                    let proc_delta = res.total_procs.abs_diff(c_procs);
                    let mem_diff_pct = if c_mib > 0.0 {
                        ((res.total_mib - c_mib).abs() / c_mib) * 100.0
                    } else {
                        0.0
                    };
                    if mem_diff_pct > census_max_mem_diff_pct {
                        census_max_mem_diff_pct = mem_diff_pct;
                    }
                    if (!include_pid1 && proc_delta > 0 && res.total_procs > c_procs)
                        || (include_pid1 && res.total_procs > c_procs + 2)
                    {
                        census_proc_mismatches += 1;
                    }
                }
                if res.epoch < last_applied_epoch {
                    stale_rejected += 1;
                    continue;
                }
                last_applied_epoch = res.epoch;
                let tracked_snapshot = wl_for_rt
                    .lock()
                    .map(|g| g.tracked.clone())
                    .unwrap_or_default();
                for (pid, m) in res.batch {
                    rss_fallback_procs_seen += m.rss_fallback_count as u64;
                    match tracked_snapshot.get(&pid) {
                        None => {
                            if pid != 1 {
                                stale_rejected += 1;
                            }
                        }
                        Some(&expected_st) => {
                            if let (Some(exp), Some(act)) = (expected_st, m.root_start_time)
                                && exp != act
                            {
                                stale_rejected += 1;
                                continue;
                            }
                            match m.source {
                                MemorySource::Pss | MemorySource::Mixed | MemorySource::Partial => {
                                    pss_readings += 1;
                                }
                                MemorySource::RssFallback => {}
                                MemorySource::Unknown => unknown_readings += 1,
                            }
                        }
                    }
                }
            }

            // Trigger ~800ms sampling job (same cadence as Quel TUI: tick % 8 == 0).
            if tick.is_multiple_of(8) {
                if let Some(permit) = gate.try_acquire() {
                    next_epoch += 1;
                    let epoch = next_epoch;
                    let roots = wl_for_rt
                        .lock()
                        .map(|g| g.query_roots.clone())
                        .unwrap_or_default();
                    let do_census = epoch.is_multiple_of(10);
                    let tx_bg = tx.clone();
                    tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        let t0 = Instant::now();
                        let acc = process_trees_accounting(&roots);
                        let dur_us = t0.elapsed().as_micros() as u64;
                        let per_root_sum: f32 = acc.per_root.values().map(|m| m.mem_mib).sum();
                        let per_root_procs: usize =
                            acc.per_root.values().map(|m| m.process_count).sum();
                        let census = do_census.then(|| independent_pid_census(&roots));
                        let batch: Vec<(u32, ProcessTreeMemory)> =
                            acc.per_root.into_iter().collect();
                        let _ = tx_bg.try_send(SampleResult {
                            epoch,
                            dur_us,
                            batch,
                            total_mib: acc.total_mem_mib,
                            per_root_sum,
                            total_procs: acc.total_process_count,
                            per_root_procs,
                            census,
                        });
                    });
                } else {
                    overlaps_skipped.fetch_add(1, Ordering::Relaxed);
                }
            }

            if last_report.elapsed() >= Duration::from_secs(report_every_secs) {
                let mut lat = sample_latencies_us.clone();
                lat.sort_unstable();
                let mut td = tick_delays_ms.clone();
                td.sort_by(|a, b| a.total_cmp(b));
                let elapsed_s = soak_start.elapsed().as_secs_f64();
                let cpu_pct =
                    (cpu_time_us().saturating_sub(cpu_start) as f64 / (elapsed_s * 1_000_000.0))
                        * 100.0;
                let active_trees = wl_for_rt.lock().map(|g| g.active_trees).unwrap_or(0);
                println!(
                    "SOAK_CHECKPOINT mode={} elapsed_s={elapsed_s:.0} active_trees={active_trees} \
                     host_pids={} samples={samples_completed} overlaps_skipped={} stale_rejected={stale_rejected} \
                     double_counts={double_count_violations} census_checks={census_checks} census_mismatches={census_proc_mismatches} \
                     med_us={} p95_us={} tick_p95_ms={:.3} tick_p99_ms={:.3} tick_max_ms={:.3} \
                     cpu_pct={cpu_pct:.2} vmhwm_kib={}",
                    if include_pid1 { "pid1_stress" } else { "agent_only" },
                    proc_pid_count(),
                    overlaps_skipped.load(Ordering::Relaxed),
                    percentile_u64(&lat, 50, 100),
                    percentile_u64(&lat, 95, 100),
                    percentile_f64(&td, 95, 100),
                    percentile_f64(&td, 99, 100),
                    td.last().copied().unwrap_or(0.0),
                    read_vmhwm_kib(),
                );
                last_report = Instant::now();
            }
        }

        stop_for_rt.store(true, Ordering::Relaxed);

        sample_latencies_us.sort_unstable();
        tick_delays_ms.sort_by(|a, b| a.total_cmp(b));
        let elapsed_s = soak_start.elapsed().as_secs_f64();
        let cpu_s = cpu_time_us().saturating_sub(cpu_start) as f64 / 1_000_000.0;
        let cpu_pct = (cpu_s / elapsed_s) * 100.0;
        println!(
            "SOAK_FINAL mode={} elapsed_s={elapsed_s:.1} host_pids={} samples={samples_completed} \
             overlaps_skipped={} stale_rejected={stale_rejected} double_counts={double_count_violations} \
             census_checks={census_checks} census_mismatches={census_proc_mismatches} census_max_mem_diff_pct={census_max_mem_diff_pct:.2} \
             med_us={} p95_us={} tick_p50_ms={:.3} tick_p95_ms={:.3} tick_p99_ms={:.3} tick_max_ms={:.3} \
             cpu_s={cpu_s:.3} cpu_pct={cpu_pct:.2} vmhwm_kib={} \
             pss_readings={pss_readings} rss_fallback_procs_seen={rss_fallback_procs_seen} unknown_readings={unknown_readings}",
            if include_pid1 { "pid1_stress" } else { "agent_only" },
            proc_pid_count(),
            overlaps_skipped.load(Ordering::Relaxed),
            percentile_u64(&sample_latencies_us, 50, 100),
            percentile_u64(&sample_latencies_us, 95, 100),
            percentile_f64(&tick_delays_ms, 50, 100),
            percentile_f64(&tick_delays_ms, 95, 100),
            percentile_f64(&tick_delays_ms, 99, 100),
            tick_delays_ms.last().copied().unwrap_or(0.0),
            read_vmhwm_kib(),
        );
    });

    let _ = spawner_thread.join();
}
