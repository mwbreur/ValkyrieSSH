//! User-triggered connection diagnostics (#105): thin, headless-safe wrappers
//! around `valkyriessh_core::diagnostics`. Nothing here schedules probes — every
//! run happens because the UI asked once. Reports cross IPC as flat camelCase
//! DTOs; failure classes travel as label + hint strings so the UI never
//! re-derives remediation text and raw error chains never reach the frontend.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::CommandError;
use crate::state::GuiState;
use valkyriessh_core::diagnostics::{DiagnosticOptions, DiagnosticReport, Stage, StageOutcome};
use valkyriessh_core::ssh::client::Host;

/// One probe's outcome as the UI wants it: a boolean verdict plus the two extra
/// shapes an outcome can carry (a classified failure, or the skip reason).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct StageOutcomeDto {
    /// True when the check passed.
    pub ok: bool,
    /// Set when the stage was skipped; why it did not apply.
    pub skipped_reason: Option<String>,
    /// Failure class label (e.g. `connection-refused`) when the check failed.
    pub failure_label: Option<String>,
    /// One-line remediation for the failure, if any.
    pub failure_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsStageDto {
    /// `dns` | `tcp` | `handshake` | `host-key` | `auth`.
    pub stage: String,
    /// Which candidate address this result is about; null for host-level stages.
    pub address: Option<String>,
    pub outcome: StageOutcomeDto,
    pub elapsed_ms: u64,
    /// Already-redacted detail line from the core classifier.
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReportDto {
    pub host_name: String,
    pub duration_ms: u64,
    /// Ordered; one group per candidate address tried.
    pub stages: Vec<DiagnosticsStageDto>,
    /// Headline verdict label when something failed; null when reachable/auth OK.
    pub verdict_label: Option<String>,
    pub verdict_hint: Option<String>,
    /// RTT this run measured (first sample); null when nothing completed.
    pub rtt_ms: Option<u32>,
    /// The shareable redacted text — safe for clipboard and issue reports.
    pub redacted_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AddressProbeDto {
    pub address: String,
    pub dns: StageOutcomeDto,
    /// Resolved public addresses as strings; safe to render.
    pub resolved: Vec<String>,
    pub tcp: StageOutcomeDto,
    pub elapsed_ms: u64,
}

fn stage_name(stage: &Stage) -> &'static str {
    match stage {
        Stage::Dns => "dns",
        Stage::Tcp => "tcp",
        Stage::Handshake => "handshake",
        Stage::HostKey => "host-key",
        Stage::Auth => "auth",
    }
}

fn outcome_dto(outcome: &StageOutcome) -> StageOutcomeDto {
    match outcome {
        StageOutcome::Ok => StageOutcomeDto {
            ok: true,
            skipped_reason: None,
            failure_label: None,
            failure_hint: None,
        },
        StageOutcome::Failed(class) => StageOutcomeDto {
            ok: false,
            skipped_reason: None,
            failure_label: Some(class.label().to_string()),
            failure_hint: Some(class.hint().to_string()),
        },
        StageOutcome::Skipped(why) => StageOutcomeDto {
            ok: false,
            skipped_reason: Some(why.clone()),
            failure_label: None,
            failure_hint: None,
        },
    }
}

fn report_dto(report: &DiagnosticReport) -> DiagnosticsReportDto {
    DiagnosticsReportDto {
        host_name: report.host_name.clone(),
        duration_ms: report.duration.as_millis() as u64,
        stages: report
            .results
            .iter()
            .map(|r| DiagnosticsStageDto {
                stage: stage_name(&r.stage).to_string(),
                address: r.address.clone(),
                outcome: outcome_dto(&r.outcome),
                elapsed_ms: r.elapsed.as_millis() as u64,
                detail: r.detail.clone(),
            })
            .collect(),
        verdict_label: report.verdict.as_ref().map(|c| c.label().to_string()),
        verdict_hint: report.verdict.as_ref().map(|c| c.hint().to_string()),
        rtt_ms: report.latency_samples.first().map(|s| s.rtt_ms),
        redacted_text: report.redacted_text(),
    }
}

fn lookup_host(state: &State<'_, GuiState>, host_name: &str) -> Result<Host, CommandError> {
    state.host_by_name(host_name).ok_or_else(|| CommandError {
        message: format!("no saved host named '{host_name}'"),
    })
}

/// Full connection health check for a saved host (#105). Runs DNS, TCP
/// (every candidate address), handshake and auth as far as it can without
/// prompting; records one RTT sample because the user explicitly asked.
#[tauri::command]
#[specta::specta]
pub async fn test_connection(
    host_name: String,
    state: State<'_, GuiState>,
) -> Result<DiagnosticsReportDto, CommandError> {
    let host = lookup_host(&state, &host_name)?;
    // Depth::Full is the default; interactive stays false so a shell or CI run
    // can never park on a passphrase prompt.
    let opts = DiagnosticOptions {
        record_latency: true,
        ..Default::default()
    };
    let report = valkyriessh_core::diagnostics::diagnose(&host, &opts).await;
    Ok(report_dto(&report))
}

/// Reachability-only pre-flight: DNS + TCP per candidate address, never
/// authenticates (#105). Cheap enough to run on a detail view open.
#[tauri::command]
#[specta::specta]
pub async fn quick_check(
    host_name: String,
    state: State<'_, GuiState>,
) -> Result<Vec<AddressProbeDto>, CommandError> {
    let host = lookup_host(&state, &host_name)?;
    let probes = valkyriessh_core::diagnostics::quick_check(&host, None).await;
    Ok(probes
        .into_iter()
        .map(|p| AddressProbeDto {
            address: p.address.clone(),
            dns: outcome_dto(&p.dns),
            resolved: p.resolved.iter().map(|a| a.to_string()).collect(),
            tcp: outcome_dto(&p.tcp),
            elapsed_ms: p.elapsed.as_millis() as u64,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Issue #294 — application-wide Diagnostics Centre + exportable support bundle.
// Everything here is read-only metadata: version/build, cloud-sync config
// validity, background-sync state, last recorded run, vault and key-presence
// flags. No secret, password or key material ever enters a DTO or the bundle;
// host names/addresses join only on the user's explicit choice.
// ---------------------------------------------------------------------------

use valkyriessh_core::config::app_config::{load_app_config, CloudSyncConfig};
use valkyriessh_core::sync_history::{list_history, sync_history_dir};
use valkyriessh_core::utils::platform::app_log_dir;

/// One centre check: a verdict plus the plain-language cause/next action the
/// UI renders verbatim — it never re-derives remediation text.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckDto {
    /// Stable snake_case name (`version`, `cloud-sync-config`, …).
    pub name: String,
    /// True when the check found nothing unhealthy.
    pub ok: bool,
    /// Human-readable state line ("WebDAV backend configured", "no generation recorded").
    pub detail: String,
    /// Likely cause + next safe action when `ok` is false; null otherwise.
    pub cause_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsCentreDto {
    pub app_version: String,
    pub generated_at_ms: i64,
    pub checks: Vec<HealthCheckDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SupportBundleDto {
    /// Where the redacted JSON landed — safe to attach to an issue.
    pub path: String,
    pub bytes: usize,
    pub include_hosts: bool,
    pub host_count: usize,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Pure check assembly — unit-testable without any tauri state. `vault` is the
/// (exists, unlocked) pair [`crate::commands::vault::VaultStatus`] carries.
fn centre_checks(config: &CloudSyncConfig, vault: (bool, bool)) -> Vec<HealthCheckDto> {
    let mut checks = vec![HealthCheckDto {
        name: "version".into(),
        ok: true,
        detail: format!("v{}", env!("CARGO_PKG_VERSION")),
        cause_hint: None,
    }];

    // Cloud-sync configuration validity.
    if !config.enabled {
        checks.push(HealthCheckDto {
            name: "cloud-sync-config".into(),
            ok: true,
            detail: "Cloud sync disabled by choice".into(),
            cause_hint: None,
        });
    } else if config.backend == "webdav" && config.url.is_empty() {
        checks.push(HealthCheckDto {
            name: "cloud-sync-config".into(),
            ok: false,
            detail: "WebDAV backend selected but no URL is set".into(),
            cause_hint: Some(
                "Set the WebDAV base URL in Settings > Cloud sync; every round fails without it."
                    .into(),
            ),
        });
    } else if config.backend == "webdav"
        && !config.username.is_empty()
        && valkyriessh_core::sync::webdav_password_from_env().is_none()
    {
        checks.push(HealthCheckDto {
            name: "cloud-sync-config".into(),
            ok: false,
            detail: "WebDAV username set but no password in this process".into(),
            cause_hint: Some("Set VALKYRIESSH_WEBDAV_PASSWORD and relaunch; authenticated rounds fail without it.".into()),
        });
    } else {
        checks.push(HealthCheckDto {
            name: "cloud-sync-config".into(),
            ok: true,
            detail: format!("{} backend configured", config.backend),
            cause_hint: None,
        });
    }

    // Background sync state.
    checks.push(if config.enabled && config.background_sync {
        HealthCheckDto {
            name: "background-sync".into(),
            ok: true,
            detail: format!("Periodic round every {} min", config.sync_interval_mins),
            cause_hint: None,
        }
    } else {
        HealthCheckDto {
            name: "background-sync".into(),
            ok: true,
            detail: "Dormant (manual rounds only)".into(),
            cause_hint: None,
        }
    });

    // Last recorded run — the newest sealed generation's timestamp.
    let last = sync_history_dir()
        .map(|dir| latest_generation(list_history(&dir)))
        .flatten();
    match last {
        Some(ms) => checks.push(HealthCheckDto {
            name: "last-sync-run".into(),
            ok: true,
            detail: format!("Last generation recorded at {}", ms),
            cause_hint: None,
        }),
        None => checks.push(HealthCheckDto {
            name: "last-sync-run".into(),
            ok: config.enabled,
            detail: "No restore generation recorded yet".into(),
            cause_hint: (!config.enabled).then(|| {
                "Push once from Settings > Cloud sync to record the first restore point.".into()
            }),
        }),
    }

    // Vault lifecycle (flags only — never key material).
    let (exists, unlocked) = vault;
    checks.push(if exists && !unlocked {
        HealthCheckDto {
            name: "vault".into(),
            ok: false,
            detail: "Vault file exists but is locked this session".into(),
            cause_hint: Some(
                "Unlock it from the vault prompt; references stay local until then.".into(),
            ),
        }
    } else {
        HealthCheckDto {
            name: "vault".into(),
            ok: true,
            detail: if exists {
                "Vault unlocked"
            } else {
                "No vault file yet (created on first unlock)"
            }
            .into(),
            cause_hint: None,
        }
    });

    checks.push(HealthCheckDto {
        name: "session-key-persistence".into(),
        ok: true,
        detail: if config.persisted_session_key {
            "Session key persistence enabled (Keystore-backed)".into()
        } else {
            "Session key not persisted; entered per round".into()
        },
        cause_hint: None,
    });

    checks
}

/// Newest generation by creation time; the list is already newest-first, so the
/// head suffices — kept explicit so ordering drift stays visible here.
fn latest_generation(
    mut metas: Vec<valkyriessh_core::sync_history::GenerationMeta>,
) -> Option<i64> {
    metas.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));
    metas.first().map(|m| m.created_at_ms)
}

/// Application-wide Diagnostics Centre (#294): read-only health across version,
/// cloud-sync config, background state, last recorded run, vault and key flags.
/// Never touches the network and needs no key.
#[tauri::command]
#[specta::specta]
pub fn diagnostics_centre(state: State<'_, GuiState>) -> Result<DiagnosticsCentreDto, String> {
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    Ok(DiagnosticsCentreDto {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        generated_at_ms: now_ms(),
        checks: centre_checks(&app.cloud_sync, state.vault_status()),
    })
}

/// Export a redacted support bundle beside the rolling logs (#294). Metadata
/// only — no password, key or payload bytes; host names/addresses join solely
/// on the caller's explicit choice. The path is returned so the user can attach
/// it to an issue after reviewing the centre above.
#[tauri::command]
#[specta::specta]
pub fn export_support_bundle(
    include_hosts: bool,
    state: State<'_, GuiState>,
) -> Result<SupportBundleDto, String> {
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let checks = centre_checks(&app.cloud_sync, state.vault_status());
    let hosts: Vec<(String, String)> = if include_hosts {
        state
            .all_hosts()
            .iter()
            .map(|h| (h.name.clone(), h.hostname.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let json = serde_json::json!({
        "app_version": env!("CARGO_PKG_VERSION"),
        "generated_at_ms": now_ms(),
        "checks": checks,
        "hosts": hosts,
    });
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    let path = app_log_dir().join(format!("diagnostics-bundle-{}.json", now_ms()));
    std::fs::create_dir_all(path.parent().expect("log dir has a parent"))
        .map_err(|e| e.to_string())?;
    let bytes = text.len();
    std::fs::write(&path, &text).map_err(|e| e.to_string())?;
    Ok(SupportBundleDto {
        path: path.display().to_string(),
        bytes,
        include_hosts,
        host_count: hosts.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_outcome_carries_no_failure_fields() {
        let dto = outcome_dto(&StageOutcome::Ok);
        assert!(dto.ok && dto.failure_label.is_none() && dto.skipped_reason.is_none());
    }

    #[test]
    fn failed_outcome_carries_label_and_hint() {
        use valkyriessh_core::diagnostics::FailureClass;
        let dto = outcome_dto(&StageOutcome::Failed(FailureClass::ConnectionRefused));
        assert!(!dto.ok);
        assert!(dto.failure_label.is_some() && dto.failure_hint.is_some());
    }

    #[test]
    fn stage_names_are_lowercase_snake_case() {
        assert_eq!(stage_name(&Stage::HostKey), "host-key");
        assert_eq!(stage_name(&Stage::Dns), "dns");
    }

    #[test]
    fn centre_webdav_without_url_flags_with_hint() {
        let cfg = CloudSyncConfig {
            enabled: true,
            backend: "webdav".into(),
            url: String::new(),
            username: String::new(),
            timeout_secs: 30,
            sync_entries: Vec::new(),
            background_sync: false,
            sync_interval_mins: 60,
            persisted_session_key: false,
        };
        let check = centre_checks(&cfg, (false, false))
            .into_iter()
            .find(|c| c.name == "cloud-sync-config")
            .expect("config check present");
        assert!(!check.ok);
        assert!(check.cause_hint.is_some());
    }

    #[test]
    fn centre_disabled_sync_is_ok_not_a_failure() {
        let cfg = CloudSyncConfig {
            enabled: false,
            backend: "local".into(),
            url: String::new(),
            username: String::new(),
            timeout_secs: 30,
            sync_entries: Vec::new(),
            background_sync: false,
            sync_interval_mins: 60,
            persisted_session_key: false,
        };
        let checks = centre_checks(&cfg, (false, false));
        assert!(checks.iter().all(|c| c.name != "cloud-sync-config" || c.ok));
    }

    #[test]
    fn centre_locked_vault_flags_with_hint() {
        let cfg = CloudSyncConfig {
            enabled: false,
            backend: "local".into(),
            url: String::new(),
            username: String::new(),
            timeout_secs: 30,
            sync_entries: Vec::new(),
            background_sync: false,
            sync_interval_mins: 60,
            persisted_session_key: false,
        };
        let check = centre_checks(&cfg, (true, false))
            .into_iter()
            .find(|c| c.name == "vault")
            .expect("vault check present");
        assert!(!check.ok && check.cause_hint.is_some());
    }
}
