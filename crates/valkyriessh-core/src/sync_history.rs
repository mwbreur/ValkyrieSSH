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
//! * listing verifies each candidate structurally and skips anything broken.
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

use serde::{Deserialize, Serialize};

use crate::config::vault;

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
    #[error("restore data could not be opened — the sync key is wrong or the \
            stored generation is corrupted; re-enter this session's sync key")]
    DecryptFailed,
    /// Sealing a new generation failed (local crypto/engine problem).
    #[error("sealed restore blob could not be created")]
    SealFailed,
    /// The generation's payload stream parsed to a structurally invalid layout.
    #[error("restore payload stream is structurally invalid")]
    Corrupted,
    /// Apply was refused: the previewed plan would remove or overwrite local
    /// entries and `confirmed` was not set. Nothing was written.
    #[error("restore blocked: this plan would remove or overwrite local \
            entries — review the preview and confirm to proceed")]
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
