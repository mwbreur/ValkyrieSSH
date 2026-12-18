//! Headless background-sync round for the Android OS scheduler (#169 remainder,
//! tracking #182). The in-process timer of issue #99 dies when Android suspends or
//! kills the app; this module carries the SAME one-round discipline over to a
//! WorkManager worker thread that survives process death and reboots: read config,
//! honour `enabled`/`background_sync`, self-throttle to `sync_interval_mins`, push
//! the selected entries with the session key restored from the Keystore-backed
//! secret store — never touching Tauri state or emitting UI events. The Rust side
//! owns every decision so the Kotlin scheduler stays a thin trigger (design §4).
//! rounds ALSO honour `persisted_session_key`: an orphaned seal left behind by a
//! failed delete must never drive background activity while the user opted out (#188).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::Mutex;

use valkyriessh_core::config::app_config::load_app_config;
use valkyriessh_core::user_sync::{build_export_bundle, push_selected, SyncedSettings};

/// Persisted beside the encrypted sync staging data. WorkManager can start a
/// fresh process after Android kills the app, so an in-memory timestamp is not
/// sufficient to enforce the user's cadence across worker invocations.
const LAST_ROUND_FILE: &str = "background-last-success-ms";

/// Serialize rounds within this process. WorkManager's unique periodic work
/// prevents duplicate scheduled workers; this also protects against overlapping
/// JNI invocations in the same process.
static ROUND_LOCK: Mutex<()> = Mutex::const_new(());

/// Outcome of one headless round, mapped to JNI codes by android_init.rs.
#[derive(Debug)]
pub enum HeadlessRound {
    /// Not this round's job — the caller logs and returns without retry pressure.
    Skipped(String),
    /// A round ran: entry ids that were pushed, plus non-fatal backend warnings.
    Ran(Vec<String>, Vec<String>),
}

/// Pure cadence gate: `due` is true when no round has run yet (`last_ms == 0`) or
/// the configured interval has fully elapsed since the last one. Extracted so it
/// stays unit-testable without a device, clock control, or network.
pub fn cadence_due(last_ms: u64, now_ms: u64, interval_mins: u64) -> bool {
    last_ms == 0 || now_ms.saturating_sub(last_ms) >= interval_mins.saturating_mul(60_000)
}

/// Read the last successful round from app-private staging storage. Missing or
/// malformed state is treated as "never completed" so a damaged cache cannot
/// permanently disable background sync.
fn load_last_round_ms(staging: &Path) -> u64 {
    std::fs::read_to_string(staging.join(LAST_ROUND_FILE))
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

/// Persist a completed round using a same-directory temp file and rename. This
/// timestamp is not secret, but the directory is app-private. The file is only
/// advanced after the remote push succeeds; skipped/failed rounds leave it alone.
fn persist_last_round_ms(staging: &Path, timestamp_ms: u64) -> Result<(), String> {
    std::fs::create_dir_all(staging)
        .map_err(|e| format!("creating background-sync state directory: {e}"))?;
    let target = staging.join(LAST_ROUND_FILE);
    let temp = staging.join(format!("{LAST_ROUND_FILE}.tmp"));
    std::fs::write(&temp, format!("{timestamp_ms}\n"))
        .map_err(|e| format!("writing background-sync timestamp: {e}"))?;
    std::fs::File::open(&temp)
        .and_then(|file| file.sync_all())
        .map_err(|e| format!("syncing background-sync timestamp: {e}"))?;
    std::fs::rename(&temp, &target)
        .map_err(|e| format!("committing background-sync timestamp: {e}"))?;
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The session key for a headless round (#169 remainder): on Android, whatever the
/// user opted to persist via `sync_key_persistence_set`; on every other platform
/// `None` — background rounds only ever run where a Keystore exists.
#[cfg(target_os = "android")]
fn restored_key() -> Option<String> {
    use valkyriessh_core::secrets::{android::AndroidKeystoreStore, SecretStore};
    let store = AndroidKeystoreStore::from_captured().ok()?;
    match store.load_secret(crate::commands::sync::PERSISTED_SESSION_KEY_NAME) {
        Ok(Some(bytes)) => String::from_utf8(bytes).ok(),
        _ => None,
    }
}

#[cfg(not(target_os = "android"))]
fn restored_key() -> Option<String> {
    None
}

/// One push round — the headless twin of the desktop `run_background_round`: same
/// config gates, same bundle construction, same `push_selected` — minus Tauri state
/// and UI events (nothing is listening on a worker thread). Vault reference names
/// need the app's unlocked in-memory vault, so a headless round carries hosts +
/// settings only and drops `vault-refs` from the entry list rather than sealing
/// stale references (#182 keeps this limitation honest in the UI text). A missing
/// opt-in persisted key is an expected skip; actual backend failures remain errors
/// so WorkManager can retry them.
pub async fn run_once() -> Result<HeadlessRound, String> {
    let _round_guard = ROUND_LOCK.lock().await;
    let app = load_app_config(None).map_err(|e| format!("loading config: {e}"))?;
    let cs = &app.cloud_sync;
    if !cs.enabled {
        return Ok(HeadlessRound::Skipped("cloud sync disabled".to_string()));
    }
    if !cs.background_sync {
        return Ok(HeadlessRound::Skipped("background sync off".to_string()));
    }
    // #188: the persisted-key flag is the source of truth for "a seal may be
    // used". An orphaned Keystore entry (failed delete, or a seal whose config
    // save then failed) must NOT drive OS-scheduled rounds while the user has
    // persistence off — Settings would say one thing and the worker do another.
    if !cs.persisted_session_key {
        return Ok(HeadlessRound::Skipped(
            "session-key persistence off — stored seal not eligible (issue #188)".to_string(),
        ));
    }
    let staging = valkyriessh_core::sync::staging_dir()
        .ok_or_else(|| "cannot locate the cloud-sync staging directory".to_string())?;
    let now = now_ms();
    if !cadence_due(load_last_round_ms(&staging), now, cs.sync_interval_mins) {
        return Ok(HeadlessRound::Skipped("cadence not due yet".to_string()));
    }
    let Some(key) = restored_key() else {
        return Ok(HeadlessRound::Skipped(
            "no persisted session key — enable \"keep the session key\" (Settings › Cloud sync) first"
                .to_string(),
        ));
    };
    let hosts =
        valkyriessh_core::config::load_all_hosts().map_err(|e| format!("loading hosts: {e}"))?;
    let settings = SyncedSettings::from_config(&app);
    let entries: Vec<String> = cs
        .sync_entries
        .iter()
        .filter(|id| id.as_str() != valkyriessh_core::user_sync::ENTRY_VAULT_REFS)
        .cloned()
        .collect();
    let bundle = build_export_bundle(&hosts, Some(&settings), None)
        .map_err(|e| format!("building the sync export bundle: {e}"))?;
    let (engine, backend) = crate::commands::sync::sync_engine()
        .map_err(|e| format!("sync engine unavailable: {e}"))?;
    let outcome = push_selected(&engine, backend.as_ref(), &key, &entries, &bundle)
        .await
        .map_err(|e| format!("background sync could not reach the backend: {e}"))?;
    persist_last_round_ms(&staging, now_ms())?;
    let warnings = outcome.warnings();
    Ok(HeadlessRound::Ran(outcome.pushed, warnings))
}

#[cfg(test)]
mod tests {
    use super::{cadence_due, load_last_round_ms, persist_last_round_ms, LAST_ROUND_FILE};

    #[test]
    fn first_round_is_always_due() {
        assert!(cadence_due(0, 1_000, 60));
    }

    #[test]
    fn round_waits_for_the_whole_interval() {
        // Last round at t=1s with a 60-minute cadence: 59 minutes elapsed is not
        // due; exactly the interval is.
        assert!(!cadence_due(1_000, 59 * 60_000, 60));
        assert!(cadence_due(1_000, 1_000 + 60 * 60_000, 60));
    }

    #[test]
    fn successful_round_timestamp_survives_a_fresh_process_read() {
        let dir = std::env::temp_dir().join(format!(
            "valkyriessh-headless-cadence-{}-{}",
            std::process::id(),
            1_234_567_u64
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_last_round_ms(&dir), 0);
        persist_last_round_ms(&dir, 12_345_678).expect("persist timestamp");

        // A second read models a new worker process: no static state is involved.
        let restored = load_last_round_ms(&dir);
        assert_eq!(restored, 12_345_678);
        assert!(!cadence_due(restored, 12_345_678 + 15 * 60_000, 60));
        assert!(cadence_due(restored, 12_345_678 + 60 * 60_000, 60));

        let _ = std::fs::remove_file(dir.join(LAST_ROUND_FILE));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn malformed_timestamp_is_treated_as_no_previous_round() {
        let dir = std::env::temp_dir().join(format!(
            "valkyriessh-headless-cadence-invalid-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create fixture directory");
        std::fs::write(dir.join(LAST_ROUND_FILE), "not-a-timestamp").expect("write fixture");
        assert_eq!(load_last_round_ms(&dir), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clock_jump_back_delays_instead_of_panicking() {
        // now < last (clock adjusted backwards): saturating math, the round waits
        // out the interval instead of underflowing.
        assert!(!cadence_due(9_000_000, 1_000, 60));
    }
}
