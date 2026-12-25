//! Cloud-sync IPC commands (#66, phase 3): status, configure, preview, apply and
//! push over the core `user_sync` orchestration (design doc §4-§5), plus the opt-in
//! background periodic task (#99). The session sync key is taken **per call** and
//! passed straight through to the core — never written to config, disk, or any log
//! line. Since #99 the key entered for a preview/apply/push is also held in `GuiState`
//! memory for the rest of the run (the vault precedent), strictly session-bounded, so
//! background rounds can seal without asking again; it dies with the process.
//! Everything else here is thin: validate input, call the core, return a DTO or a
//! plain-string error (the same discipline as `vault.rs`).

use serde::Serialize;
use tauri::{Manager, State};

use crate::state::GuiState;
use valkyriessh_core::config::app_config::{
    load_app_config, save_cloud_sync_config, CloudSyncConfig,
};
use valkyriessh_core::event::CoreEvent;
use valkyriessh_core::sync::{backend_from_config, staging_dir, SyncBackend, SyncEngine};
use valkyriessh_core::sync_warning::{ConfigReadWatch, WatchSignal};
use valkyriessh_core::user_sync::{
    apply_import, build_export_bundle, build_import_snapshot, build_outgoing_snapshot,
    clear_local_sync_data, force_import, push_selected, require_confirmed_outgoing,
    require_matching_outgoing_preview, require_matching_preview, ImportAction, ImportPaths,
    OutgoingAction, SyncSelection, SyncedSettings,
};

/// Fixed name of the Keystore-backed session-key entry (#169 remainder / #182).
/// The key itself never touches the config file or any plain disk path — only the
/// opt-in flag rides [`CloudSyncConfig`]; the bytes live in the device's secret
/// store under this name and are deleted when the user turns persistence off.
// Every reader of this name sits behind cfg(android) (the Keystore-backed store and
// the headless worker), so desktop builds legitimately see it as dead code.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const PERSISTED_SESSION_KEY_NAME: &str = "cloud-sync-session-key";

/// The current `[cloud-sync]` configuration for the settings screen. The sync key
/// is never part of this — it exists only as a per-call argument below.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncStatusDto {
    pub enabled: bool,
    /// `"local"` or `"webdav"`.
    pub backend: String,
    /// WebDAV base URL; empty for the local backend.
    pub url: String,
    /// Basic-auth username (not a secret); empty means anonymous access.
    pub username: String,
    /// Whether `VALKYRIESSH_WEBDAV_PASSWORD` is set in this process — a username
    /// without it makes every WebDAV call fail with an actionable message.
    pub webdav_password_available: bool,
    /// Whether `VALKYRIESSH_CLOUD_TOKEN` is set in this process for the
    /// `valkyrie_cloud` backend.
    pub valkyrie_cloud_token_available: bool,
    /// Which allowlisted entry ids this machine syncs (issue #98): a subset of
    /// `["hosts", "settings", "vault-refs"]`. Deselected entries stay local —
    /// they are never sealed or pushed.
    pub sync_entries: Vec<String>,
    /// Opt-in background periodic sync (issue #99): the timer's master switch.
    /// Dormant while `enabled` is false regardless of this value.
    pub background_sync: bool,
    /// Cadence of a background round in minutes, already clamped by
    /// [`CloudSyncConfig::sanitized`] — the UI never sees an out-of-range value.
    pub sync_interval_mins: u64,
    /// Opt-in Keystore persistence of the session key (#169 remainder / #182): true
    /// when background rounds may seal without a per-run passphrase entry. Only
    /// Android has a captured store; on desktop this stays false and nothing is sealed.
    pub persisted_session_key: bool,
}

/// One planned import change for the preview list — rendered verbatim from the
/// core's [`ImportAction::summary`]; nothing is written before the user has seen it.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncChangeDto {
    pub entry_id: String,
    /// Human-readable one-liner ("overwrite local copy with synced version", …).
    pub summary: String,
    /// True when the local copy drifted since the last sync and apply requires
    /// explicit confirmation before touching it.
    pub is_conflict: bool,
}

/// The full preview of an import: every allowlisted change plus whether any
/// conflict needs confirming ([`crate::user_sync::SyncPlan`] mapped to wire shape).
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncPreviewDto {
    pub changes: Vec<SyncChangeDto>,
    /// How many changes are conflicts requiring confirmation.
    pub conflict_count: usize,
    /// True when at least one change would modify local state.
    pub has_local_changes: bool,
    /// Allowlisted categories this operation carries — the `[cloud-sync]
    /// sync_entries` preference narrowed by the hard allowlist (issue #151).
    pub selected_entries: Vec<String>,
    /// Allowlisted categories deselected on this machine: never pulled,
    /// decrypted or applied; their remote copies are retained.
    pub skipped_entries: Vec<String>,
}

/// Outcome of an applied import — reported to the user verbatim.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncImportReportDto {
    /// Entry ids whose local state changed.
    pub applied: Vec<String>,
    /// Entry ids intentionally left alone (unchanged / reference-only / unconfirmed).
    pub skipped: Vec<String>,
}

fn status_from_config(config: &CloudSyncConfig) -> CloudSyncStatusDto {
    CloudSyncStatusDto {
        enabled: config.enabled,
        backend: config.backend.clone(),
        url: config.url.clone(),
        username: config.username.clone(),
        webdav_password_available: valkyriessh_core::sync::webdav_password_from_env().is_some(),
        valkyrie_cloud_token_available: valkyriessh_core::sync::valkyrie_cloud_token_from_env()
            .is_some(),
        sync_entries: config.sync_entries.clone(),
        background_sync: config.background_sync,
        sync_interval_mins: config.sync_interval_mins,
        persisted_session_key: config.persisted_session_key,
    }
}

/// Build the engine + backend pair every sync call needs. Fails with the core's
/// actionable message when the section is disabled, the backend is unknown, or a
/// WebDAV credential is missing.
pub(crate) fn sync_engine() -> Result<(SyncEngine, Box<dyn SyncBackend>), String> {
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let staging = staging_dir()
        .ok_or_else(|| "cannot locate the cloud-sync staging directory".to_string())?;
    let backend = backend_from_config(&app.cloud_sync).map_err(|e| e.to_string())?;
    Ok((SyncEngine::new(staging), backend))
}

// ---------------------------------------------------------------------------
// Opt-in background periodic sync (issue #99)
// ---------------------------------------------------------------------------

/// How often the task wakes to re-read the config and check whether a round is due.
/// The real cadence is `sync_interval_mins`; this only bounds how fast a config
/// change or a freshly entered session key is noticed.
const BG_TICK_SECS: u64 = 60;

/// Spawned once at setup (`main.rs`). While the user has opted in
/// (`background_sync = true` and cloud sync enabled), pushes this device's selected
/// entries every `sync_interval_mins`, reporting through the same `CoreEvent` channel
/// the pollers use — entry ids and an optional error only, never the key or blob
/// contents (§1 invariant 2).
///
/// Deliberately simple semantics:
/// - the config is re-read every tick, so toggling or retuning takes effect without
///   a restart; disabling resets the due timer so re-arming syncs promptly;
/// - **dormant and silent** until the session sync key was entered this run (via
///   Preview/Push/Apply): there is nothing to seal with, and no error spam for users
///   who never armed it. `last_round` stays unset so the first round fires within one
///   tick of a key arriving;
/// - the pull side stays interactive by design — preview→confirm is invariant 3, and
///   background must never silently import or overwrite local state.
///
/// Issue #169 honesty note: this is an **in-process** timer. On Android the OS may
/// suspend or kill the app while it is backgrounded, which stops this loop and drops
/// the in-memory session key — the configured interval is therefore NOT a durable
/// background schedule on mobile. A durable schedule needs WorkManager (or an equivalent
/// OS scheduler) bridged into Tauri; that is deferred until it can be verified on a
/// physical device. The UI labels this setting accordingly ("active only while the app
/// runs").
pub async fn background_sync_loop(handle: tauri::AppHandle) {
    let mut last_round: Option<std::time::Instant> = None;
    // Issue #291: config-read failures are classified, deduplicated and cleared
    // on recovery — never swallowed by `Err(_) => continue`. The watcher emits at
    // most once per distinct message (no tick flooding); secrets never ride it.
    let mut cfg_watch = ConfigReadWatch::default();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(BG_TICK_SECS)).await;
        // Re-read every tick: a hand-edited or stale config must not spin the timer.
        let app = match load_app_config(None) {
            Ok(app) => {
                if matches!(cfg_watch.observe_ok(), WatchSignal::Cleared) {
                    emit_config_warning(&handle, None).await;
                }
                app
            }
            Err(err) => {
                if let WatchSignal::Emit(msg) = cfg_watch.observe_err(&err) {
                    emit_config_warning(&handle, Some(&msg)).await;
                }
                continue; // retry next tick either way — the warning rides above
            }
        };
        let cs = &app.cloud_sync;
        if !cs.enabled || !cs.background_sync {
            last_round = None;
            continue;
        }
        let interval_mins = cs.sync_interval_mins.clamp(
            CloudSyncConfig::MIN_SYNC_INTERVAL_MINS,
            CloudSyncConfig::MAX_SYNC_INTERVAL_MINS,
        );
        let due = match last_round {
            None => true,
            Some(t) => t.elapsed() >= std::time::Duration::from_secs(interval_mins * 60),
        };
        if !due {
            continue;
        }

        // Dormant until the session key is entered this run — see the doc comment.
        if handle.state::<GuiState>().sync_key_snapshot().is_none() {
            continue;
        }
        last_round = Some(std::time::Instant::now());

        let (pushed, error) = match run_background_round(&handle).await {
            Ok(pair) => pair,
            Err(err) => (Vec::new(), Some(err)),
        };
        // The bridge forwards CoreEvent to the frontend as `background-sync-done`;
        // a dropped receiver just means no UI is listening — nothing else to do.
        let sender = handle.state::<GuiState>().engine_sender();
        let _ = sender
            .send(CoreEvent::BackgroundSyncDone { pushed, error })
            .await;
    }
}

/// One background round: seal and push this device's selected entries with the
/// session key. Same bundle construction as `sync_push`, so a scheduled round pushes
/// exactly what "Push this device" would have pushed. Returns the ids that reached
/// the backend plus an optional warning (issue #122): a partial push or a missed
/// restore point must reach the UI banner, not be swallowed as success.
async fn run_background_round(
    handle: &tauri::AppHandle,
) -> Result<(Vec<String>, Option<String>), String> {
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let key = handle
        .state::<GuiState>()
        .sync_key_snapshot()
        .ok_or_else(|| "no session sync key entered this run".to_string())?;

    // Gather state-backed inputs synchronously, then drop the state guard before any
    // await so no lock is held across the network round.
    let (hosts, references) = {
        let state = handle.state::<GuiState>();
        (state.host_records(), state.vault_reference_names())
    };
    let settings = SyncedSettings::from_config(&app);
    let bundle = build_export_bundle(&hosts, Some(&settings), Some(&references))
        .map_err(|e| format!("building the sync export bundle: {e}"))?;

    let (engine, backend) = sync_engine()?;
    let outcome = push_selected(
        &engine,
        backend.as_ref(),
        &key,
        &app.cloud_sync.sync_entries,
        &bundle,
    )
    .await
    .map_err(|e| format!("background sync could not reach the backend: {e}"))?;
    // Issue #122: divergence (partial push, unsealed restore point) rides the
    // event's warning channel — the banner fires on it exactly like a failure.
    let warnings = outcome.warnings();
    Ok((
        outcome.pushed,
        (!warnings.is_empty()).then(|| warnings.join("; ")),
    ))
}

/// Issue #291: forward a config-read warning (or its clear) to the UI. A dropped
/// receiver just means no UI is listening — nothing else to do. Secret-free by
/// construction: [`ConfigReadWatch`] messages carry category and count only.
async fn emit_config_warning(handle: &tauri::AppHandle, warning: Option<&str>) {
    let sender = handle.state::<GuiState>().engine_sender();
    let _ = sender
        .send(CoreEvent::BackgroundSyncConfigWarning {
            warning: warning.map(str::to_string),
        })
        .await;
}

/// Current cloud-sync configuration. Safe to call at any time; never touches the
/// network and never needs the sync key (the manifest carries digests only).
#[tauri::command]
#[specta::specta]
pub fn sync_status() -> Result<CloudSyncStatusDto, String> {
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    Ok(status_from_config(&app.cloud_sync))
}

/// Persist the `[cloud-sync]` preferences (settings screen). The timeout is not
/// exposed here — it stays whatever the config already carries, clamped by
/// [`CloudSyncConfig::sanitized`]. A WebDAV backend without a URL is rejected
/// before anything is written.
#[tauri::command]
#[specta::specta]
pub fn sync_configure(
    enabled: bool,
    backend: String,
    url: String,
    username: String,
    sync_entries: Vec<String>,
    background_sync: bool,
    sync_interval_mins: u64,
) -> Result<CloudSyncStatusDto, String> {
    match backend.as_str() {
        "local" | "webdav" | "valkyrie_cloud" => {}
        other => {
            return Err(format!(
                "unknown cloud-sync backend {other:?} (expected \"local\", \"webdav\", or \"valkyrie_cloud\")"
            ))
        }
    }
    if (backend == "webdav" || backend == "valkyrie_cloud") && url.trim().is_empty() {
        return Err(format!("the {backend} backend requires a URL"));
    }
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let next = CloudSyncConfig {
        enabled,
        backend,
        url: url.trim().to_string(),
        username: username.trim().to_string(),
        timeout_secs: app.cloud_sync.timeout_secs,
        // Selective per-entry sync (issue #98): the caller sends exactly the
        // ids it wants; `sanitized()` filters them down to the core allowlist.
        sync_entries,
        // Background periodic sync (issue #99): the switch rides through as set;
        // `sanitized()` clamps the cadence so a hand-edited config or a stray UI
        // value can never spin the timer. Turning background sync on while cloud
        // sync itself is off is allowed — it simply stays dormant until `enabled`.
        background_sync,
        sync_interval_mins,
        // #169 remainder: the persistence opt-in rides through untouched — the
        // dedicated toggle command owns it; configure calls never flip it.
        persisted_session_key: app.cloud_sync.persisted_session_key,
    }
    .sanitized();
    save_cloud_sync_config(&next).map_err(|e| e.to_string())?;
    Ok(status_from_config(&next))
}

/// Set or clear the in-memory Valkyrie Cloud bearer token (`vsk_live_...`) for
/// this app session so GUI and Android users do not need environment variables.
/// Passing an empty string clears the in-memory token. Never written to config.
#[tauri::command]
#[specta::specta]
pub fn sync_set_cloud_token(token: String) -> Result<CloudSyncStatusDto, String> {
    let trimmed = token.trim().to_string();
    valkyriessh_core::sync::set_valkyrie_cloud_session_token(if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    });
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    Ok(status_from_config(&app.cloud_sync))
}

/// Opt-in Keystore persistence of the session key (#169 remainder, #182). When
/// enabled on Android, the session key currently held in `GuiState` memory is sealed
/// into the device's Keystore-backed store under [`PERSISTED_SESSION_KEY_NAME`] so
/// OS-scheduled background rounds run without asking again; disabling deletes that
/// entry (idempotent). The config only ever carries the opt-in flag — key bytes never
/// ride `config.toml`. Enabling without a session key in memory fails with an
/// actionable message: enter the passphrase once (Preview or Push), then flip.
#[tauri::command]
#[specta::specta]
pub fn sync_key_persistence_set(
    enabled: bool,
    state: State<'_, GuiState>,
) -> Result<CloudSyncStatusDto, String> {
    let mut app = load_app_config(None).map_err(|e| e.to_string())?;
    if enabled {
        #[cfg(target_os = "android")]
        {
            let key = state.sync_key_snapshot().ok_or_else(|| {
                "enter the cloud-sync passphrase first (Preview or Push) — persistence seals the key currently held in memory".to_string()
            })?;
            use valkyriessh_core::secrets::{android::AndroidKeystoreStore, SecretStore};
            let store = AndroidKeystoreStore::from_captured()
                .map_err(|e| format!("keystore store unavailable: {e}"))?;
            store
                .store_secret(PERSISTED_SESSION_KEY_NAME, key.as_bytes())
                .map_err(|e| format!("could not seal the session key into the keystore: {e}"))?;
            app.cloud_sync.persisted_session_key = true;
        }
        #[cfg(not(target_os = "android"))]
        {
            // Background rounds are OS-scheduled (WorkManager) and exist on Android only.
            // Refusing keeps the flag honest instead of storing an intention nothing here
            // will ever honour; the Settings switch reverts on error.
            let _ = &state;
            return Err(
                "background sync runs on Android only — no OS scheduler exists for this platform yet".to_string(),
            );
        }
    } else {
        #[cfg(target_os = "android")]
        {
            use valkyriessh_core::secrets::{
                android::AndroidKeystoreStore, SecretStore, SecretStoreFailure,
            };
            // #188: turning persistence off MUST actually remove the seal. A missing
            // entry is not an error (idempotent); a KeystoreInvalidated key holds no
            // recoverable material either — both count as "gone". Any other failure
            // surfaces and keeps the flag truthful, so the Settings switch reverts
            // instead of claiming a deletion that never happened.
            let store = AndroidKeystoreStore::from_captured()
                .map_err(|e| format!("keystore store unavailable: {e}"))?;
            if let Err(err) = store.delete_secret(PERSISTED_SESSION_KEY_NAME) {
                if err.failure() != SecretStoreFailure::KeystoreInvalidated {
                    return Err(format!(
                        "could not delete the stored session key ({err}) — background sync stays on"
                    ));
                }
            }
        }
        app.cloud_sync.persisted_session_key = false;
    }
    save_cloud_sync_config(&app.cloud_sync).map_err(|e| e.to_string())?;
    Ok(status_from_config(&app.cloud_sync))
}

/// Pull every allowlisted entry and describe what an import would do locally.
/// Pure preview: no writes happen here, which is what makes it trustworthy. The
/// session sync key decrypts the pulled blobs and is dropped when this returns.
#[tauri::command]
#[specta::specta]
pub async fn sync_preview(
    master_key: String,
    state: State<'_, GuiState>,
) -> Result<SyncPreviewDto, String> {
    // Issue #99: the entered key is held in session memory so the opt-in background
    // task can seal rounds without asking again — never persisted (§1 invariant 2).
    state.set_sync_key(&master_key);
    let (engine, backend) = sync_engine()?;
    // Issue #151: the sanitized selection is loaded once per operation and rides
    // through fetch, pull, planning and apply alike — a deselected category is
    // never downloaded or decrypted and stays remote-only.
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let selection = SyncSelection::from_sync_entries(&app.cloud_sync.sync_entries);
    let paths = ImportPaths::from_platform().map_err(|e| e.to_string())?;
    // Issue #150: preview and apply build their view through the *same* snapshot —
    // remote manifest merged newest-wins with local staging (issue #97), selected
    // payloads pulled against it, and the plan derived from both. The fingerprint
    // recorded here binds apply to exactly this plan.
    let snapshot =
        build_import_snapshot(&engine, backend.as_ref(), &master_key, &selection, &paths)
            .await
            .map_err(|e| e.to_string())?;
    state.set_preview_fingerprint(&snapshot.fingerprint);
    Ok(SyncPreviewDto {
        changes: snapshot
            .plan
            .changes
            .iter()
            .map(|change| SyncChangeDto {
                entry_id: change.entry_id.clone(),
                summary: change.action.summary(),
                is_conflict: matches!(change.action, ImportAction::Conflict { .. }),
            })
            .collect(),
        conflict_count: snapshot.plan.conflicts().len(),
        has_local_changes: snapshot.plan.has_local_changes(),
        selected_entries: selection.selected.clone(),
        skipped_entries: selection.skipped.clone(),
    })
}

/// Apply a previewed import. `confirm_conflicts` must be true when the plan
/// carries conflicts — apply then refuses outright otherwise, so an unconfirmed
/// overwrite can never happen silently (design doc invariant 3). The key is only
/// borrowed for decryption and dropped on return.
#[tauri::command]
#[specta::specta]
pub async fn sync_apply(
    master_key: String,
    confirm_conflicts: bool,
    state: State<'_, GuiState>,
) -> Result<SyncImportReportDto, String> {
    state.set_sync_key(&master_key); // session memory only (issue #99)
    let (engine, backend) = sync_engine()?;
    // Issue #151: the same selection preview used — apply can never import a
    // deselected category even if remote state carries it.
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let selection = SyncSelection::from_sync_entries(&app.cloud_sync.sync_entries);
    let paths = ImportPaths::from_platform().map_err(|e| e.to_string())?;
    // Issue #150: recompute the effective snapshot through the exact path preview
    // used and refuse to apply anything whose fingerprint differs from the one the
    // user confirmed — no silent drift between preview and apply, nothing written.
    let snapshot =
        build_import_snapshot(&engine, backend.as_ref(), &master_key, &selection, &paths)
            .await
            .map_err(|e| e.to_string())?;
    require_matching_preview(state.preview_fingerprint().as_deref(), &snapshot)
        .map_err(|e| e.to_string())?;
    // Planning and applying touch the disk (atomic writes + the config
    // transaction lock) — blocking work on a blocking task (§3.4).
    let report = tauri::async_runtime::spawn_blocking(move || {
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            confirm_conflicts,
        )
        .map_err(|e| e.to_string())?;
        Ok::<SyncImportReportDto, String>(SyncImportReportDto {
            applied: report.applied,
            skipped: report.skipped,
        })
    })
    .await
    .map_err(|e| format!("sync apply task failed: {e}"))??;
    // The fingerprint dies with the applied plan: local state just moved, so a
    // second apply demands a fresh preview.
    state.clear_preview_fingerprint();
    Ok(report)
}

/// What one manual push achieved, split so the UI can show a clean success, a
/// partial success with warnings, or an error — and whether a local restore
/// point was sealed for what landed (issue #122). `Err` means nothing reached
/// the backend; diverged-but-durable outcomes come back as warnings instead.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncPushReportDto {
    /// Entry ids that reached the backend.
    pub pushed: Vec<String>,
    /// Partial-success and restore-point warnings; empty on a clean push.
    pub warnings: Vec<String>,
    /// Whether a sealed restore generation covers `pushed`.
    pub history_recorded: bool,
    /// Issue #170: true when the round moved nothing — every selected category
    /// was already up to date (or nothing was selected). Reported explicitly so
    /// an empty push is never mistaken for a silent failure.
    pub no_op: bool,
}

/// Where a push would land — backend kind, URL and account name only. Issue #170:
/// the preview names the target WITHOUT credentials; the WebDAV password never
/// leaves this process and any `user:pass@` userinfo embedded in the URL is
/// redacted here so no secret can ride into the DTO or the UI.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncPushTargetDto {
    /// `"local"` or `"webdav"`.
    pub backend: String,
    /// Base URL with any embedded userinfo redacted; empty for the local backend.
    pub url: String,
    /// Basic-auth account name (not a secret); empty means anonymous access.
    pub username: String,
}

/// Strip `user[:pass]@` userinfo from the URL authority, leaving scheme + host +
/// path untouched. Returns the input unchanged when no userinfo is present.
fn redact_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    // Userinfo can only live in the authority segment — up to the first /, ? or #.
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    match authority.find('@') {
        Some(at) => format!("{scheme}://{}{}", &authority[at + 1..], tail),
        None => url.to_string(),
    }
}

/// One planned outgoing change for the push preview list — rendered verbatim from
/// the core's [`OutgoingAction::summary`]; nothing is written before the user has
/// seen it (issue #170).
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutgoingChangeDto {
    pub entry_id: String,
    /// Human-readable one-liner ("replace the remote copy with this device's version", …).
    pub summary: String,
    /// True when another device published a newer version since this device last
    /// published and apply requires explicit confirmation before replacing it.
    pub is_conflict: bool,
}

/// The full preview of a push (issue #170): every selected category's outgoing
/// action, the conflicts that would need confirming, and the credential-free
/// target. The outgoing mirror of [`SyncPreviewDto`]; nothing is written here.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncPushPreviewDto {
    pub changes: Vec<SyncOutgoingChangeDto>,
    /// How many changes are concurrent updates requiring confirmation.
    pub conflict_count: usize,
    /// True when at least one entry would change remote state.
    pub has_changes: bool,
    /// True when every selected category is already up to date — applying would
    /// move nothing and the round is reported as a clean no-op.
    pub no_op: bool,
    /// Backend/account/URL the push would target — never credentials.
    pub target: SyncPushTargetDto,
    /// Allowlisted categories this push carries.
    pub selected_entries: Vec<String>,
    /// Allowlisted categories deselected on this machine: never sealed or pushed.
    pub skipped_entries: Vec<String>,
}

/// Push this machine's allowlisted state (hosts, settings subset, vault host-name
/// references) through the engine. Only ids in the core allowlist can ever be
/// pushed; host secrets and vault secrets are filtered out upstream
/// (`crate::user_sync`), and this command never sees a plaintext secret it
/// could store — the sync key is borrowed for sealing only.
/// The push rides the shared fetch-merge-push-mirror round trip (issue #102):
/// it publishes the encrypted manifest mirror conflict-safely, so other
/// devices preview against true remote state instead of stale local merges.
/// Remote-side and restore-point divergence is reported per half (issue #122)
/// via [`SyncPushReportDto::warnings`] rather than a masked all-or-nothing bit.
#[tauri::command]
#[specta::specta]
pub async fn sync_push(
    master_key: String,
    state: State<'_, GuiState>,
) -> Result<SyncPushReportDto, String> {
    state.set_sync_key(&master_key); // session memory only (issue #99)
    let hosts = state.host_records();
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let settings = SyncedSettings::from_config(&app);
    // Issue #98: vault refs come from the enumeration API (names only), and the
    // push honors this machine's selective per-entry config — a deselected entry
    // is never sealed or sent.
    let refs = state.vault_reference_names();
    let bundle =
        build_export_bundle(&hosts, Some(&settings), Some(&refs)).map_err(|e| e.to_string())?;
    let (engine, backend) = sync_engine()?;
    let outcome = push_selected(
        &engine,
        backend.as_ref(),
        &master_key,
        &app.cloud_sync.sync_entries,
        &bundle,
    )
    .await
    .map_err(|e| e.to_string())?;
    let no_op = outcome.pushed.is_empty();
    Ok(SyncPushReportDto {
        warnings: outcome.warnings(),
        pushed: outcome.pushed,
        history_recorded: outcome.history_recorded,
        no_op,
    })
}

/// Issue #170 — preview what pushing this device to the cloud would do, BEFORE
/// anything is sealed or sent. Pure: fetches the remote manifest mirror (a read)
/// and classifies each selected category against the last published state; no
/// blob is written and no restore point is sealed. The fingerprint recorded here
/// binds `sync_push_apply` to exactly this plan — the outgoing mirror of issue #150.
#[tauri::command]
#[specta::specta]
pub async fn sync_push_preview(
    master_key: String,
    state: State<'_, GuiState>,
) -> Result<SyncPushPreviewDto, String> {
    state.set_sync_key(&master_key); // session memory only (issue #99)
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    // Issue #151 semantics carry over: the sanitized selection narrows the push.
    let selection = SyncSelection::from_sync_entries(&app.cloud_sync.sync_entries);
    // Same bundle construction sync_push uses, so the preview describes exactly
    // what an apply would send — hosts, the settings subset, vault name refs.
    let hosts = state.host_records();
    let settings = SyncedSettings::from_config(&app);
    let refs = state.vault_reference_names();
    let bundle =
        build_export_bundle(&hosts, Some(&settings), Some(&refs)).map_err(|e| e.to_string())?;
    let (engine, backend) = sync_engine()?;
    let snapshot =
        build_outgoing_snapshot(&engine, backend.as_ref(), &master_key, &selection, &bundle)
            .await
            .map_err(|e| e.to_string())?;
    state.set_push_preview_fingerprint(&snapshot.fingerprint);
    Ok(SyncPushPreviewDto {
        changes: snapshot
            .plan
            .changes
            .iter()
            .map(|change| SyncOutgoingChangeDto {
                entry_id: change.entry_id.clone(),
                summary: change.action.summary(),
                is_conflict: matches!(change.action, OutgoingAction::ConcurrentUpdate { .. }),
            })
            .collect(),
        conflict_count: snapshot.plan.conflicts().len(),
        has_changes: snapshot.plan.has_changes(),
        no_op: !snapshot.plan.has_changes(),
        target: SyncPushTargetDto {
            backend: app.cloud_sync.backend.clone(),
            url: redact_url(&app.cloud_sync.url),
            username: app.cloud_sync.username.clone(),
        },
        selected_entries: selection.selected.clone(),
        skipped_entries: selection.skipped.clone(),
    })
}

/// Issue #170 — apply a previewed push. Mirrors `sync_apply` exactly: recompute
/// the effective snapshot through the same path the preview used, refuse to push
/// anything whose fingerprint differs from the confirmed one (remote or local
/// state moved → demand a fresh preview), and refuse concurrent updates without
/// explicit confirmation. An all-unchanged plan is reported as a clean no-op
/// without touching the backend; partial-push and restore-point warnings still
/// ride `warnings` (issue #122).
#[tauri::command]
#[specta::specta]
pub async fn sync_push_apply(
    master_key: String,
    confirm_conflicts: bool,
    state: State<'_, GuiState>,
) -> Result<SyncPushReportDto, String> {
    state.set_sync_key(&master_key); // session memory only (issue #99)
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let selection = SyncSelection::from_sync_entries(&app.cloud_sync.sync_entries);
    let hosts = state.host_records();
    let settings = SyncedSettings::from_config(&app);
    let refs = state.vault_reference_names();
    let bundle =
        build_export_bundle(&hosts, Some(&settings), Some(&refs)).map_err(|e| e.to_string())?;
    let (engine, backend) = sync_engine()?;
    let snapshot =
        build_outgoing_snapshot(&engine, backend.as_ref(), &master_key, &selection, &bundle)
            .await
            .map_err(|e| e.to_string())?;
    require_matching_outgoing_preview(state.push_preview_fingerprint().as_deref(), &snapshot)
        .map_err(|e| e.to_string())?;
    require_confirmed_outgoing(&snapshot.plan, confirm_conflicts).map_err(|e| e.to_string())?;

    if !snapshot.plan.has_changes() {
        // Empty/no-op push, clearly reported: nothing selected or everything
        // already up to date. The backend is never touched and no restore point
        // is sealed; the fingerprint dies so a second apply demands a preview.
        state.clear_push_preview_fingerprint();
        return Ok(SyncPushReportDto {
            pushed: Vec::new(),
            warnings: vec![
                "nothing to push — every selected category is already up to date in the cloud"
                    .to_string(),
            ],
            history_recorded: false,
            no_op: true,
        });
    }

    let outcome = push_selected(
        &engine,
        backend.as_ref(),
        &master_key,
        &app.cloud_sync.sync_entries,
        &bundle,
    )
    .await
    .map_err(|e| e.to_string())?;
    state.clear_push_preview_fingerprint();
    let no_op = outcome.pushed.is_empty();
    Ok(SyncPushReportDto {
        warnings: outcome.warnings(),
        pushed: outcome.pushed,
        history_recorded: outcome.history_recorded,
        no_op,
    })
}

/// Outcome of a force-overwrite import, split so the UI can show what landed
/// versus what was deliberately left alone. Mirrors the core's
/// [`ForceImportReport`] field for field; nothing here re-interprets it.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncForceImportDto {
    /// Entry ids whose local state was overwritten wholesale with the server
    /// snapshot (or removed because the server tombstoned them).
    pub applied: Vec<String>,
    /// Entry ids intentionally untouched: deselected categories, reference-only
    /// `vault-refs`, and ids the remote mirror carries no payload for.
    pub skipped: Vec<String>,
}

/// Escape hatch for wedged sync state (the conflict-dialog action behind an
/// explicit shown-and-confirmed prompt): the cloud snapshot wins **wholesale**
/// regardless of drift or origin-stamp checks. One fresh pass — manifest AND
/// every selected blob are re-fetched together, each decrypted payload verified
/// AFTER decryption against the freshly-fetched manifest digest — then all
/// locally-synced stores and baselines are replaced deterministically. A
/// server-side blob/manifest disagreement refuses the whole import with
/// pre-import state untouched. The key is only borrowed for decryption and
/// dropped on return; never persisted here (§1 invariant 2).
#[tauri::command]
#[specta::specta]
pub async fn sync_force_import(
    master_key: String,
    state: State<'_, GuiState>,
) -> Result<SyncForceImportDto, String> {
    state.set_sync_key(&master_key); // session memory only (issue #99)
    let (engine, backend) = sync_engine()?;
    // Issue #151: only this machine's selected categories can be force-imported;
    // a deselected entry stays remote-only even when the cloud carries it.
    let app = load_app_config(None).map_err(|e| e.to_string())?;
    let selection = SyncSelection::from_sync_entries(&app.cloud_sync.sync_entries);
    let paths = ImportPaths::from_platform().map_err(|e| e.to_string())?;
    let report = force_import(&engine, backend.as_ref(), &master_key, &selection, &paths)
        .await
        .map_err(|e| e.to_string())?;
    Ok(SyncForceImportDto {
        applied: report.applied,
        skipped: report.skipped,
    })
}

/// What clearing local sync data erased — mirrors the core's [`ClearLocalReport`].
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncClearLocalDto {
    /// Human names of the local synced copies that were erased ("hosts", "settings").
    pub removed: Vec<String>,
    /// True when the sync baseline (staging manifest: digests, versions, origin
    /// stamps) existed and was erased.
    pub baseline_cleared: bool,
}

/// Escape hatch for wedged sync state: erase the LOCAL synced copies and the sync
/// baseline so the next pull rebuilds cleanly from the cloud mirror. Deliberately
/// destructive, gated caller-side on a confirmation warning that local-only state
/// inside those files is lost; vault secrets and sealed restore generations are
/// NOT touched. Needs no session key — it never reads the cloud.
#[tauri::command]
#[specta::specta]
pub fn sync_clear_local_data() -> Result<SyncClearLocalDto, String> {
    let staging = staging_dir().ok_or_else(|| "sync staging directory unavailable".to_string())?;
    let paths = ImportPaths::from_platform().map_err(|e| e.to_string())?;
    let report = clear_local_sync_data(&staging, &paths).map_err(|e| e.to_string())?;
    Ok(SyncClearLocalDto {
        removed: report.removed,
        baseline_cleared: report.baseline_cleared,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use valkyriessh_core::sync::{LocalDirBackend, SyncBackend};
    use valkyriessh_core::user_sync::{push_selected, ENTRY_HOSTS};

    /// Issue #127 — `sync_push` delegates its backend interaction to
    /// [`push_selected`], so exercising that exit proves the real selective GUI
    /// path publishes the encrypted manifest mirror (conflict-safely) instead
    /// of leaving other devices' previews stale.
    /// Only the `State<GuiState>` host extraction is left to the live app — the
    /// bundle it builds feeds this same exit unchanged.
    #[tokio::test]
    async fn sync_push_path_publishes_the_manifest_mirror() {
        let dir = std::env::temp_dir().join(format!(
            "vsk-gui-push-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("epoch")
                .as_millis()
        ));
        let staging = dir.join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = valkyriessh_core::sync::SyncEngine::new(&staging);
        let backend = LocalDirBackend::new(dir.join("backend"));

        // Exactly what sync_push hands to the exit: an allowlisted bundle.
        let mut bundle = BTreeMap::new();
        bundle.insert(
            ENTRY_HOSTS.to_string(),
            b"[[hosts]]\nname = \"gui\"".to_vec(),
        );
        let selected = vec![ENTRY_HOSTS.to_string()];
        let outcome = push_selected(&engine, &backend, "gui-session-key", &selected, &bundle)
            .await
            .map_err(|e| e.to_string())
            .expect("selective GUI push");
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);
        assert!(
            outcome.is_clean(),
            "clean GUI push: {:?}",
            outcome.warnings()
        );

        // The mirror is published and openable with the session key — other
        // devices' `sync_preview` now plans against this remote state.
        let stored = backend
            .pull(valkyriessh_core::sync::MANIFEST_ENTRY)
            .await
            .expect("pull mirror")
            .expect("mirror must be published by the GUI push path");
        assert_eq!(&stored[..4], b"VSC1", "mirror stays sealed ciphertext");
        let mirror = engine
            .fetch_remote_manifest(&backend, "gui-session-key")
            .await
            .expect("fetch mirror")
            .expect("mirror present");
        assert!(mirror.entries.iter().any(|entry| entry.id == ENTRY_HOSTS));

        std::fs::remove_dir_all(&dir).ok(); // best-effort cleanup
    }

    /// Issue #170 — the push preview target never carries credentials: userinfo
    /// embedded in a WebDAV URL is stripped, plain URLs pass through untouched.
    #[test]
    fn redacted_target_url_strips_userinfo() {
        assert_eq!(
            super::redact_url("https://user:s3cret@example.com/sync"),
            "https://example.com/sync"
        );
        assert_eq!(
            super::redact_url("https://alice@example.com/sync?deep=1"),
            "https://alice@example.com/sync?deep=1".replace("alice@", "")
        );
        assert_eq!(
            super::redact_url("http://example.local:8082/dav"),
            "http://example.local:8082/dav"
        );
        // No scheme at all — returned as-is; the config validation rejects those.
        assert_eq!(super::redact_url("not a url"), "not a url");
    }
}
