//! Fleet health scan — phase F0 of issue #189 (design: `docs/design/fleet-operations.md`).
//!
//! A bounded, one-shot read-only sweep over a host list: every host gets its own
//! task with a per-host timeout, so a hung or offline host never blocks the rest
//! of the fleet. Results are in-memory only; nothing here writes to a remote host
//! and nothing persists credentials. The probe follows the established
//! marker-delimited pattern from [`crate::ssh::probe`] (Quick Scan) rather than
//! inventing a second protocol, and reuses the metric parsers and thresholds
//! from [`crate::ssh::metrics`] so fleet states use the same vocabulary as the
//! existing monitoring UI.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{watch, Semaphore};
use tokio::task::JoinHandle;

use crate::ssh::client::Host;
use crate::ssh::metrics::{
    parse_cpu_top, parse_disk_df, parse_loadavg, parse_ram_free, threshold_level, ThresholdLevel,
};
use crate::ssh::pool::{CPU_CMD, DISK_CMD, MEM_CMD, UPTIME_CMD};
use crate::ssh::session::SshSession;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Bounds for a fleet scan. Defaults are deliberately conservative: 8 parallel
/// SSH sessions and 30 seconds per host cover a homelab without hammering a
/// single box (#189: configurable concurrency/timeouts with safe defaults).
#[derive(Debug, Clone, Copy)]
pub struct FleetOptions {
    pub max_concurrent: usize,
    pub per_host_timeout: Duration,
}

impl Default for FleetOptions {
    fn default() -> Self {
        Self {
            max_concurrent: 8,
            per_host_timeout: Duration::from_secs(30),
        }
    }
}

/// Health vocabulary shared with the monitoring UI (Ok/Warn/Crit in
/// [`crate::ssh::metrics`]), plus the two non-metric outcomes a scan can hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostState {
    Healthy,
    Warning,
    Critical,
    Unreachable,
    Cancelled,
}

impl HostState {
    /// Rank for worst-of combination; unreachable/cancelled outrank metric states.
    fn rank(self) -> u8 {
        match self {
            Self::Healthy => 0,
            Self::Warning => 1,
            Self::Critical => 2,
            Self::Unreachable | Self::Cancelled => 3,
        }
    }

    fn worst(a: Self, b: Self) -> Self {
        if a.rank() >= b.rank() {
            a
        } else {
            b
        }
    }
}

/// Parsed read-only snapshot of one host. Every field degrades to `None` —
/// a host without `top`, `df` or systemd simply reports fewer sections, the
/// way [`crate::ssh::probe::ProbeOutput`] never fails on malformed input.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HealthSnapshot {
    pub os: Option<String>,
    pub uptime: Option<String>,
    pub cpu_percent: Option<f64>,
    pub mem_percent: Option<f64>,
    pub disk_percent: Option<f64>,
    pub loadavg: Option<String>,
    /// Container runtimes found on the host (`docker`, `podman`).
    pub runtimes: Vec<String>,
    /// Failed systemd units (names), empty when none or systemd is absent.
    pub failed_services: Vec<String>,
}

/// Result for exactly one host — a scan always returns one row per requested
/// host, in request order, even when that host panicked or timed out.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostResult {
    pub name: String,
    pub state: HostState,
    pub snapshot: Option<HealthSnapshot>,
    pub error: Option<String>,
}

/// The full fleet sweep outcome. `elapsed` is wall time for the whole scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FleetReport {
    pub elapsed: Duration,
    pub results: Vec<HostResult>,
}

impl FleetReport {
    /// Count of hosts by state — handy for a matrix header line.
    pub fn count(&self, state: HostState) -> usize {
        self.results.iter().filter(|r| r.state == state).count()
    }
}

/// Scan `hosts` read-only with the given bounds and no cancel handle.
pub async fn run_fleet_scan(hosts: &[Host], opts: &FleetOptions) -> FleetReport {
    let (tx, rx) = watch::channel(false);
    drop(tx); // nothing can ever fire it; kept for signature parity
    scan(hosts.to_vec(), opts, rx, check_host).await
}

/// Scan with an external cancel signal: flip the watched bool to `true` and every
/// host that has not produced a result yet reports [`HostState::Cancelled`] —
/// including ones whose probe is already in flight (their session is dropped).
pub async fn run_fleet_scan_with(
    hosts: &[Host],
    opts: &FleetOptions,
    cancel: watch::Receiver<bool>,
) -> FleetReport {
    scan(hosts.to_vec(), opts, cancel, check_host).await
}

// ---------------------------------------------------------------------------
// Orchestration (generic over the per-host worker so tests need no SSH server)
// ---------------------------------------------------------------------------

async fn scan<F, Fut>(
    hosts: Vec<Host>,
    opts: &FleetOptions,
    cancel: watch::Receiver<bool>,
    worker: F,
) -> FleetReport
where
    F: Fn(Host) -> Fut + Clone + Send + 'static,
    Fut: std::future::Future<Output = HostResult> + Send,
{
    let started = Instant::now();
    let sem = Arc::new(Semaphore::new(opts.max_concurrent.max(1)));
    // Each handle carries its slot's host name (#254): a panicked worker's
    // JoinError carries no identity, so the fallback row needs it out-of-band.
    let mut handles: Vec<(String, JoinHandle<HostResult>)> = Vec::with_capacity(hosts.len());

    for host in hosts {
        let slot_name = host.name.clone();
        let sem = Arc::clone(&sem);
        let worker = worker.clone();
        let cancel = cancel.clone();
        let timeout = opts.per_host_timeout;
        handles.push((
            slot_name,
            tokio::spawn(async move {
                let name = host.name.clone();

                // Wait for a concurrency slot, honouring cancellation while queued.
                // `biased` polls the cancel branch first: a fired cancel deterministically
                // beats a free permit instead of racing select!'s random order.
                let permit = tokio::select! {
                    biased;
                    _ = cancel_fired(&cancel) => None,
                    acquired = sem.clone().acquire_owned() => acquired.ok(),
                };
                let Some(_permit) = permit else {
                    return dropped_result(&name, HostState::Cancelled, None);
                };

                // Probe with a hard per-host timeout; cancellation drops the session.
                tokio::select! {
                    biased;
                    _ = cancel_fired(&cancel) => dropped_result(&name, HostState::Cancelled, None),
                    outcome = tokio::time::timeout(timeout, worker(host)) => match outcome {
                        Ok(result) => result,
                        Err(_) => dropped_result(
                            &name,
                            HostState::Unreachable,
                            Some(format!("no answer within {}s", timeout.as_secs())),
                        ),
                    },
                }
            }),
        ));
    }

    let mut results = Vec::with_capacity(handles.len());
    for (name, handle) in handles {
        match handle.await {
            Ok(result) => results.push(result),
            // A panicked worker must not sink the scan (failure isolation).
            // The slot name rode alongside the handle, so the fallback row
            // still identifies the affected host (#254).
            Err(join_err) => results.push(HostResult {
                name,
                state: HostState::Unreachable,
                snapshot: None,
                error: Some(format!("scan task failed: {join_err}")),
            }),
        }
    }

    FleetReport {
        elapsed: started.elapsed(),
        results,
    }
}

fn dropped_result(name: &str, state: HostState, error: Option<String>) -> HostResult {
    HostResult {
        name: name.to_string(),
        state,
        snapshot: None,
        error,
    }
}

/// Resolves `true` once the cancel watch flips to true. When no sender remains
/// (the no-cancel path) it parks forever instead of resolving — `changed()`
/// errors immediately on disconnect, so returning there would make select! take
/// the cancel branch spuriously. A parked branch costs nothing until its select
/// partner resolves and drops it.
pub(crate) async fn cancel_fired(rx: &watch::Receiver<bool>) -> bool {
    let mut rx = rx.clone();
    loop {
        if *rx.borrow_and_update() {
            return true;
        }
        if rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

// ---------------------------------------------------------------------------
// Real per-host worker: one SSH connection, one read-only probe exec
// ---------------------------------------------------------------------------

async fn check_host(host: Host) -> HostResult {
    let name = host.name.clone();
    let session = match SshSession::connect(&host).await {
        Ok(s) => s,
        Err(e) => {
            return HostResult {
                name,
                state: HostState::Unreachable,
                snapshot: None,
                error: Some(e.to_string()),
            };
        }
    };

    match session.run_command(&fleet_probe_script()).await {
        Ok(output) => {
            let snapshot = parse_fleet_output(&output);
            let state = derive_state(&snapshot);
            HostResult {
                name,
                state,
                snapshot: Some(snapshot),
                error: None,
            }
        }
        Err(e) => HostResult {
            name,
            state: HostState::Unreachable,
            snapshot: None,
            error: Some(e.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------
// The probe: one exec, marker-delimited sections, all read-only
// ---------------------------------------------------------------------------

/// Build the probe script. Section markers follow the Quick Scan convention
/// (`probe.rs`) so parsing and future drill-down stay in one vocabulary. The
/// metric commands are the pool's locale-pinned constants (single source of
/// truth); fleet-only sections pin `LC_ALL=C` the same way (#189: read-only,
/// no writes to remote hosts).
fn fleet_probe_script() -> String {
    format!(
        r#"cat << 'VSK_FLEET_EOF' | bash
echo "===VSK:FLEET:OS==="
head -3 /etc/os-release 2>/dev/null; uname -r 2>/dev/null
echo "===VSK:FLEET:UPTIME==="
{uptime_cmd}
echo "===VSK:FLEET:CPU==="
{cpu_cmd}
echo "===VSK:FLEET:MEM==="
{mem_cmd}
echo "===VSK:FLEET:DISK==="
{disk_cmd}
echo "===VSK:FLEET:LOAD==="
env LC_ALL=C cat /proc/loadavg 2>/dev/null || env LC_ALL=C uptime 2>/dev/null
echo "===VSK:FLEET:RUNTIMES==="
command -v docker >/dev/null 2>&1 && echo docker
command -v podman >/dev/null 2>&1 && echo podman
echo "===VSK:FLEET:FAILED==="
systemctl --failed --no-pager --no-legend 2>/dev/null | awk '{{print $1}}' | head -10
VSK_FLEET_EOF
"#,
        uptime_cmd = UPTIME_CMD,
        cpu_cmd = CPU_CMD,
        mem_cmd = MEM_CMD,
        disk_cmd = DISK_CMD,
    )
}

/// Split marker-delimited probe output into sections. Malformed or truncated
/// input degrades to whatever sections arrived intact — never an error (#189).
fn parse_sections(output: &str) -> HashMap<String, String> {
    const PREFIX: &str = "===VSK:FLEET:";
    let mut sections = HashMap::new();
    let mut current: Option<String> = None;
    let mut body = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(PREFIX)
            && trimmed.ends_with("===")
            && trimmed.len() > PREFIX.len() + 3
        {
            if let Some(name) = current.take() {
                sections.insert(name, body.trim().to_string());
                body.clear();
            }
            current = Some(trimmed[PREFIX.len()..trimmed.len() - 3].to_string());
            continue;
        }
        if current.is_some() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(name) = current {
        sections.insert(name, body.trim().to_string());
    }
    sections
}

fn parse_fleet_output(output: &str) -> HealthSnapshot {
    let sections = parse_sections(output);
    let mut snap = HealthSnapshot::default();

    if let Some(os) = sections.get("OS").map(|s| s.trim()) {
        if !os.is_empty() {
            snap.os = Some(os.to_string());
        }
    }
    if let Some(up) = sections.get("UPTIME").map(|s| s.trim()) {
        if !up.is_empty() {
            // Display data, not a threshold: keep the raw string when the strict
            // parser does not recognise this host's `uptime` dialect.
            snap.uptime = crate::ssh::metrics::parse_uptime(up).or_else(|| Some(up.to_string()));
        }
    }
    if let Some(cpu) = sections.get("CPU") {
        snap.cpu_percent = parse_cpu_top(cpu);
    }
    if let Some(mem) = sections.get("MEM") {
        snap.mem_percent = parse_ram_free(mem);
    }
    if let Some(disk) = sections.get("DISK") {
        snap.disk_percent = parse_disk_df(disk);
    }
    if let Some(load) = sections.get("LOAD").map(|s| s.trim()) {
        if !load.is_empty() {
            snap.loadavg = parse_loadavg(load);
        }
    }
    if let Some(runtimes) = sections.get("RUNTIMES") {
        snap.runtimes = runtimes
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| l == "docker" || l == "podman")
            .collect();
    }
    if let Some(failed) = sections.get("FAILED") {
        snap.failed_services = failed
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
    }
    snap
}

/// Worst-of the percent thresholds; any failed unit bumps to at least Warning.
fn derive_state(snap: &HealthSnapshot) -> HostState {
    let mut state = HostState::Healthy;
    for pct in [snap.cpu_percent, snap.mem_percent, snap.disk_percent]
        .into_iter()
        .flatten()
    {
        let level = threshold_level(pct);
        state = HostState::worst(
            state,
            match level {
                ThresholdLevel::Ok => HostState::Healthy,
                ThresholdLevel::Warn => HostState::Warning,
                ThresholdLevel::Crit => HostState::Critical,
            },
        );
    }
    if !snap.failed_services.is_empty() {
        state = HostState::worst(state, HostState::Warning);
    }
    state
}

// ---------------------------------------------------------------------------
// Tests — #189 acceptance list, all without a live SSH server
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn host(name: &str) -> Host {
        Host {
            name: name.to_string(),
            hostname: format!("{name}.invalid"),
            ..Host::default()
        }
    }

    fn names(report: &FleetReport) -> Vec<String> {
        report.results.iter().map(|r| r.name.clone()).collect()
    }

    /// A cancel channel whose sender is already dropped: it can never fire.
    fn quiet_watch() -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        drop(tx);
        rx
    }

    // --- partial failure: one bad host never blocks the rest ----------------

    #[tokio::test(start_paused = true)]
    async fn one_failing_host_does_not_block_the_fleet() {
        let hosts: Vec<Host> = (0..5).map(|i| host(&format!("h{i}"))).collect();
        let report = scan(
            hosts,
            &FleetOptions::default(),
            quiet_watch(),
            |h: Host| async move {
                if h.name == "h2" {
                    dropped_result(
                        &h.name,
                        HostState::Unreachable,
                        Some("connect refused".into()),
                    )
                } else {
                    HostResult {
                        name: h.name.clone(),
                        state: HostState::Healthy,
                        snapshot: None,
                        error: None,
                    }
                }
            },
        )
        .await;

        assert_eq!(report.count(HostState::Healthy), 4);
        assert_eq!(report.count(HostState::Unreachable), 1);
        // Request order preserved.
        assert_eq!(names(&report), vec!["h0", "h1", "h2", "h3", "h4"]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_panicking_worker_is_isolated_from_the_rest() {
        let hosts: Vec<Host> = (0..3).map(|i| host(&format!("p{i}"))).collect();
        let report = scan(
            hosts,
            &FleetOptions::default(),
            quiet_watch(),
            |h: Host| async move {
                if h.name == "p1" {
                    panic!("worker exploded");
                }
                HostResult {
                    name: h.name.clone(),
                    state: HostState::Healthy,
                    snapshot: None,
                    error: None,
                }
            },
        )
        .await;

        assert_eq!(report.results.len(), 3);
        let ok = report
            .results
            .iter()
            .filter(|r| r.state == HostState::Healthy)
            .count();
        assert_eq!(ok, 2);
        // #254: the failed row names the panicking host, in request order —
        // an empty-name fallback used to break attribution.
        assert_eq!(names(&report), vec!["p0", "p1", "p2"]);
        let bad = report
            .results
            .iter()
            .find(|r| r.state == HostState::Unreachable)
            .expect("panicked host keeps its row");
        assert_eq!(bad.name, "p1");
        assert!(
            bad.error
                .as_deref()
                .is_some_and(|e| e.contains("scan task failed")),
            "failure reads as a task failure: {:?}",
            bad.error
        );
    }

    // --- per-host timeout fires and isolates ---------------------------------

    #[tokio::test(start_paused = true)]
    async fn hung_host_times_out_without_blocking_others() {
        let hosts = vec![host("slow"), host("fast")];
        let opts = FleetOptions {
            max_concurrent: 4,
            per_host_timeout: Duration::from_secs(2),
        };
        let report = scan(hosts, &opts, quiet_watch(), |h: Host| async move {
            if h.name == "slow" {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
            HostResult {
                name: h.name.clone(),
                state: HostState::Healthy,
                snapshot: None,
                error: None,
            }
        })
        .await;

        let slow = report.results.iter().find(|r| r.name == "slow").unwrap();
        assert_eq!(slow.state, HostState::Unreachable);
        assert!(slow
            .error
            .as_deref()
            .unwrap()
            .contains("no answer within 2s"));
        assert_eq!(report.count(HostState::Healthy), 1);
    }

    // --- bounded concurrency -------------------------------------------------

    #[tokio::test(start_paused = true)]
    async fn live_concurrency_never_exceeds_the_cap() {
        let hosts: Vec<Host> = (0..8).map(|i| host(&format!("c{i}"))).collect();
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));

        let report = scan(
            hosts,
            &FleetOptions {
                max_concurrent: 3,
                per_host_timeout: Duration::from_secs(10),
            },
            quiet_watch(),
            {
                let live = Arc::clone(&live);
                let peak = Arc::clone(&peak);
                move |h: Host| {
                    let live = Arc::clone(&live);
                    let peak = Arc::clone(&peak);
                    async move {
                        let n = live.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(n, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        live.fetch_sub(1, Ordering::SeqCst);
                        HostResult {
                            name: h.name.clone(),
                            state: HostState::Healthy,
                            snapshot: None,
                            error: None,
                        }
                    }
                }
            },
        )
        .await;

        assert_eq!(report.count(HostState::Healthy), 8);
        assert!(peak.load(Ordering::SeqCst) <= 3, "cap violated");
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn more_hosts_than_cap_all_complete_in_request_order() {
        let hosts: Vec<Host> = (0..10).map(|i| host(&format!("m{i}"))).collect();
        let report = scan(
            hosts,
            &FleetOptions {
                max_concurrent: 2,
                per_host_timeout: Duration::from_secs(5),
            },
            quiet_watch(),
            |h: Host| async move {
                tokio::time::sleep(Duration::from_millis(10)).await;
                HostResult {
                    name: h.name.clone(),
                    state: HostState::Healthy,
                    snapshot: None,
                    error: None,
                }
            },
        )
        .await;
        assert_eq!(
            names(&report),
            (0..10).map(|i| format!("m{i}")).collect::<Vec<String>>()
        );
    }

    // --- cancellation ---------------------------------------------------------

    #[tokio::test(start_paused = true)]
    async fn cancel_before_scan_marks_everything_cancelled() {
        let hosts: Vec<Host> = (0..3).map(|i| host(&format!("x{i}"))).collect();
        let (tx, rx) = watch::channel(false);
        tx.send(true).unwrap();
        let report = scan(hosts, &FleetOptions::default(), rx, |_h: Host| async move {
            panic!("must not run once cancelled");
        })
        .await;
        assert_eq!(report.count(HostState::Cancelled), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn queued_hosts_are_cancelled_while_the_first_runs() {
        let hosts: Vec<Host> = (0..4).map(|i| host(&format!("q{i}"))).collect();
        let (tx, rx) = watch::channel(false);
        let fire = tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = fire.send(true);
        });
        let report = scan(
            hosts,
            &FleetOptions {
                max_concurrent: 1,
                per_host_timeout: Duration::from_secs(5),
            },
            rx,
            |h: Host| async move {
                if h.name == "q0" {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                HostResult {
                    name: h.name.clone(),
                    state: HostState::Healthy,
                    snapshot: None,
                    error: None,
                }
            },
        )
        .await;
        // q0 finishes first (5ms < the 20ms cancel); the rest queue behind the
        // cap and see the flip before their turn.
        assert_eq!(report.count(HostState::Healthy), 1);
        assert_eq!(report.count(HostState::Cancelled), 3);
    }

    // --- target selection ------------------------------------------------------

    #[tokio::test(start_paused = true)]
    async fn only_requested_hosts_are_reported() {
        let report = scan(
            vec![host("keep-1"), host("keep-2")],
            &FleetOptions::default(),
            quiet_watch(),
            |h: Host| async move {
                HostResult {
                    name: h.name.clone(),
                    state: HostState::Healthy,
                    snapshot: None,
                    error: None,
                }
            },
        )
        .await;
        assert_eq!(names(&report), vec!["keep-1", "keep-2"]);
    }

    // --- probe parsing and state derivation ------------------------------------

    #[test]
    fn parses_a_well_formed_probe() {
        let out = "===VSK:FLEET:OS===\nPRETTY_NAME=\"Ubuntu 24.04\"\n6.8.0\n\
                   ===VSK:FLEET:UPTIME===\n 12:00:00 up 3 days,  2:00,  1 user\n\
                   ===VSK:FLEET:CPU===\n%Cpu(s):  2.3 us,  0.7 sy,  0.0 ni, 96.7 id,  0.0 wa,  0.0 hi,  0.0 si,  0.0 st\n\
                   ===VSK:FLEET:MEM===\nMem:  16000000 4000000 12000000\n\
                   ===VSK:FLEET:DISK===\nFilesystem 1K-blocks Used Available Use%\n/dev/sda1 100000 40000 60000 40%\n\
                   ===VSK:FLEET:LOAD===\n0.50 0.40 0.30 1/200 1234\n\
                   ===VSK:FLEET:RUNTIMES===\ndocker\n\
                   ===VSK:FLEET:FAILED===\nbad.service\n";
        let snap = parse_fleet_output(out);
        assert!(snap.os.as_deref().unwrap().contains("Ubuntu"));
        assert!(snap.cpu_percent.is_some());
        assert_eq!(snap.disk_percent, Some(40.0));
        assert_eq!(snap.runtimes, vec!["docker".to_string()]);
        assert_eq!(snap.failed_services, vec!["bad.service".to_string()]);
        // Healthy metrics + one failed unit → Warning bump.
        assert_eq!(derive_state(&snap), HostState::Warning);
    }

    #[test]
    fn malformed_or_empty_output_degrades_to_none() {
        let snap = parse_fleet_output("garbage\nno markers here\n");
        assert!(snap.os.is_none());
        assert!(snap.cpu_percent.is_none());
        assert!(snap.failed_services.is_empty());
        assert_eq!(derive_state(&snap), HostState::Healthy);

        let truncated = "===VSK:FLEET:OS===\nUbuntu";
        let snap2 = parse_fleet_output(truncated);
        assert!(snap2.os.is_some());
    }

    #[test]
    fn critical_metric_state_wins_over_warning() {
        let snap = HealthSnapshot {
            cpu_percent: Some(70.0),  // warn band under the historic 60/85 defaults
            disk_percent: Some(97.0), // crit band
            ..HealthSnapshot::default()
        };
        assert_eq!(derive_state(&snap), HostState::Critical);
    }

    #[test]
    fn probe_script_pins_locales_and_only_reads() {
        let script = fleet_probe_script();
        assert!(script.contains("env LC_ALL=C"));
        // Read-only guarantee: no writes, deletes or service changes in the probe.
        for forbidden in ["rm ", "systemctl start", "systemctl stop", "apt ", "dd "] {
            assert!(
                !script.contains(forbidden),
                "probe must stay read-only, found {forbidden:?}"
            );
        }
    }
}
