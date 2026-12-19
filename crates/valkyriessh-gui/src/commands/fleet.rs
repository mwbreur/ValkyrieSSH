//! Fleet health matrix (#221 — F2 of #189): a manual, read-only scan over the
//! hosts currently in scope, started by one click and cancellable mid-flight.
//! Results cross IPC as camelCase DTOs over the core `FleetReport` (design doc §4).
//! Scoping mirrors the TUI (#224): no tag filter covers every saved host; otherwise
//! a host is in scope when it carries ANY of the selected tags — the dashboard's
//! exact-match chip rule, so the scanned scope is always the visible one.

use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::sync::watch;

use crate::error::CommandError;
use crate::state::GuiState;
use valkyriessh_core::ssh::client::Host;
use valkyriessh_core::ssh::fleet::{
    run_fleet_scan_with, FleetOptions, FleetReport, HealthSnapshot, HostResult, HostState,
};

/// Per-host health outcome as the UI sees it — same vocabulary as the core enum,
/// camelCase on the wire like every other DTO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum HostStateDto {
    Healthy,
    Warning,
    Critical,
    Unreachable,
    Cancelled,
}

impl From<HostState> for HostStateDto {
    fn from(state: HostState) -> Self {
        match state {
            HostState::Healthy => Self::Healthy,
            HostState::Warning => Self::Warning,
            HostState::Critical => Self::Critical,
            HostState::Unreachable => Self::Unreachable,
            HostState::Cancelled => Self::Cancelled,
        }
    }
}

/// Read-only snapshot of one host; every field degrades to `None` when the probe
/// missed a section — the frontend renders those as an em-dash, never blank.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HealthSnapshotDto {
    pub os: Option<String>,
    pub uptime: Option<String>,
    pub cpu_percent: Option<f64>,
    pub mem_percent: Option<f64>,
    pub disk_percent: Option<f64>,
    pub loadavg: Option<String>,
    /// Container runtimes found on the host (`docker`, `podman`).
    pub runtimes: Vec<String>,
    /// Failed systemd unit names; empty when none or systemd is absent.
    pub failed_services: Vec<String>,
}

impl From<&HealthSnapshot> for HealthSnapshotDto {
    fn from(s: &HealthSnapshot) -> Self {
        Self {
            os: s.os.clone(),
            uptime: s.uptime.clone(),
            cpu_percent: s.cpu_percent,
            mem_percent: s.mem_percent,
            disk_percent: s.disk_percent,
            loadavg: s.loadavg.clone(),
            runtimes: s.runtimes.clone(),
            failed_services: s.failed_services.clone(),
        }
    }
}

/// Result for exactly one host — a scan always returns one row per requested host,
/// in request order, even when that host panicked or timed out.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HostResultDto {
    pub name: String,
    pub state: HostStateDto,
    pub snapshot: Option<HealthSnapshotDto>,
    /// Set when the host could not be probed (unreachable); shown verbatim.
    pub error: Option<String>,
}

impl From<&HostResult> for HostResultDto {
    fn from(r: &HostResult) -> Self {
        Self {
            name: r.name.clone(),
            state: HostStateDto::from(r.state),
            snapshot: r.snapshot.as_ref().map(HealthSnapshotDto::from),
            error: r.error.clone(),
        }
    }
}

/// The full sweep outcome. `elapsed_ms` is wall time for the whole scan; the core's
/// `Duration` would cross IPC as a `{secs, nanos}` struct, so it is flattened here.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FleetReportDto {
    pub elapsed_ms: u64,
    pub results: Vec<HostResultDto>,
}

fn report_dto(report: FleetReport) -> FleetReportDto {
    FleetReportDto {
        elapsed_ms: u64::try_from(report.elapsed.as_millis()).unwrap_or(u64::MAX),
        results: report.results.iter().map(HostResultDto::from).collect(),
    }
}

/// The hosts a fleet scan covers right now: everything the dashboard's tag filter
/// shows (`None` or empty = all saved hosts). Generalises the TUI's single-tag rule
/// (#224) to the GUI's multi-select chips: any selected tag matches.
pub(crate) fn fleet_targets(hosts: &[Host], tag_filter: Option<&[String]>) -> Vec<Host> {
    match tag_filter {
        Some(tags) if !tags.is_empty() => hosts
            .iter()
            .filter(|h| tags.iter().any(|t| h.tags.contains(t)))
            .cloned()
            .collect(),
        _ => hosts.to_vec(),
    }
}

/// Start a manual fleet scan over the current host scope (#221). One run at a time:
/// a second click while a scan is in flight is rejected, mirroring the TUI's model.
/// Cancel via [`fleet_scan_cancel`]; unreported hosts come back `Cancelled`.
#[tauri::command]
#[specta::specta]
pub async fn fleet_scan_run(
    tag_filter: Option<Vec<String>>,
    state: State<'_, GuiState>,
) -> Result<FleetReportDto, CommandError> {
    let hosts = fleet_targets(&state.all_hosts(), tag_filter.as_deref());
    if hosts.is_empty() {
        return Err(CommandError {
            message: "no saved hosts in scope to scan".to_string(),
        });
    }

    // Single-flight guard: the cancel slot doubles as the "already running" latch.
    let cancel_rx = {
        let mut slot = state
            .fleet_cancel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_some() {
            return Err(CommandError {
                message: "a fleet scan is already running".to_string(),
            });
        }
        let (tx, rx) = watch::channel(false);
        *slot = Some(tx);
        rx
    };

    let report = run_fleet_scan_with(&hosts, &FleetOptions::default(), cancel_rx).await;

    // Release the slot once the scan settles — completed or cancelled alike. The
    // guard above guarantees no other run can hold the slot at this point.
    {
        let mut slot = state
            .fleet_cancel
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = None;
    }

    Ok(report_dto(report))
}

/// Signal an in-flight scan to stop. Hosts that had not reported yet come back as
/// `HostState::Cancelled` instead of being dropped. No-op success while idle — the
/// sender is taken, so a stray cancel can never fire against a future run.
#[tauri::command]
#[specta::specta]
pub async fn fleet_scan_cancel(state: State<'_, GuiState>) -> Result<(), CommandError> {
    let tx = state
        .fleet_cancel
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    if let Some(tx) = tx {
        let _ = tx.send(true);
    }
    Ok(())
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
        // The GUI sends the chip list verbatim; an empty selection means "no filter".
        assert_eq!(fleet_targets(&hosts, Some(&[])).len(), 2);
    }

    #[test]
    fn tag_filter_scopes_to_hosts_carrying_any_selected_tag() {
        let hosts = [
            host("a", &[]),
            host("b", &["prod"]),
            host("c", &["prod", "eu"]),
            host("d", &["dev"]),
        ];
        let scoped = fleet_targets(&hosts, Some(&["prod".to_string(), "dev".to_string()]));
        assert_eq!(scoped.len(), 3);
        let names: Vec<&str> = scoped.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["b", "c", "d"]);
    }

    #[test]
    fn unknown_tag_yields_empty_scope() {
        let hosts = [host("a", &["prod"])];
        assert!(fleet_targets(&hosts, Some(&["nope".to_string()])).is_empty());
    }

    #[test]
    fn dto_mapping_preserves_state_and_degrades_metrics() {
        let report = FleetReport {
            elapsed: std::time::Duration::from_millis(1234),
            results: vec![
                HostResult {
                    name: "up".to_string(),
                    state: HostState::Warning,
                    snapshot: Some(HealthSnapshot {
                        cpu_percent: Some(42.5),
                        mem_percent: None, // degraded section stays None -> em-dash
                        ..Default::default()
                    }),
                    error: None,
                },
                HostResult {
                    name: "gone".to_string(),
                    state: HostState::Unreachable,
                    snapshot: None,
                    error: Some("connection refused".to_string()),
                },
                HostResult {
                    name: "halted".to_string(),
                    state: HostState::Cancelled,
                    snapshot: None,
                    error: None,
                },
            ],
        };
        let dto = report_dto(report);
        assert_eq!(dto.elapsed_ms, 1234);
        assert_eq!(dto.results.len(), 3);
        assert_eq!(dto.results[0].state, HostStateDto::Warning);
        let snap = dto.results[0].snapshot.as_ref().unwrap();
        assert_eq!(snap.cpu_percent, Some(42.5));
        assert_eq!(snap.mem_percent, None);
        assert_eq!(dto.results[1].error.as_deref(), Some("connection refused"));
        // Cancelled rows keep their state verbatim — nothing is silently dropped.
        assert_eq!(dto.results[2].state, HostStateDto::Cancelled);
    }
}
