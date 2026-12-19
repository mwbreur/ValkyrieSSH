//! Fleet health matrix screen logic (#220 — F1 of #189).
//!
//! Manual-run only, per the design doc's decision: a scan starts on an
//! explicit key press over the hosts currently in scope (dashboard tag filter
//! included), and can be cancelled in flight. Cancellation goes through a
//! `watch` channel that the engine turns into [`HostState::Cancelled`] for
//! every host that had not reported yet — nothing is silently dropped.

use std::sync::Arc;

use tokio::sync::watch;
use valkyriessh_core::ssh::client::Host;
use valkyriessh_core::ssh::fleet::{run_fleet_scan_with, FleetOptions};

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
}
