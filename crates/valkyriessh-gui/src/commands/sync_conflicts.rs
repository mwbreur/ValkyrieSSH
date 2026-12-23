//! GUI IPC commands for the sync conflict ledger (issue 292). Concurrent
//! cross-device edits are recorded — both sides preserved, metadata plus any
//! stashed blob copy — until the user resolves them explicitly; a merge never
//! discards a revision as a side effect. These two thin commands expose the core
//! ledger to the settings screen: list (no key, no network, zero writes) and
//! resolve (an explicit user choice that removes the record; optionally promotes
//! the dropped side's revision metadata so the next sync round converges on it).

use serde::Serialize;

use crate::commands::sync::sync_engine;
use valkyriessh_core::sync::ConflictRecord;

/// One preserved divergence for the settings list — provenance metadata only,
/// never payload bytes or key material.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConflictDto {
    /// Synced entry id (e.g. `hosts`, `settings`).
    pub id: String,
    /// Unix ms when the divergence was recorded (refreshed on re-observation).
    pub recorded_at_ms: i64,
    /// Device stamp of the side the merge kept.
    pub kept_origin: String,
    /// `version_ms` of the kept side.
    pub kept_version_ms: i64,
    /// Device stamp of the preserved-but-losing side.
    pub dropped_origin: String,
    /// `version_ms` of the dropped side.
    pub dropped_version_ms: i64,
    /// Stashed ciphertext copy of the kept side, when one survived (filename
    /// under the staging `conflicts/` dir) — null when no copy was preserved.
    pub kept_blob: Option<String>,
    /// Stashed ciphertext copy of the dropped side, when one survived.
    pub dropped_blob: Option<String>,
}

impl From<&ConflictRecord> for ConflictDto {
    fn from(r: &ConflictRecord) -> Self {
        Self {
            id: r.id.clone(),
            recorded_at_ms: r.recorded_at_ms,
            kept_origin: r.kept.origin.clone(),
            kept_version_ms: r.kept.version_ms,
            dropped_origin: r.dropped.origin.clone(),
            dropped_version_ms: r.dropped.version_ms,
            kept_blob: r.kept_blob.clone(),
            dropped_blob: r.dropped_blob.clone(),
        }
    }
}

/// List every unresolved divergence recorded on this machine. Pure reads of the
/// local ledger — no sync key needed, nothing decrypted, zero writes.
#[tauri::command]
#[specta::specta]
pub fn sync_conflicts_list() -> Result<Vec<ConflictDto>, String> {
    let (engine, _backend) = sync_engine()?;
    Ok(engine
        .conflict_records()
        .map_err(|e| e.to_string())?
        .iter()
        .map(ConflictDto::from)
        .collect())
}

/// Resolve one recorded divergence explicitly. `restore_dropped` promotes the
/// dropped side's revision metadata into the manifest (re-stamped strictly
/// newer so every device converges on it at the next sync round; its payload
/// returns when the origin device pushes that content). Returns whether a
/// record existed for `entry_id`. Local-only: convergence rides the normal
/// next-round mirror push — nothing here touches the network.
#[tauri::command]
#[specta::specta]
pub async fn sync_resolve_conflict(
    entry_id: String,
    restore_dropped: bool,
) -> Result<bool, String> {
    let (engine, _backend) = sync_engine()?;
    engine
        .resolve_conflict(&entry_id, restore_dropped)
        .await
        .map_err(|e| e.to_string())
}
