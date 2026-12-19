//! Fleet health matrix screen logic (#220 — F1 of #189).
//!
//! Manual-run only, per the design doc's decision: a scan starts on an
//! explicit key press over the hosts currently in scope (dashboard tag filter
//! included), and can be cancelled in flight. Cancellation goes through a
//! `watch` channel that the engine turns into [`HostState::Cancelled`] for
//! every host that had not reported yet — nothing is silently dropped.

use std::sync::Arc;

use tokio::sync::watch;
use valkyriessh_core::config::snippets::{Snippet, SnippetRisk};
use valkyriessh_core::ssh::client::Host;
use valkyriessh_core::ssh::client::{check_fleet_op_approval, FleetOpApproval};
use valkyriessh_core::ssh::fleet::{run_fleet_scan_with, FleetOptions};
use valkyriessh_core::ssh::fleet_ops::{
    run_fleet_op_with, FleetOpOptions, FleetOpReport, OpOutcome,
};

use super::App;

/// UI state for the fleet screen (main thread only, like every `*View`).
#[derive(Debug, Default)]
pub struct FleetView {
    /// Selected row within the last report. Clamped at render time so a
    /// shorter new report can never leave the selection out of bounds.
    pub selected: usize,
    /// Whether the per-host drill-down pane is open (Enter toggles it).
    pub detail_open: bool,
    /// Live cancel handle for an in-flight scan; `None` while idle.
    pub cancel_tx: Option<watch::Sender<bool>>,
    /// Preview→confirm popup for a fleet operation (#222); `None` when closed.
    pub op_preview: Option<FleetOpPreview>,
    /// Live cancel handle for an in-flight operation; `None` while idle.
    pub op_cancel_tx: Option<watch::Sender<bool>>,
}

/// The hosts a fleet scan would cover right now: everything the dashboard's
/// tag filter shows (`None` = all saved hosts). Mirrors the dashboard's
/// exact-match tag rule so the scanned scope is always the visible one.
pub fn fleet_targets(hosts: &[Host], tag_filter: Option<&str>) -> Vec<Host> {
    match tag_filter {
        Some(tag) => hosts
            .iter()
            .filter(|h| h.tags.contains(&tag.to_string()))
            .cloned()
            .collect(),
        None => hosts.to_vec(),
    }
}

/// One snippet as it appears in the fleet-op preview (#222): a frozen copy of
/// exactly what would run, so cycling entries inside the popup never re-reads
/// or mutates application state.
#[derive(Debug, Clone)]
pub struct OpPreviewEntry {
    pub name: String,
    pub command: String,
    pub risk: SnippetRisk,
}

/// Preview→confirm state for a fleet operation (#222). Lives in `FleetView`
/// (main thread only); nothing connects to any host until the user confirms.
#[derive(Debug)]
pub struct FleetOpPreview {
    /// All snippets in save order — j/k cycles through them inside the popup.
    pub entries: Vec<OpPreviewEntry>,
    /// Index of the entry currently being previewed.
    pub selected: usize,
    /// Set once the user acknowledged a risky snippet's stronger warning;
    /// cleared whenever they switch entries so each risky snippet needs its
    /// own second confirmation.
    pub risk_acknowledged: bool,
}

/// Freeze the saved snippets into preview entries (#222). Pure so the popup
/// content is testable without an `App` or a background task.
pub fn preview_entries(snippets: &[Snippet]) -> Vec<OpPreviewEntry> {
    snippets
        .iter()
        .map(|s| OpPreviewEntry {
            name: s.name.clone(),
            command: s.command.clone(),
            risk: s.risk_level(),
        })
        .collect()
}

/// The stronger second confirmation a risky snippet requires before running
/// (#222): true while the entry is risky and the user has not yet acknowledged
/// it. Low/Normal snippets confirm with a single press.
pub fn op_needs_stronger_confirm(risk: SnippetRisk, acknowledged: bool) -> bool {
    risk.is_risky() && !acknowledged
}

/// Counts plus per-host (name, output) pairs from a finished report, ready for
/// the redacted history file (#222). Output is capped per host so one chatty
/// command cannot bloat the log; nothing else about the command line or hosts
/// beyond names and outputs is stored.
pub fn history_summary_from(
    report: &FleetOpReport,
) -> (usize, usize, usize, Vec<(String, String)>) {
    let completed = report.count(OpOutcome::Completed);
    let failed = report.count(OpOutcome::Failed);
    let cancelled = report.count(OpOutcome::Cancelled);
    const MAX_OUTPUT_CHARS: usize = 2_000;
    let outputs = report
        .results
        .iter()
        .map(|r| {
            let text: String = r.output.chars().take(MAX_OUTPUT_CHARS).collect();
            (r.name.clone(), text)
        })
        .collect();
    (completed, failed, cancelled, outputs)
}

impl App {
    /// Start a manual fleet scan over the current host scope (#220). The
    /// engine call runs in a background task; results land in
    /// `AppState.fleet_report` for the UI to render.
    pub(crate) async fn start_fleet_scan(&mut self) {
        let hosts = {
            let state = self.state.read().await;
            fleet_targets(&state.hosts, self.view.host_list.tag_filter.as_deref())
        };
        if hosts.is_empty() {
            self.view.status_message = Some("No saved hosts in scope to scan".to_string());
            return;
        }

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.view.fleet_view.cancel_tx = Some(cancel_tx);
        self.view.fleet_view.selected = 0;
        self.view.fleet_view.detail_open = false;
        {
            let mut state = self.state.write().await;
            state.fleet_running = true;
        }

        let state = Arc::clone(&self.state);
        let scope_count = hosts.len();
        tokio::spawn(async move {
            let report = run_fleet_scan_with(&hosts, &FleetOptions::default(), cancel_rx).await;
            let checked_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let mut guard = state.write().await;
            guard.fleet_report = Some(report);
            guard.fleet_checked_at = Some(checked_at);
            guard.fleet_running = false;
        });

        self.view.status_message = Some(format!(
            "Scanning {} host{}… (x to cancel)",
            scope_count,
            if scope_count == 1 { "" } else { "s" }
        ));
    }

    /// Signal an in-flight scan to stop. Hosts that had not reported yet come
    /// back as `HostState::Cancelled` instead of being dropped. No-op while
    /// idle (the sender is taken, so a stray `x` cannot cancel a future run).
    pub(crate) fn cancel_fleet_scan(&mut self) {
        if let Some(tx) = self.view.fleet_view.cancel_tx.take() {
            let _ = tx.send(true);
            self.view.status_message = Some("Cancelling fleet scan…".to_string());
        }
    }

    /// Open the fleet-op preview popup over the saved snippets (#222). Opens
    /// on the snippet currently selected on the Snippets screen (first entry
    /// when nothing was selected). Nothing is sent anywhere — this only builds
    /// the popup content.
    pub(crate) async fn open_fleet_op_preview(&mut self) {
        let entries = {
            let state = self.state.read().await;
            preview_entries(&state.snippets)
        };
        if entries.is_empty() {
            self.view.status_message =
                Some("No saved snippets yet — add one on the Snippets screen".to_string());
            return;
        }
        let selected = self
            .view
            .snippets_view
            .selected_snippet_idx()
            .unwrap_or(0)
            .min(entries.len() - 1);
        self.view.fleet_view.op_preview = Some(FleetOpPreview {
            entries,
            selected,
            risk_acknowledged: false,
        });
    }

    /// Run the previewed snippet on every host in scope (#222). The popup has
    /// already gated risky snippets with the stronger confirmation; approval is
    /// re-checked here as defence in depth, then the engine runs in a background
    /// task. Results land in `AppState.fleet_op_report` and — when enabled —
    /// into the redacted history file via [`crate::fleet_history`].
    pub(crate) async fn confirm_fleet_op(&mut self) {
        let (command, risk, name) = match self.view.fleet_view.op_preview.as_ref() {
            None => return,
            Some(preview) => match preview.entries.get(preview.selected) {
                Some(entry) => (entry.command.clone(), entry.risk, entry.name.clone()),
                None => {
                    self.view.fleet_view.op_preview = None;
                    return;
                }
            },
        };

        let hosts = {
            let state = self.state.read().await;
            fleet_targets(&state.hosts, self.view.host_list.tag_filter.as_deref())
        };
        if hosts.is_empty() {
            self.view.status_message = Some("No saved hosts in scope to run on".to_string());
            self.view.fleet_view.op_preview = None;
            return;
        }

        let history_enabled = self.config.general.fleet_history_enabled;
        let approval = FleetOpApproval {
            approved: true,
            // Reaching this point means the user confirmed — for a risky
            // snippet that confirmation included the stronger second press.
            risk_confirmed: risk.is_risky(),
        };
        if let Err(err) = check_fleet_op_approval(&hosts, risk, &approval, &command) {
            self.view.status_message = Some(format!("Fleet operation blocked: {err}"));
            self.view.fleet_view.op_preview = None;
            return;
        }

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.view.fleet_view.op_cancel_tx = Some(cancel_tx);
        self.view.fleet_view.op_preview = None;

        let state = Arc::clone(&self.state);
        let scope_count = hosts.len();
        // The outer `name` stays on the main thread for the status line below.
        let history_label = name.clone();
        tokio::spawn(async move {
            match run_fleet_op_with(
                &hosts,
                &command,
                risk,
                &approval,
                &FleetOpOptions::default(),
                cancel_rx,
            )
            .await
            {
                Ok(report) => {
                    let (completed, failed, cancelled, outputs) = history_summary_from(&report);
                    if history_enabled {
                        // M1's redacted allowlist: label, host names and the
                        // counts above — never command lines, addresses or
                        // full output beyond the per-host cap.
                        let names: Vec<String> =
                            report.results.iter().map(|r| r.name.clone()).collect();
                        valkyriessh_core::fleet_history::record_fleet_op(
                            history_enabled,
                            &history_label,
                            &names,
                            completed,
                            failed,
                            cancelled,
                            &outputs,
                        );
                    }
                    let mut guard = state.write().await;
                    guard.fleet_op_report = Some(report);
                    guard.fleet_op_label = Some(history_label);
                }
                Err(_) => {
                    // The synchronous check above already enforces the policy
                    // with identical inputs, so this arm only fires on a race.
                    // Leaving the previous state visible beats half-reporting.
                }
            }
        });

        self.view.status_message = Some(format!(
            "Running '{}' on {} host{}… (x to cancel)",
            name,
            scope_count,
            if scope_count == 1 { "" } else { "s" }
        ));
    }

    /// Signal an in-flight operation to stop (#222). Hosts that had not
    /// finished come back as `OpOutcome::Cancelled`; partial output is kept,
    /// never silently dropped. No-op while idle.
    pub(crate) fn cancel_fleet_op(&mut self) {
        if let Some(tx) = self.view.fleet_view.op_cancel_tx.take() {
            let _ = tx.send(true);
            self.view.status_message = Some("Cancelling fleet operation…".to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str, tags: &[&str]) -> Host {
        Host {
            name: name.to_string(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn no_filter_covers_every_saved_host() {
        let hosts = [host("a", &[]), host("b", &["prod"])];
        assert_eq!(fleet_targets(&hosts, None).len(), 2);
    }

    #[test]
    fn tag_filter_scopes_to_matching_hosts_only() {
        let hosts = [
            host("a", &[]),
            host("b", &["prod"]),
            host("c", &["prod", "eu"]),
        ];
        let scoped = fleet_targets(&hosts, Some("prod"));
        assert_eq!(scoped.len(), 2);
        assert!(scoped.iter().all(|h| h.tags.contains(&"prod".to_string())));
    }

    #[test]
    fn unknown_tag_yields_empty_scope() {
        let hosts = [host("a", &["prod"])];
        assert!(fleet_targets(&hosts, Some("nope")).is_empty());
    }

    fn snippet(name: &str, risk: Option<SnippetRisk>) -> Snippet {
        Snippet {
            name: name.to_string(),
            command: format!("echo {name}"),
            scope: valkyriessh_core::config::snippets::SnippetScope::Global,
            host: None,
            tags: None,
            params: None,
            risk,
        }
    }

    #[test]
    fn preview_entries_freeze_name_command_and_risk_in_order() {
        let snippets = [
            snippet("uptime", None),
            snippet("reboot", Some(SnippetRisk::Privileged)),
        ];
        let entries = preview_entries(&snippets);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "uptime");
        assert_eq!(entries[0].command, "echo uptime");
        // Legacy entries without an explicit classification are unclassified
        // and must use the stronger confirmation path.
        assert_eq!(entries[0].risk, SnippetRisk::Unclassified);
        assert!(entries[0].risk.is_risky());
        assert!(entries[1].risk.is_risky());
    }

    #[test]
    fn risky_entries_need_the_second_confirmation_until_acknowledged() {
        // Low/Normal confirm in one press, acknowledged or not.
        assert!(!op_needs_stronger_confirm(SnippetRisk::Low, false));
        assert!(!op_needs_stronger_confirm(SnippetRisk::Normal, false));
        // Risky ones: first press acknowledges, second confirms.
        assert!(op_needs_stronger_confirm(SnippetRisk::Destructive, false));
        assert!(op_needs_stronger_confirm(SnippetRisk::Privileged, false));
        assert!(!op_needs_stronger_confirm(SnippetRisk::Privileged, true));
    }

    #[test]
    fn history_summary_counts_outcomes_and_caps_output() {
        let report = FleetOpReport {
            elapsed: std::time::Duration::from_millis(50),
            results: vec![
                valkyriessh_core::ssh::fleet_ops::HostOpResult {
                    name: "a".to_string(),
                    outcome: OpOutcome::Completed,
                    output: "x".repeat(3_000),
                    exit_status: Some(0),
                    error: None,
                },
                valkyriessh_core::ssh::fleet_ops::HostOpResult {
                    name: "b".to_string(),
                    outcome: OpOutcome::Failed,
                    output: String::new(),
                    exit_status: None,
                    error: Some("timeout".to_string()),
                },
                valkyriessh_core::ssh::fleet_ops::HostOpResult {
                    name: "c".to_string(),
                    outcome: OpOutcome::Cancelled,
                    output: "partial".to_string(),
                    exit_status: None,
                    error: None,
                },
            ],
        };
        let (completed, failed, cancelled, outputs) = history_summary_from(&report);
        assert_eq!((completed, failed, cancelled), (1, 1, 1));
        assert_eq!(outputs.len(), 3);
        // One chatty host cannot bloat the log past the cap.
        assert_eq!(outputs[0].1.chars().count(), 2_000);
        assert_eq!(outputs[2].1, "partial");
    }
}
