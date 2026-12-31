use anyhow::{Context, Result};
use std::{fs, time::Duration};

pub(crate) fn latency(name: &str, samples: &mut [Duration]) {
    assert!(!samples.is_empty());
    samples.sort_unstable();
    let at =
        |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1].as_secs_f64() * 1e3;
    println!(
        "{name}: n={} p50={:.3} ms p95={:.3} ms p99={:.3} ms max={:.3} ms",
        samples.len(),
        at(50),
        at(95),
        at(99),
        at(100)
    );
}

pub(crate) fn resources(label: &str) -> Result<()> {
    let status = fs::read_to_string("/proc/self/status")?;
    let rss = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .context("VmRSS missing from /proc/self/status")?;
    // Enumerating the directory adds one transient descriptor to the count.
    let fds = fs::read_dir("/proc/self/fd")?.count() - 1;
    let threads = fs::read_dir("/proc/self/task")?.count();
    let tasks = tokio::runtime::Handle::current()
        .metrics()
        .num_alive_tasks();
    println!(
        "{label}: rss={} fds={fds} threads={threads} tokio_tasks={tasks}",
        rss.trim()
    );
    Ok(())
}
