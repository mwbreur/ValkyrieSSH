//! Encrypted sync history — immutable restore points and rollback (issue 106).
//!
//! Every successful push can seal a *generation*: the exported payloads of that
//! round trip, encrypted with the session sync key into one opaque blob file
//! plus a plaintext JSON sidecar carrying only non-secret metadata (generation
//! id, timestamp, entry counts per category). The server — and any observer of
//! this directory — never sees secret values: payloads are sealed with the same
//! `VSC1` envelope as remote sync blobs ([`crate::sync::encrypt_blob`]), and the
//! sidecar contains counts, timestamps, and ids only.
//!
//! Durability rules (mirroring issue 85's staging discipline):
//! * every file is written atomically (temp + fsync + rename);
//! * a generation is restorable only when its blob **and** its sidecar both
//!   exist and agree on size — an interrupted write can therefore never be
//!   listed or restored;
//! * listing verifies each candidate structurally and skips anything broken;
//! * retention is bounded: [`RetentionPolicy`] caps the number of generations
//!   and their total bytes, pruned oldest-first only after a new generation is
//!   durably on disk.
//!
//! Rollback reuses the import planner, never a fork: [`preview_restore`] runs
//! [`crate::user_sync::plan_import`] against current local state without writing
//! anything, and [`apply_restore`] goes through the same
//! [`crate::user_sync::apply_import`] transaction path — refusing outright when
//! the plan would remove or overwrite local entries and the caller has not
//! confirmed (issue 106 acceptance: preview cancellable, restore atomic or prior
//! state intact, no silent deletes/overwrites).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::vault;
use crate::sync::{
    atomic_write_file, decrypt_blob, encrypt_blob, is_sealed_blob, Manifest, SyncEngine,
};
use crate::user_sync::{
    apply_import, plan_import, ImportAction, ImportPaths, ImportReport, SyncPlan, ENTRY_HOSTS,
    ENTRY_SETTINGS, ENTRY_VAULT_REFS,
};

/// Sibling of the staging folder (`…/sync/history`) that holds restore points.
pub const HISTORY_DIR_NAME: &str = "history";
/// Suffix of the sealed payload blob of a generation.
const BLOB_SUFFIX: &str = ".blob.enc";
/// Suffix of the plaintext JSON completion sidecar of a generation.
const META_SUFFIX: &str = ".meta.json";
/// Sidecar format version — bump when [`GenerationMeta`] changes shape.
const SCHEMA_VERSION: u32 = 1;

/// Everything that can go wrong with restore points, as one typed error so the
/// frontends can branch on key-vs-corruption-vs-confirmation without parsing
/// strings. Wrong key and corrupted blob are deliberately indistinguishable at
/// the GCM layer (invariant 2 of user sync) and share [`Self::DecryptFailed`].
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    /// No generation with this id exists under the history directory.
    #[error("restore generation {0:?} not found")]
    GenerationNotFound(String),
    /// A generation's files exist but are incomplete or inconsistent — an
    /// interrupted write. Never restorable, never listed.
    #[error("restore generation {0:?} is incomplete (interrupted write) and is not restorable")]
    Incomplete(String),
    /// The sealed restore blob could not be opened: the session sync key is
    /// wrong or the stored generation is corrupted. The key is never on disk.
    #[error(
        "restore data could not be opened — the sync key is wrong or the \
            stored generation is corrupted; re-enter this session's sync key"
    )]
    DecryptFailed,
    /// Sealing a new generation failed (local crypto/engine problem).
    #[error("sealed restore blob could not be created")]
    SealFailed,
    /// The generation's payload stream parsed to a structurally invalid layout.
    #[error("restore payload stream is structurally invalid")]
    Corrupted,
    /// Apply was refused: the previewed plan would remove or overwrite local
    /// entries and `confirmed` was not set. Nothing was written.
    #[error(
        "restore blocked: this plan would remove or overwrite local \
            entries — review the preview and confirm to proceed"
    )]
    NotConfirmed,
    /// The import transaction engine itself failed mid-apply (disk, config).
    #[error("restoring the generation failed: {0}")]
    Apply(#[from] anyhow::Error),
}

/// Result alias for the restore-point APIs.
pub type HistoryResult<T> = Result<T, HistoryError>;

/// Non-secret metadata describing one restore point. Persisted as the sidecar;
/// contains counts, timestamps and ids only — never payload bytes or key
/// material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationMeta {
    /// Sidecar format version ([`SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Unique id; also the file-name stem under the history directory.
    pub generation_id: String,
    /// Creation time (unix milliseconds), stamped at record time.
    pub created_at_ms: i64,
    /// Entry counts per allowlisted category — see [`CategoryCounts`].
    pub counts: CategoryCounts,
    /// Exact size of the sealed blob file; a mismatch means an interrupted or
    /// tampered write and disqualifies the generation from listing.
    pub sealed_bytes: usize,
}

/// How many allowlisted entries each category contributed to the generation.
/// `None` = the category was not part of this generation; `Some(n)` = n entries
/// (for `settings`, that is 0 or 1 — one settings subset blob at most).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CategoryCounts {
    /// Synced host count parsed from the hosts payload.
    pub hosts: Option<usize>,
    /// Present (1) or absent (None/0).
    pub settings: Option<usize>,
    /// Vault-reference name count parsed from the vault-refs payload.
    pub vault_refs: Option<usize>,
}

/// Blob-file path of a generation inside `dir`.
fn blob_path(dir: &Path, generation_id: &str) -> PathBuf {
    dir.join(format!("{generation_id}{BLOB_SUFFIX}"))
}

/// Sidecar path of a generation inside `dir`.
fn meta_path(dir: &Path, generation_id: &str) -> PathBuf {
    dir.join(format!("{generation_id}{META_SUFFIX}"))
}

/// A fresh unique generation id: wall-clock millis plus 4 random bytes (hex),
/// so two records inside the same millisecond never collide. Only
/// `[a-z0-9-]` characters — always a safe file-name stem.
fn new_generation_id() -> String {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let rand = vault::random_bytes::<4>();
    let mut hex = String::with_capacity(8);
    for b in rand {
        use std::fmt::Write as _;
        // `write!` on a String is infallible.
        let _ = write!(hex, "{b:02x}");
    }
    format!("gen-{now_ms}-{hex}")
}

/// Serialize the payload map into the sealed stream: sorted entries of
/// `[u32 id_len][id][u32 data_len][data]` (BTreeMap iteration is already
/// sorted). Length-prefixed so decoding can verify exact boundaries.
fn encode_payloads(payloads: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut buf = Vec::new();
    for (id, data) in payloads {
        buf.extend_from_slice(&(id.len() as u32).to_le_bytes());
        buf.extend_from_slice(id.as_bytes());
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
        buf.extend_from_slice(data);
    }
    buf
}

/// Inverse of [`encode_payloads`]; `None` on any structural violation (trailing
/// bytes, bad lengths, oversized fields) so a corrupt stream never yields a
/// half-plausible payload map.
fn decode_payloads(bytes: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    const LEN_BYTES: usize = 4;
    let mut out = BTreeMap::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        if rest.len() < 2 * LEN_BYTES {
            return None;
        }
        let id_len = u32::from_le_bytes(rest[..LEN_BYTES].try_into().ok()?) as usize;
        rest = &rest[LEN_BYTES..];
        if id_len > rest.len() {
            return None;
        }
        let (id_raw, tail) = rest.split_at(id_len);
        let id = String::from_utf8(id_raw.to_vec()).ok()?;
        rest = tail;
        if rest.len() < LEN_BYTES {
            return None;
        }
        let data_len = u32::from_le_bytes(rest[..LEN_BYTES].try_into().ok()?) as usize;
        rest = &rest[LEN_BYTES..];
        if data_len > rest.len() {
            return None;
        }
        let (data, tail) = rest.split_at(data_len);
        rest = tail;
        out.insert(id, data.to_vec());
    }
    Some(out)
}

/// Wall-clock millis for sidecar stamps.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        .try_into()
        .unwrap_or(i64::MAX)
}

/// Count entries per allowlisted category from the plaintext payloads — best
/// effort and purely informational: a payload that fails to parse yields `None`
/// for its category rather than an error, because recording must never be
/// blocked by counting.
fn category_counts(payloads: &BTreeMap<String, Vec<u8>>) -> CategoryCounts {
    let hosts = payloads
        .get(ENTRY_HOSTS)
        .and_then(|p| std::str::from_utf8(p).ok())
        .and_then(|text| toml::from_str::<toml::Value>(text).ok())
        .and_then(|value| {
            value
                .get("hosts")
                .and_then(toml::Value::as_array)
                .map(Vec::len)
        });
    let settings = payloads.contains_key(ENTRY_SETTINGS).then_some(1);
    let vault_refs = payloads
        .get(ENTRY_VAULT_REFS)
        .and_then(|p| std::str::from_utf8(p).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| {
            value
                .get("hosts_with_secret")
                .and_then(serde_json::Value::as_array)
                .map(Vec::len)
        });
    CategoryCounts {
        hosts,
        settings,
        vault_refs,
    }
}

/// Platform default history directory: `<app config>/sync/history` — the
/// sibling of the sync staging folder ([`crate::sync::staging_dir`]).
pub fn sync_history_dir() -> Option<PathBuf> {
    crate::utils::platform::app_config_dir().map(|d| d.join("sync").join(HISTORY_DIR_NAME))
}

/// Seal one generation and persist it under `dir`: blob first, completion
/// sidecar second, both atomic (temp + fsync + rename). A crash anywhere leaves
/// either nothing or a blob without a sidecar — which [`list_history`] and
/// [`verify_generation`] both reject, so interrupted writes are never
/// restorable. Pruning of older generations happens only after this record is
/// durably on disk (see [`prune_history`], wired in with retention).
pub fn record_generation(
    dir: &Path,
    master_key: &str,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<GenerationMeta> {
    record_with_retention(dir, master_key, payloads, &RetentionPolicy::default())
}

/// Record a generation with an explicit [`RetentionPolicy`] (the count/byte cap
/// knob), pruning oldest generations *after* the new one is durably written.
pub fn record_with_retention(
    dir: &Path,
    master_key: &str,
    payloads: &BTreeMap<String, Vec<u8>>,
    policy: &RetentionPolicy,
) -> Result<GenerationMeta> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("creating sync history dir {}", dir.display()))?;
    let generation_id = new_generation_id();
    let sealed = encrypt_blob(&encode_payloads(payloads), master_key)
        .map_err(|_| HistoryError::SealFailed)?;
    atomic_write_file(&blob_path(dir, &generation_id), &sealed)
        .with_context(|| format!("writing sealed restore blob {}", generation_id))?;
    let meta = GenerationMeta {
        schema_version: SCHEMA_VERSION,
        generation_id: generation_id.clone(),
        created_at_ms: now_ms(),
        counts: category_counts(payloads),
        sealed_bytes: sealed.len(),
    };
    // The sidecar is the completion marker and is written last: an interrupted
    // record leaves a blob with no sidecar, which listing rejects.
    let text = serde_json::to_string_pretty(&meta).context("serializing generation metadata")?;
    atomic_write_file(&meta_path(dir, &generation_id), text.as_bytes())
        .with_context(|| format!("writing generation sidecar {}", generation_id))?;
    // Retention only runs once the new generation is durably on disk — a failed
    // record can never have already pruned the history it was meant to extend.
    prune_history(dir, policy);
    Ok(meta)
}

/// Load and validate the sidecar of one generation. Missing or malformed
/// sidecars surface as [`HistoryError::GenerationNotFound`] /
/// [`HistoryError::Incomplete`]; ids with anything but `[A-Za-z0-9-]` are
/// rejected outright so a caller-supplied id can never escape `dir`.
fn load_meta_checked(dir: &Path, generation_id: &str) -> HistoryResult<GenerationMeta> {
    if generation_id.is_empty()
        || !generation_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(HistoryError::GenerationNotFound(generation_id.to_string()));
    }
    let path = meta_path(dir, generation_id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| HistoryError::GenerationNotFound(generation_id.to_string()))?;
    let meta: GenerationMeta = serde_json::from_str(&text)
        .map_err(|_| HistoryError::Incomplete(generation_id.to_string()))?;
    if meta.schema_version != SCHEMA_VERSION || meta.generation_id != generation_id {
        return Err(HistoryError::Incomplete(generation_id.to_string()));
    }
    Ok(meta)
}

/// Enumerate every *complete* generation under `dir`, newest first. A candidate
/// counts as complete only when its sidecar parses, its id matches the file
/// stem, and its blob exists at exactly the recorded size with a valid `VSC1`
/// envelope header — corrupt, truncated, or half-written candidates are skipped,
/// never listed (issue 106 acceptance). No key material is involved: this is a
/// structural check only.
fn completed_generations(dir: &Path) -> Vec<GenerationMeta> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(id) = stem.strip_suffix(META_SUFFIX) else {
            continue;
        };
        let Ok(meta) = load_meta_checked(dir, id) else {
            continue; // corrupt or mismatched sidecar: skip silently
        };
        let Ok(blob) = std::fs::read(blob_path(dir, id)) else {
            continue; // blob missing — interrupted write
        };
        if blob.len() != meta.sealed_bytes || !is_sealed_blob(&blob) {
            continue; // size mismatch or not a sealed envelope
        }
        out.push(meta);
    }
    out.sort_by(|a, b| {
        (b.created_at_ms, &b.generation_id).cmp(&(a.created_at_ms, &a.generation_id))
    });
    out
}

/// List every restorable generation under `dir`, newest first. Corrupt or
/// interrupted candidates are skipped; the rest still list (issue 106: listing
/// tolerates corruption).
pub fn list_history(dir: &Path) -> Vec<GenerationMeta> {
    completed_generations(dir)
}

/// Open one generation with the session sync key and return its decrypted
/// payload map. Wrong key or corrupted blob → [`HistoryError::DecryptFailed`];
/// missing/incomplete files → [`HistoryError::GenerationNotFound`] /
/// [`HistoryError::Incomplete`]. The key is only borrowed, never stored.
pub fn verify_generation(
    dir: &Path,
    generation_id: &str,
    master_key: &str,
) -> HistoryResult<BTreeMap<String, Vec<u8>>> {
    let meta = load_meta_checked(dir, generation_id)?;
    let blob = std::fs::read(blob_path(dir, &meta.generation_id))
        .map_err(|_| HistoryError::Incomplete(generation_id.to_string()))?;
    if blob.len() != meta.sealed_bytes || !is_sealed_blob(&blob) {
        return Err(HistoryError::Incomplete(generation_id.to_string()));
    }
    let plaintext = decrypt_blob(&blob, master_key).map_err(|_| HistoryError::DecryptFailed)?;
    decode_payloads(&plaintext).ok_or(HistoryError::Corrupted)
}

/// Preview what restoring `generation_id` would do to current local state: the
/// generation's payloads are decrypted and run through the *same* planner as a
/// normal import ([`plan_import`] → [`SyncPlan`]), so additions, replacements,
/// removals, and conflicts render with the exact [`ImportAction`] summaries the
/// import preview already shows. Pure — nothing is written, and cancelling the
/// preview afterwards leaves local state untouched (issue 106 acceptance).
///
/// The plan deliberately runs against an *empty* manifest: any local file that
/// differs from the snapshot becomes [`ImportAction::Conflict`], so restoring
/// older state can never silently clobber drifted local files.
pub fn preview_restore(
    dir: &Path,
    generation_id: &str,
    master_key: &str,
    paths: &ImportPaths,
) -> HistoryResult<SyncPlan> {
    let payloads = verify_generation(dir, generation_id, master_key)?;
    Ok(plan_import(&Manifest::default(), &payloads, paths))
}

/// Restore a generation through the *same* transaction engine path as an import:
/// [`plan_import`] decides the changes and [`apply_import`] performs them (atomic
/// temp+rename writes per file, config transaction lock for settings). Refuses
/// with [`HistoryError::NotConfirmed`] when the plan would remove or overwrite
/// local entries (`Overwrite`/`Conflict`/`Delete`) and `confirmed` is false —
/// nothing is written in that case. Restore requires the same session sync key
/// that sealed the generation; a wrong key fails as [`HistoryError::DecryptFailed`]
/// before any write happens.
pub fn apply_restore(
    dir: &Path,
    generation_id: &str,
    master_key: &str,
    paths: &ImportPaths,
    confirmed: bool,
) -> HistoryResult<ImportReport> {
    let payloads = verify_generation(dir, generation_id, master_key)?;
    let plan = preview_restore(dir, generation_id, master_key, paths)?;
    let destructive = plan.changes.iter().any(|c| {
        matches!(
            c.action,
            ImportAction::Overwrite | ImportAction::Conflict { .. } | ImportAction::Delete
        )
    });
    if !confirmed && destructive {
        return Err(HistoryError::NotConfirmed);
    }
    apply_import(&plan, &payloads, paths, confirmed).map_err(HistoryError::Apply)
}

/// The push-path hook (issue 106): called once after a remote push succeeded,
/// seals the pushed payloads as a restore point in the history directory that is
/// the *sibling of the engine's staging root* (`…/sync/history`). Returns the
/// new generation's metadata; retention pruning runs inside [`record_generation`]
/// only after this record is durable.
pub fn record_after_push(
    engine: &SyncEngine,
    master_key: &str,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<GenerationMeta> {
    let staging = engine.staging_dir();
    let base = staging.parent().unwrap_or(staging);
    record_generation(&base.join(HISTORY_DIR_NAME), master_key, payloads)
}

/// How much sync history one machine keeps. Small caps on purpose: restore
/// points are snapshots of config exports, not a backup archive.
#[derive(Debug, Clone)]
pub struct RetentionPolicy {
    /// Maximum number of complete generations kept; oldest beyond the cap are
    /// pruned after each successful record. `0` disables history entirely.
    pub max_generations: usize,
    /// Upper bound on the combined size of the sealed blob files; oldest
    /// generations are pruned until the total fits (the newest generation is
    /// never pruned by this guard).
    pub max_total_bytes: u64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_generations: 10,
            max_total_bytes: 50 * 1024 * 1024, // 50 MiB
        }
    }
}

/// Best-effort removal of crash debris inside the history directory only:
/// atomic-write temp leftovers (`*.tmp`) and half-finished generations (a blob
/// with no sidecar, or a sidecar whose blob never landed). Never touches whole
/// completed generations.
fn sweep_interrupted_leftovers(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_orphan = if name.ends_with(".tmp") {
            true // deterministic leftover of an interrupted atomic write
        } else if let Some(stem) = name.strip_suffix(BLOB_SUFFIX) {
            !meta_path(dir, stem).exists() // blob without a completion marker
        } else if let Some(stem) = name.strip_suffix(META_SUFFIX) {
            !blob_path(dir, stem).exists() // sidecar whose blob never landed
        } else {
            false
        };
        if is_orphan {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Enforce the retention policy: prune whole completed generations oldest-first
/// until the count fits [`RetentionPolicy::max_generations`], then until the
/// combined blob size fits `max_total_bytes` (the newest generation always
/// survives). Returns how many complete generations were removed. Incomplete
/// candidates and crash debris are swept separately and never counted — cap
/// pruning only ever removes whole completed generations (issue 106).
pub fn prune_history(dir: &Path, policy: &RetentionPolicy) -> usize {
    sweep_interrupted_leftovers(dir);
    let mut gens = completed_generations(dir); // newest first ⇒ pop() is oldest
    let mut removed = 0usize;
    while gens.len() > policy.max_generations {
        if let Some(oldest) = gens.pop() {
            let _ = std::fs::remove_file(blob_path(dir, &oldest.generation_id));
            let _ = std::fs::remove_file(meta_path(dir, &oldest.generation_id));
            removed += 1;
        }
    }
    let mut total: u64 = gens.iter().map(|m| m.sealed_bytes as u64).sum();
    while gens.len() > 1 && total > policy.max_total_bytes {
        if let Some(oldest) = gens.pop() {
            total = total.saturating_sub(oldest.sealed_bytes as u64);
            let _ = std::fs::remove_file(blob_path(dir, &oldest.generation_id));
            let _ = std::fs::remove_file(meta_path(dir, &oldest.generation_id));
            removed += 1;
        }
    }
    removed
}
