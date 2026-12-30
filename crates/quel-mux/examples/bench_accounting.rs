//! Identical cross-revision benchmark for Quel Issue #11 (compatible with both `81c8918` and fix).
//!
//! Runs `--reps` repetitions across `--agents` simulated agent process trees (never claiming
//! real-agent performance from simulated trees), including:
//! - nested / overlapping roots
//! - duplicate roots
//! - exited process PID
//! - real host root-owned PID 1 (unreadable `smaps_rollup` PSS -> `VmRSS` fallback on Linux)
//!
//! Usage:
//!   bench_accounting [--agents N] [--iterations K] [--reps R]

use std::collections::{HashMap, HashSet};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

#[cfg(unix)]
fn cpu_time_us_and_maxrss_kib() -> (u64, i64) {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    let user_us = usage.ru_utime.tv_sec as u64 * 1_000_000 + usage.ru_utime.tv_usec as u64;
    let sys_us = usage.ru_stime.tv_sec as u64 * 1_000_000 + usage.ru_stime.tv_usec as u64;
    (user_us + sys_us, usage.ru_maxrss)
}

#[cfg(not(unix))]
fn cpu_time_us_and_maxrss_kib() -> (u64, i64) {
    (0, 0)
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

/// Independent ground-truth unique-PID memory sum for `roots` (counts every unique PID once).
fn ground_truth_unique_mib(roots: &[u32]) -> (f32, usize) {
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
    let mut visited: HashSet<u32> = HashSet::new();
    let mut stack: Vec<u32> = roots
        .iter()
        .copied()
        .filter(|p| alive.contains(p))
        .collect();
    while let Some(pid) = stack.pop() {
        if !visited.insert(pid) {
            continue;
        }
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    let mut total_kib = 0u64;
    for &pid in &visited {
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
    (total_kib as f32 / 1024.0, visited.len())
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
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().expect("spawn simulated agent sh")
}

fn kill_tree(child: &mut Child) {
    let root = child.id();
    // Kill entire process group AND any direct/indirect descendants.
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

fn spawn_and_exit_pid() -> u32 {
    let mut c = Command::new("true").spawn().expect("spawn true");
    let pid = c.id();
    let _ = c.wait();
    pid
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut agent_count: usize = 4;
    let mut iterations: usize = 30;
    let mut reps: usize = 5;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--agents" if i + 1 < args.len() => {
                agent_count = args[i + 1].parse().unwrap_or(agent_count);
                i += 2;
            }
            "--iterations" if i + 1 < args.len() => {
                iterations = args[i + 1].parse().unwrap_or(iterations);
                i += 2;
            }
            "--reps" if i + 1 < args.len() => {
                reps = args[i + 1].parse().unwrap_or(reps);
                i += 2;
            }
            _ => i += 1,
        }
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("tokio rt");

    let mut rep_medians = Vec::with_capacity(reps);
    let mut rep_p95s = Vec::with_capacity(reps);
    let mut rep_cpus = Vec::with_capacity(reps);
    let mut rep_jitters = Vec::with_capacity(reps);
    let mut rep_overcounts = Vec::with_capacity(reps);
    let mut last_host_pids = 0usize;
    let mut last_vmhwm = 0u64;

    for rep in 1..=reps {
        let mut children: Vec<Child> = (0..agent_count)
            .map(|idx| spawn_agent_tree(idx == 0))
            .collect();
        std::thread::sleep(Duration::from_millis(200));

        let base_roots: Vec<u32> = children.iter().map(|c| c.id()).collect();
        let nested_child = direct_children_of(base_roots[0]).into_iter().next();
        let exited_pid = spawn_and_exit_pid();

        // Mixed root list: all N agents + overlapping child root + duplicate root + exited PID + PID 1 (RSS fallback).
        let mut query_roots = base_roots.clone();
        if let Some(child_pid) = nested_child {
            query_roots.push(child_pid);
        }
        query_roots.push(base_roots[0]); // duplicate root
        query_roots.push(exited_pid); // exited process
        query_roots.push(1); // root-owned init (unreadable smaps_rollup -> VmRSS fallback on Linux)

        let host_pids = proc_pid_count();
        last_host_pids = host_pids;

        // Warmup
        let _ = quel_mux::process_trees_mem_mib(&query_roots);

        let (cpu_before_us, _) = cpu_time_us_and_maxrss_kib();
        let mut wall_us = Vec::with_capacity(iterations);
        let mut last_map = HashMap::new();
        for _ in 0..iterations {
            let t0 = Instant::now();
            last_map = quel_mux::process_trees_mem_mib(&query_roots);
            wall_us.push(t0.elapsed().as_micros() as u64);
        }
        let (cpu_after_us, _) = cpu_time_us_and_maxrss_kib();
        let vmhwm_kib = read_vmhwm_kib();
        last_vmhwm = vmhwm_kib;

        wall_us.sort_unstable();
        let median_us = wall_us[wall_us.len() / 2];
        let p95_us = wall_us[(wall_us.len() * 95) / 100];
        let cpu_per_iter_us =
            (cpu_after_us.saturating_sub(cpu_before_us)) as f64 / iterations as f64;

        // Compare sum of unique-root values in `last_map` against independent ground-truth unique sum.
        let reported_sum_mib: f32 = last_map.values().copied().sum();
        let (truth_mib, truth_procs) = ground_truth_unique_mib(&query_roots);
        let overcount_pct = if truth_mib > 0.0 {
            ((reported_sum_mib - truth_mib) / truth_mib) * 100.0
        } else {
            0.0
        };
        let exited_present = last_map.contains_key(&exited_pid);
        let pid1_mib = last_map.get(&1).copied().unwrap_or(0.0);

        // TUI 50ms tick jitter under off-thread spawn_blocking sampling (10 ticks).
        let q_clone = query_roots.clone();
        let max_jitter_ms = rt.block_on(async move {
            let mut max_j = 0.0_f64;
            for _ in 0..10 {
                let q = q_clone.clone();
                let h = tokio::task::spawn_blocking(move || quel_mux::process_trees_mem_mib(&q));
                let t0 = Instant::now();
                tokio::time::sleep(Duration::from_millis(50)).await;
                let j = (t0.elapsed().as_secs_f64() * 1000.0 - 50.0).abs();
                if j > max_j {
                    max_j = j;
                }
                let _ = h.await;
            }
            max_j
        });

        println!(
            "rep={rep} agents={agent_count} host_pids={host_pids} tree_procs={truth_procs} \
             median_us={median_us} p95_us={p95_us} cpu_us={cpu_per_iter_us:.1} \
             reported_mib={reported_sum_mib:.3} truth_mib={truth_mib:.3} overcount_pct={overcount_pct:+.2} \
             pid1_mib={pid1_mib:.3} exited_present={exited_present} vmhwm_kib={vmhwm_kib} jitter_ms={max_jitter_ms:.3}"
        );

        rep_medians.push(median_us);
        rep_p95s.push(p95_us);
        rep_cpus.push(cpu_per_iter_us);
        rep_jitters.push(max_jitter_ms);
        rep_overcounts.push(overcount_pct);

        for c in &mut children {
            kill_tree(c);
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    rep_medians.sort_unstable();
    rep_p95s.sort_unstable();
    rep_cpus.sort_by(|a, b| a.total_cmp(b));
    rep_jitters.sort_by(|a, b| a.total_cmp(b));
    rep_overcounts.sort_by(|a, b| a.total_cmp(b));
    let mid = reps / 2;
    println!(
        "SUMMARY agents={agent_count} reps={reps} iters={iterations} host_pids={last_host_pids} \
         median_of_medians_us={} median_of_p95_us={} median_cpu_us={:.1} \
         median_overcount_pct={:+.2} peak_vmhwm_kib={last_vmhwm} median_jitter_ms={:.3}",
        rep_medians[mid], rep_p95s[mid], rep_cpus[mid], rep_overcounts[mid], rep_jitters[mid]
    );
}
