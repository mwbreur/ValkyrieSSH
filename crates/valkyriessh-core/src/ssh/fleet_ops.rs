//! Approved multi-host operations (#222 — F3 of #189).
//!
//! The **only state-changing** fleet surface: it runs a saved snippet's command
//! across an explicitly selected host set, and only after explicit user
//! approval. It deliberately mirrors the read-only scan engine in
//! [`super::fleet`]:
//!
//! - bounded concurrency + per-host timeout ([`FleetOpOptions`] defaults mirror
//!   [`super::fleet::FleetOptions`]: 8 hosts, 30 s);
//! - isolated failures — one host's error, panic or timeout never blocks the
//!   fleet; every requested host gets exactly one row, in request order;
//! - per-host streamed results via [`FleetOpEvent::HostFinished`];
//! - cancellation mid-run that REPORTS which hosts completed and which were
//!   cancelled (F1 semantics — nothing is silently dropped; a cancelled host
//!   keeps the partial output its stream had produced);
//! - approval enforcement BEFORE anything connects: unapproved operations and
//!   risky snippets without the stronger confirmation are refused with a typed
//!   [`MultiHostPolicyError`]. Risky (destructive/privileged) snippets can
//!   never auto-run.
//!
//! Read-only health checks stay on the scan path ([`super::fleet`]), and hosts
//! marked read-only are refused outright here — the two surfaces remain
//! distinct by construction. Persisted history of these operations lives in
//! [`crate::fleet_history`] (redacted, allowlisted) and is deliberately kept
//! out of the [`crate::ai`] paths: fleet data never reaches the assistant
//! unless explicitly requested.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, watch};

use crate::config::snippets::SnippetRisk;
use crate::ssh::client::{check_fleet_op_approval, FleetOpApproval, Host, MultiHostPolicyError};
use crate::ssh::fleet::cancel_fired;
use crate::ssh::session::SshSession;

/// Bounded fan-out + per-host timeout for fleet operations. Defaults mirror
/// [`super::fleet::FleetOptions`] (8 concurrent hosts, 30 s per host).
#[derive(Debug, Clone)]
pub struct FleetOpOptions {
    pub max_concurrent: usize,
    pub per_host_timeout: Duration,
}

impl Default for FleetOpOptions {
    fn default() -> Self {
        Self {
            max_concurrent: 8,
            per_host_timeout: Duration::from_secs(30),
        }
    }
}

/// Outcome for exactly one host in an operation run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpOutcome {
    /// The command ran to completion on the host.
    Completed,
    /// Connection, execution, timeout or remote failure — isolated per host.
    Failed,
    /// Cancelled mid-run (before completion); partial output is preserved when
    /// the stream had produced any. Never silently dropped.
    Cancelled,
}

/// Result for one host — an operation always reports one row per requested
/// host, in request order, even when that host panicked or timed out.
#[derive(Debug, Clone)]
pub struct HostOpResult {
    pub name: String,
    pub outcome: OpOutcome,
    /// Collected stdout (partial when cancelled). Redaction happens before
    /// anything is persisted — see [`crate::fleet_history`].
    pub output: String,
    pub exit_status: Option<u32>,
    pub error: Option<String>,
}

/// The full operation outcome. `elapsed` is wall time for the whole run;
/// `results` holds one row per requested host, in request order.
#[derive(Debug, Clone)]
pub struct FleetOpReport {
    pub elapsed: Duration,
    pub results: Vec<HostOpResult>,
}

impl FleetOpReport {
    pub fn count(&self, outcome: OpOutcome) -> usize {
        self.results.iter().filter(|r| r.outcome == outcome).count()
    }

    /// Names of hosts whose command ran to completion — the "completed" half
    /// of the cancellation report.
    pub fn completed_hosts(&self) -> Vec<String> {
        self.names_with(OpOutcome::Completed)
    }

    /// Names of hosts that were cancelled before completing — the other half;
    /// nothing is silently dropped.
    pub fn cancelled_hosts(&self) -> Vec<String> {
        self.names_with(OpOutcome::Cancelled)
    }

    fn names_with(&self, outcome: OpOutcome) -> Vec<String> {
        self.results
            .iter()
            .filter(|r| r.outcome == outcome)
            .map(|r| r.name.clone())
            .collect()
    }
}

/// Streamed per-host events emitted while an operation runs.
#[derive(Debug, Clone)]
pub enum FleetOpEvent {
    /// One host finished (completed, failed or cancelled) — streamed as it
    /// happens so the UI can update without waiting for the whole fleet.
    HostFinished(HostOpResult),
    /// The whole operation is done; `report` mirrors the collected rows in
    /// request order. Always emitted last, even after cancellation.
    Done(FleetOpReport),
}

/// Runs `command` on every host in `hosts` after enforcing approval (#222).
/// No external cancel handle on this path; use [`run_fleet_op_with`] or
/// [`run_fleet_op_streaming`] when the caller owns cancellation.
pub async fn run_fleet_op(
    hosts: &[Host],
    command: &str,
    risk: SnippetRisk,
    approval: &FleetOpApproval,
    opts: &FleetOpOptions,
) -> Result<FleetOpReport, MultiHostPolicyError> {
    let (tx, rx) = watch::channel(false);
    drop(tx); // nothing can ever fire it; kept for signature parity
    op(hosts.to_vec(), command, risk, approval, opts, rx).await
}

/// Same as [`run_fleet_op`] with an external cancel signal: flip the watched
/// bool to `true` and every host that has not completed reports
/// [`OpOutcome::Cancelled`] — including ones whose command is already in
/// flight (their session is dropped, partial output preserved). Hosts that
/// finished before the cancel keep their real outcome. The final report always
/// lists every requested host — nothing is silently dropped.
pub async fn run_fleet_op_with(
    hosts: &[Host],
    command: &str,
    risk: SnippetRisk,
    approval: &FleetOpApproval,
    opts: &FleetOpOptions,
    cancel: watch::Receiver<bool>,
) -> Result<FleetOpReport, MultiHostPolicyError> {
    op(hosts.to_vec(), command, risk, approval, opts, cancel).await
}

/// Streaming variant: enforces approval first (denial never connects), then
/// spawns the operation and returns the event receiver plus the task producing
/// the final report. Drain `rx` for per-host streamed results; await `handle`
/// for the ordered [`FleetOpReport`].
pub async fn run_fleet_op_streaming(
    hosts: &[Host],
    command: &str,
    risk: SnippetRisk,
    approval: &FleetOpApproval,
    opts: &FleetOpOptions,
    cancel: watch::Receiver<bool>,
) -> Result<
    (
        mpsc::Receiver<FleetOpEvent>,
        tokio::task::JoinHandle<FleetOpReport>,
    ),
    MultiHostPolicyError,
> {
    // Enforce approval before anything else — a denied op never connects.
    check_fleet_op_approval(hosts, risk, approval, command)?;

    let (tx, rx) = mpsc::channel(hosts.len().max(1) + 1);
    let opts = opts.clone();
    let hosts = hosts.to_vec();
    let command = command.to_string();

    let handle = tokio::spawn(async move {
        // Cooperative-stop flag for in-flight exec streams: flipping the watch
        // sets it so sshd propagates SIGHUP to the remote process instead of
        // leaving half-done work behind. The bridge task terminates when the
        // sender is gone, so the no-cancel path never leaks it.
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let bridge_rx = cancel.clone();
        let bridge_flag = Arc::clone(&cancel_flag);
        tokio::spawn(async move {
            cancel_bridge(&bridge_rx, bridge_flag).await;
        });

        op_run(hosts, &opts, cancel, Some(tx), move |host: Host| {
            let cmd = command.clone();
            let flag = Arc::clone(&cancel_flag);
            async move { exec_on_host(host, &cmd, flag).await }
        })
        .await
    });
    Ok((rx, handle))
}

// ---------------------------------------------------------------------------
// Orchestration (generic over the per-host worker so tests need no SSH server)
// ---------------------------------------------------------------------------

async fn op(
    hosts: Vec<Host>,
    command: &str,
    risk: SnippetRisk,
    approval: &FleetOpApproval,
    opts: &FleetOpOptions,
    cancel: watch::Receiver<bool>,
) -> Result<FleetOpReport, MultiHostPolicyError> {
    // Approval enforcement happens BEFORE any connection is opened.
    check_fleet_op_approval(&hosts, risk, approval, command)?;

    let (tx, rx_events) = mpsc::channel(1);
    drop(rx_events); // no streaming consumer on this path; sends are best-effort

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let bridge_rx = cancel.clone();
    let bridge_flag = Arc::clone(&cancel_flag);
    tokio::spawn(async move {
        cancel_bridge(&bridge_rx, bridge_flag).await;
    });

    // Own the command so the worker closure is 'static (the orchestrator may
    // outlive this call's borrows via the spawned tasks).
    let command = command.to_string();
    Ok(op_run(hosts, opts, cancel, Some(tx), move |host: Host| {
        let cmd = command.clone();
        let flag = Arc::clone(&cancel_flag);
        async move { exec_on_host(host, &cmd, flag).await }
    })
    .await)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn op_run<F, Fut>(
    hosts: Vec<Host>,
    opts: &FleetOpOptions,
    cancel: watch::Receiver<bool>,
    events: Option<mpsc::Sender<FleetOpEvent>>,
    worker: F,
) -> FleetOpReport
where
    F: Fn(Host) -> Fut + Clone + Send + 'static,
    Fut: std::future::Future<Output = HostOpResult> + Send,
{
    let started = Instant::now();
    let sem = Arc::new(tokio::sync::Semaphore::new(opts.max_concurrent.max(1)));
    // Each handle carries its slot's host name (#254): a panicked worker's
    // JoinError carries no identity, so the fallback row needs it out-of-band.
    let mut handles: Vec<(String, tokio::task::JoinHandle<HostOpResult>)> =
        Vec::with_capacity(hosts.len());

    for host in hosts {
        let slot_name = host.name.clone();
        let sem = Arc::clone(&sem);
        let worker = worker.clone();
        let cancel = cancel.clone();
        let events = events.clone();
        let timeout = opts.per_host_timeout;
        handles.push((
            slot_name,
            tokio::spawn(async move {
                let name = host.name.clone();

                // Wait for a concurrency slot, honouring cancellation while queued.
                // `biased` polls the cancel branch first: a fired cancel
                // deterministically beats a free permit instead of racing select!'s
                // random order (same fix as the scan engine, PR #219).
                let permit = tokio::select! {
                    biased;
                    _ = cancel_fired(&cancel) => None,
                    acquired = sem.clone().acquire_owned() => acquired.ok(),
                };
                let Some(_permit) = permit else {
                    let result = cancelled_result(&name);
                    emit(&events, result.clone()).await;
                    return result;
                };

                // Run with a hard per-host timeout; cancellation drops the session.
                let result = tokio::select! {
                    biased;
                    _ = cancel_fired(&cancel) => cancelled_result(&name),
                    outcome = tokio::time::timeout(timeout, worker(host)) => match outcome {
                        Ok(result) => result,
                        Err(_) => HostOpResult {
                            name,
                            outcome: OpOutcome::Failed,
                            output: String::new(),
                            exit_status: None,
                            error: Some(format!(
                                "no answer within {}s",
                                timeout.as_secs()
                            )),
                        },
                    },
                };
                emit(&events, result.clone()).await;
                result
            }),
        ));
    }

    let mut results = Vec::with_capacity(handles.len());
    for (name, handle) in handles {
        match handle.await {
            Ok(result) => results.push(result),
            // A panicked worker must not sink the operation (failure isolation).
            // The slot name rode alongside the handle, so the fallback row —
            // and the streamed event — identify the affected host (#254).
            Err(join_err) => {
                let result = HostOpResult {
                    name,
                    outcome: OpOutcome::Failed,
                    output: String::new(),
                    exit_status: None,
                    error: Some(format!("op task failed: {join_err}")),
                };
                emit(&events, result.clone()).await;
                results.push(result);
            }
        }
    }

    let report = FleetOpReport {
        elapsed: started.elapsed(),
        results,
    };
    if let Some(tx) = &events {
        let _ = tx.send(FleetOpEvent::Done(report.clone())).await;
    }
    report
}

async fn emit(events: &Option<mpsc::Sender<FleetOpEvent>>, result: HostOpResult) {
    if let Some(tx) = events {
        let _ = tx.send(FleetOpEvent::HostFinished(result)).await;
    }
}

fn cancelled_result(name: &str) -> HostOpResult {
    HostOpResult {
        name: name.to_string(),
        outcome: OpOutcome::Cancelled,
        output: String::new(),
        exit_status: None,
        error: None,
    }
}

fn failed_result(name: &str, error: String) -> HostOpResult {
    HostOpResult {
        name: name.to_string(),
        outcome: OpOutcome::Failed,
        output: String::new(),
        exit_status: None,
        error: Some(error),
    }
}

/// Sets `flag` once the watched cancel fires. Unlike [`cancel_fired`] (which
/// parks forever when no sender remains), this terminates on disconnect — so
/// the bridge task never leaks on the no-cancel path.
async fn cancel_bridge(rx: &watch::Receiver<bool>, flag: Arc<AtomicBool>) {
    let mut rx = rx.clone();
    loop {
        if *rx.borrow_and_update() {
            flag.store(true, Ordering::SeqCst);
            return;
        }
        if rx.changed().await.is_err() {
            // Sender gone — no cancel can ever fire.
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Real SSH execution
// ---------------------------------------------------------------------------

/// Opens a fresh session, streams `command` to completion (or until the cancel
/// flag stops it), and maps the outcome onto [`OpOutcome`]. Every failure mode
/// is isolated to this host: connection errors, exec/read errors, timeouts
/// (applied by the orchestrator) and non-zero exit statuses all become a
/// `Failed` row; a cooperative stop becomes `Cancelled` with the partial
/// output preserved.
async fn exec_on_host(host: Host, command: &str, cancel: Arc<AtomicBool>) -> HostOpResult {
    let name = host.name.clone();
    let session = match SshSession::connect(&host).await {
        Ok(session) => session,
        Err(e) => return failed_result(&name, format!("connection failed: {e}")),
    };

    // Per-line delivery is intentionally unused here: the fleet screen renders
    // per-host results as they finish (HostFinished events); stdout is
    // collected in the StreamOutcome. Cancellation stays cooperative through
    // `cancel` — a stop is a normal outcome, not an error.
    let outcome = session.exec_stream(command, cancel, |_| {}).await;
    let _ = session.disconnect().await;

    match outcome {
        Err(e) => failed_result(&name, e.to_string()),
        Ok(stream) if stream.stopped => HostOpResult {
            name,
            outcome: OpOutcome::Cancelled,
            output: stream.stdout, // partial output preserved — never dropped
            exit_status: stream.exit_status,
            error: None,
        },
        Ok(stream) => match stream.exit_status {
            None | Some(0) => HostOpResult {
                name,
                outcome: OpOutcome::Completed,
                output: stream.stdout,
                exit_status: stream.exit_status,
                error: None,
            },
            Some(code) => HostOpResult {
                name,
                outcome: OpOutcome::Failed,
                output: stream.stdout,
                exit_status: stream.exit_status,
                error: Some(format!("remote command exited with status {code}")),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str) -> Host {
        Host {
            name: name.to_string(),
            ..Host::default()
        }
    }

    fn completed(h: &Host, output: &str) -> HostOpResult {
        HostOpResult {
            name: h.name.clone(),
            outcome: OpOutcome::Completed,
            output: output.to_string(),
            exit_status: Some(0),
            error: None,
        }
    }

    /// A watch that can never fire (sender dropped) — mirrors the scan tests.
    fn quiet_watch() -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        drop(tx);
        rx
    }

    // --- happy path + streaming ---------------------------------------------

    #[tokio::test(start_paused = true)]
    async fn every_host_reports_in_request_order_with_streamed_events() {
        let hosts = vec![host("a"), host("b"), host("c")];
        let (tx, mut rx) = mpsc::channel(8);
        let report = op_run(
            hosts,
            &FleetOpOptions::default(),
            quiet_watch(),
            Some(tx),
            |h: Host| async move { completed(&h, &format!("out of {}", h.name)) },
        )
        .await;

        let names: Vec<&str> = report.results.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(report.count(OpOutcome::Completed), 3);

        // Streamed: one HostFinished per host, then Done last.
        let mut finished = 0;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                FleetOpEvent::HostFinished(_) => finished += 1,
                FleetOpEvent::Done(_) => break,
            }
        }
        assert_eq!(finished, 3);
    }

    // --- failure isolation ----------------------------------------------------

    #[tokio::test(start_paused = true)]
    async fn one_failing_host_never_blocks_the_others() {
        let hosts = vec![host("ok-1"), host("bad"), host("ok-2")];
        let report = op_run(
            hosts,
            &FleetOpOptions::default(),
            quiet_watch(),
            None,
            |h: Host| async move {
                if h.name == "bad" {
                    failed_result(&h.name, "command exploded".into())
                } else {
                    completed(&h, "")
                }
            },
        )
        .await;

        assert_eq!(report.count(OpOutcome::Completed), 2);
        let bad = report
            .results
            .iter()
            .find(|r| r.name == "bad")
            .expect("bad row");
        assert_eq!(bad.outcome, OpOutcome::Failed);
        assert_eq!(bad.error.as_deref(), Some("command exploded"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_panicking_host_is_reported_not_silent() {
        let hosts = vec![host("boom"), host("fine")];
        let report = op_run(
            hosts,
            &FleetOpOptions::default(),
            quiet_watch(),
            None,
            |h: Host| async move {
                if h.name == "boom" {
                    panic!("worker exploded");
                }
                completed(&h, "ok")
            },
        )
        .await;

        assert_eq!(report.results.len(), 2);
        // #254: exactly one failed row, attributed to the panicking host —
        // an empty-name fallback used to break attribution.
        let boom = report
            .results
            .iter()
            .find(|r| r.outcome == OpOutcome::Failed)
            .expect("the panicked host still gets a row");
        assert_eq!(boom.name, "boom");
        assert!(
            boom.error
                .as_ref()
                .is_some_and(|e| e.contains("op task failed")),
            "failure reads as a task failure: {:?}",
            boom.error
        );
        assert_eq!(report.count(OpOutcome::Completed), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn per_host_timeout_fails_only_that_host() {
        let hosts = vec![host("slow"), host("fast")];
        let opts = FleetOpOptions {
            max_concurrent: 2,
            per_host_timeout: Duration::from_secs(5),
        };
        let report = op_run(hosts, &opts, quiet_watch(), None, |h: Host| async move {
            if h.name == "slow" {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
            completed(&h, "done")
        })
        .await;

        let slow = report
            .results
            .iter()
            .find(|r| r.name == "slow")
            .expect("slow row");
        assert_eq!(slow.outcome, OpOutcome::Failed);
        assert!(slow
            .error
            .as_deref()
            .is_some_and(|e| e.contains("no answer within 5s")));
        assert_eq!(report.count(OpOutcome::Completed), 1);
    }

    // --- cancellation reports partial completion ------------------------------

    #[tokio::test(start_paused = true)]
    async fn cancel_before_run_cancels_every_host_no_silent_drops() {
        let hosts: Vec<Host> = (0..3).map(|i| host(&format!("x{i}"))).collect();
        let (tx, rx) = watch::channel(false);
        tx.send(true).unwrap();
        let report = op_run(
            hosts,
            &FleetOpOptions::default(),
            rx,
            None,
            |_h: Host| async move {
                panic!("must not run once cancelled");
            },
        )
        .await;

        assert_eq!(report.count(OpOutcome::Cancelled), 3);
        assert_eq!(report.results.len(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn cancellation_reports_which_hosts_completed() {
        let hosts: Vec<Host> = (0..4).map(|i| host(&format!("q{i}"))).collect();
        let (tx, rx) = watch::channel(false);
        let fire = tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = fire.send(true);
        });
        let report = op_run(
            hosts,
            &FleetOpOptions {
                max_concurrent: 1,
                per_host_timeout: Duration::from_secs(5),
            },
            rx,
            None,
            |h: Host| async move {
                if h.name == "q0" {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                } else {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                completed(&h, "ran")
            },
        )
        .await;

        // q0 finishes first (5 ms < the 20 ms cancel); the rest queue behind
        // the cap and see the flip before their turn.
        assert_eq!(report.count(OpOutcome::Completed), 1);
        assert_eq!(report.count(OpOutcome::Cancelled), 3);
        assert_eq!(report.completed_hosts(), vec!["q0".to_string()]);
        assert_eq!(report.cancelled_hosts().len(), 3);
    }

    // --- approval enforcement (denial paths never connect) ---------------------

    #[tokio::test]
    async fn unapproved_operations_are_denied_before_connecting() {
        let err = run_fleet_op(
            &[host("dev-1")],
            "uptime",
            SnippetRisk::Low,
            &FleetOpApproval::default(),
            &FleetOpOptions::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, MultiHostPolicyError::ApprovalRequired(_)));
    }

    #[tokio::test]
    async fn risky_operations_need_the_stronger_confirmation_even_when_approved() {
        let err = run_fleet_op(
            &[host("dev-1")],
            "rm -rf /data",
            SnippetRisk::Destructive,
            &FleetOpApproval {
                approved: true,
                risk_confirmed: false,
            },
            &FleetOpOptions::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(
            err,
            MultiHostPolicyError::RiskyConfirmationRequired(_)
        ));
    }

    #[tokio::test]
    async fn read_only_hosts_refuse_operations_even_with_full_approval() {
        let ro = Host {
            name: "ro-1".into(),
            read_only: true,
            ..Host::default()
        };
        let err = run_fleet_op(
            std::slice::from_ref(&ro),
            "df -h",
            SnippetRisk::Low,
            &FleetOpApproval {
                approved: true,
                risk_confirmed: true,
            },
            &FleetOpOptions::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, MultiHostPolicyError::ReadOnlyHosts(_)));
    }
}
