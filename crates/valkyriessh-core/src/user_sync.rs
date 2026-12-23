//! User-facing cloud configuration sync orchestration (issue #66, phase 3).
//!
//! The [`crate::sync`] module is the engine: crypto envelopes, backends, the
//! manifest, and atomic primitives. This module is the *user surface* on top of
//! it — what may leave the machine, what an import would change locally, and
//! how the per-session sync key is handled. Three invariants hold everywhere
//! here (design doc §1/§2):
//!
//! 1. **Allowlist only.** Exactly three entry ids exist — `hosts`, `settings`
//!    (a selected UI/confirmations subset), and `vault-refs` (host *names* that
//!    have a stored secret). Anything else is rejected. No payload builder here
//!    ever emits passwords, private-key material, tokens, or session data; the
//!    export tests prove host secrets never leave.
//! 2. **The sync key is per-session and in-memory only.** It is a `&str`
//!    parameter of push/pull calls — never stored, never persisted, never part
//!    of any struct that outlives the call. Failures surface as a clear
//!    "wrong sync key or corrupted data" error ([`decrypt_payload`]).
//! 3. **Preview before overwrite.** [`plan_import`] describes every local
//!    change (create/overwrite/delete/conflict) *before* anything is written;
//!    [`apply_import`] refuses to clobber drifted local state unless the caller
//!    explicitly confirmed the previewed conflicts. Local writes go through the
//!    atomic temp+rename primitives from PR #90, and deletions propagate via
//!    the phase-3 tombstones ([`crate::sync::ManifestEntry::deleted`]).

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};

use crate::config::app_config::{persist_config_at, ConfirmationsConfig, UiConfig};
use crate::config::vault::SecretStore;
use crate::ssh::client::{Host, HostSource};
use crate::sync::{
    atomic_write_file, decrypt_blob, load_manifest, Manifest, MergeConflict, SyncEngine,
};

/// The complete set of entry ids that may ever sync (design doc §1). Any id
/// outside this list is rejected by [`push_allowlisted`] and ignored on import.
pub const ENTRY_HOSTS: &str = "hosts";
pub const ENTRY_SETTINGS: &str = "settings";
pub const ENTRY_VAULT_REFS: &str = "vault-refs";

/// Every allowlisted entry id, in a stable order.
pub fn allowed_entry_ids() -> &'static [&'static str] {
    &[ENTRY_HOSTS, ENTRY_SETTINGS, ENTRY_VAULT_REFS]
}

/// The sanitized selective-sync selection for ONE operation (issues #98/#151):
/// the allowlist narrowed to what this machine chose to sync. Built once per
/// preview/apply/pull and passed through every stage, so pull, conflict
/// planning and apply can never disagree about what the operation carries.
/// Deselected categories stay remote-only: their payloads are never downloaded
/// or decrypted, no tombstones are generated for them, and neither local nor
/// remote data is deleted just because a category is unchecked. The allowlist
/// stays the hard security boundary — [`Self::from_sync_entries`] can only ever
/// narrow it, never widen it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncSelection {
    /// Allowlisted ids this operation carries, in canonical order.
    pub selected: Vec<String>,
    /// Allowlisted ids the user deselected — skipped by pull, preview and apply.
    pub skipped: Vec<String>,
}

impl SyncSelection {
    /// Every allowlisted category selected (the pre-#98 behavior; restore
    /// previews and selection-insensitive tests use this).
    pub fn all() -> Self {
        Self {
            selected: allowed_entry_ids()
                .iter()
                .map(|id| (*id).to_string())
                .collect(),
            skipped: Vec::new(),
        }
    }

    /// Build from the raw `[cloud-sync] sync_entries` preference. Ids outside
    /// the allowlist are ignored (they can never ride); duplicates and empties
    /// collapse; the result is always a subset of [`allowed_entry_ids`].
    pub fn from_sync_entries(sync_entries: &[String]) -> Self {
        let selected: Vec<String> = allowed_entry_ids()
            .iter()
            .filter(|id| sync_entries.iter().any(|e| e.trim() == **id))
            .map(|id| (*id).to_string())
            .collect();
        let skipped: Vec<String> = allowed_entry_ids()
            .iter()
            .filter(|id| !selected.iter().any(|s| s == *id))
            .map(|id| (*id).to_string())
            .collect();
        Self { selected, skipped }
    }

    /// Whether `entry_id` rides this operation (allowlisted AND selected).
    pub fn is_selected(&self, entry_id: &str) -> bool {
        self.selected.iter().any(|id| id == entry_id)
    }
}

// ---------------------------------------------------------------------------
// Payload builders — the allowlist filter (invariant 1)
// ---------------------------------------------------------------------------

/// The settings subset that may sync: UI preferences and confirmation prompts.
/// Deliberately a *selected* subset (design doc §1), never the whole config —
/// `[cloud-sync]` itself, security opt-ins, and anything secret-bearing stay
/// local. On import the two halves merge differently: `ui` applies wholesale,
/// while `confirmations` only ever moves in the *tightening* direction (#249)
/// — see [`write_local`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncedSettings {
    pub ui: UiConfig,
    pub confirmations: ConfirmationsConfig,
}

impl SyncedSettings {
    /// Extract the syncable subset from a full config.
    pub fn from_config(config: &crate::config::app_config::AppConfig) -> Self {
        Self {
            ui: config.ui.clone(),
            confirmations: config.confirmations.clone(),
        }
    }
}

/// TOML container mirroring `hosts.toml`'s on-disk shape.
#[derive(Debug, Default, Serialize, Deserialize)]
struct HostsExport {
    #[serde(default)]
    hosts: Vec<Host>,
}

/// Serialise the host list for export.
///
/// Defence in depth: [`Host::password`] is already `skip_serializing`, but the
/// password field is *cleared* here as well so no future serde change can ever
/// leak it. Every host travels (#183) — including entries loaded from this
/// machine's `~/.ssh/config`; on the receiving side they arrive as ordinary
/// app-managed records with their key paths remapped for the local platform.
pub fn hosts_payload(hosts: &[Host]) -> Result<Vec<u8>> {
    let clean: Vec<Host> = hosts
        .iter()
        .map(|h| {
            let mut clean = h.clone();
            clean.password = None; // never leaves the machine, even defensively
            clean
        })
        .collect();
    let file = HostsExport { hosts: clean };
    Ok(toml::to_string_pretty(&file)
        .context("serializing hosts sync payload")?
        .into_bytes())
}

/// Make an incoming hosts payload usable on *this* machine (#183):
///
/// - every arrived entry becomes app-managed ([`HostSource::Manual`]) so it persists in
///   `hosts.toml` and rides along on this machine's next push — entries that originated
///   from another machine's `~/.ssh/config` therefore arrive as ordinary synced records;
/// - SSH key paths that point into another machine's user profile (e.g.
///   `C:\Users\someone\.ssh\id_ed25519`, or a WSL `/mnt/c/...` mount from a different box)
///   and do not resolve here are rewritten to `~/.ssh/<file>`, which is expanded against
///   the local home directory at connection time.
///
/// Paths that already exist on this machine are kept verbatim (a WSL host can legitimately
/// reach its Windows-side keys), paths without an `.ssh` segment are never touched, and a
/// payload that fails to parse passes through unchanged so existing error surfaces stay.
pub fn normalize_imported_hosts(payload: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(payload) else {
        return payload.to_vec();
    };
    let Ok(mut file) = toml::from_str::<HostsExport>(text) else {
        return payload.to_vec();
    };
    for host in &mut file.hosts {
        host.source = HostSource::Manual;
        if let Some(path) = host.identity_file.take() {
            host.identity_file = Some(remap_foreign_ssh_path(&path));
        }
        if let Some(path) = host.certificate_file.take() {
            host.certificate_file = Some(remap_foreign_ssh_path(&path));
        }
    }
    match toml::to_string_pretty(&file) {
        Ok(serialized) => serialized.into_bytes(),
        Err(_) => payload.to_vec(),
    }
}

/// Rewrite one key path so it resolves on the importing machine. Splitting is done by hand
/// across both separators because a Windows-style path (`C:\Users\...`) is a single opaque
/// component to Linux's `Path` — and vice versa — so component matching alone would miss it.
fn remap_foreign_ssh_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return path.to_string();
    }
    let segments: Vec<&str> = trimmed
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .collect();
    // Only paths that live in an `.ssh` directory are candidates; project keys,
    // agent sockets and similar stay exactly as the source machine recorded them.
    if !segments.iter().any(|s| s.eq_ignore_ascii_case(".ssh")) {
        return path.to_string();
    }
    // Already resolvable here (same WSL layout, copied key tree) — keep it.
    if std::path::Path::new(trimmed).exists() {
        return path.to_string();
    }
    match segments.last() {
        Some(last) if !last.eq_ignore_ascii_case(".ssh") => format!("~/.ssh/{last}"),
        // Path ends at the directory itself — there is no file to point at.
        _ => path.to_string(),
    }
}

/// Serialise the settings subset for export (TOML, same discipline as config).
pub fn settings_payload(settings: &SyncedSettings) -> Result<Vec<u8>> {
    Ok(toml::to_string_pretty(settings)
        .context("serializing settings sync payload")?
        .into_bytes())
}

/// Names of hosts that have a secret in the vault — *names only* (design doc
/// §1), across all host sources (#183). The secrets themselves never travel.
/// A locked or unavailable store yields an empty list rather than an error:
/// refs are informational.
pub fn vault_reference_names(hosts: &[Host], store: Option<&dyn SecretStore>) -> Vec<String> {
    let Some(store) = store else {
        return Vec::new();
    };
    hosts
        .iter()
        .filter(|h| matches!(store.lookup(&h.name), Ok(Some(_))))
        .map(|h| h.name.clone())
        .collect()
}

/// Serialise the vault *reference* list (host names only).
pub fn vault_refs_payload(names: &[String]) -> Result<Vec<u8>> {
    #[derive(Serialize)]
    struct Refs {
        hosts_with_secret: Vec<String>,
    }
    let refs = Refs {
        hosts_with_secret: names.to_vec(),
    };
    Ok(serde_json::to_string_pretty(&refs)
        .context("serializing vault-refs payload")?
        .into_bytes())
}

/// Build the full export bundle: entry id → sealed-later plaintext payload.
/// Only allowlisted ids can appear; `settings`/`vault-refs` are optional.
pub fn build_export_bundle(
    hosts: &[Host],
    settings: Option<&SyncedSettings>,
    vault_ref_names: Option<&[String]>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut bundle = BTreeMap::new();
    bundle.insert(ENTRY_HOSTS.to_string(), hosts_payload(hosts)?);
    if let Some(settings) = settings {
        bundle.insert(ENTRY_SETTINGS.to_string(), settings_payload(settings)?);
    }
    if let Some(names) = vault_ref_names {
        bundle.insert(ENTRY_VAULT_REFS.to_string(), vault_refs_payload(names)?);
    }
    Ok(bundle)
}

/// The two durable effects of a push round, reported separately (issue #122):
/// what reached the remote backend, and whether this machine sealed a local
/// restore point covering it. They can diverge — entries pushed before a
/// mid-round failure are real on the backend but would otherwise leave no
/// history record pointing at them — so both halves travel back instead of
/// collapsing into one success/error bit. `Err` now means *nothing landed*:
/// partial success and restore-point failures come back as warnings inside an
/// `Ok`.
#[derive(Debug, Clone, Default)]
pub struct PushOutcome {
    /// Entry ids that reached the backend, in push order; empty when none did.
    pub pushed: Vec<String>,
    /// Set when a remote-side step failed *after* at least one entry landed —
    /// the first failing entry, plus any manifest-mirror failure on top.
    /// `None` means the remote half was fully clean.
    pub remote_error: Option<String>,
    /// Whether a sealed restore generation covers exactly `pushed`.
    pub history_recorded: bool,
    /// Why sealing failed although the push got through — surfaced as a UI
    /// warning, never as an error return that would mask durable backend state.
    pub history_error: Option<String>,
    /// Runtime degradation notices (issue #248): conditions the backend reports
    /// that weaken sync safety without failing this round — e.g. a WebDAV server
    /// ignoring RFC 4915 preconditions, where conditional writes silently
    /// degrade to unconditional overwrites — or cross-device merge conflicts
    /// recorded when two machines edited the same entry independently (issue #248).
    /// Warnings, never errors: the round itself may have been perfectly clean.
    pub notices: Vec<String>,
}

impl PushOutcome {
    /// True when nothing was reported — neither half diverged and the backend
    /// raised no degradation notice (includes no-op rounds).
    pub fn is_clean(&self) -> bool {
        self.remote_error.is_none() && self.history_error.is_none() && self.notices.is_empty()
    }

    /// Human-readable warning lines for UI surfaces (issue #122): partial-push
    /// and restore-point notices without error semantics, plus backend-reported
    /// degradation notices (issue #248) verbatim.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(err) = &self.remote_error {
            out.push(format!("push was only partially successful — {err}"));
        }
        if let Some(err) = &self.history_error {
            out.push(format!(
                "push succeeded but no local restore point was sealed — {err}"
            ));
        }
        out.extend(self.notices.iter().cloned());
        out
    }
}

/// Issue #248 first finding: turn each recorded cross-device merge conflict into one
/// human-readable warning line. These notices ride [`PushOutcome::notices`], so every
/// tracked push exit — the GUI push button, the TUI sync view, selective pushes —
/// surfaces a divergence instead of letting wall-clock ordering silently drop one
/// device's edit. The merge outcome itself is unchanged: deterministic newest-wins
/// still picks the winner, so all devices converge.
fn merge_conflict_notices(conflicts: &[MergeConflict]) -> Vec<String> {
    conflicts
        .iter()
        .map(|c| {
            format!(
                "sync conflict on entry {}: two devices edited it independently — the merge kept {}'s version (v{}) and dropped {}'s version (v{}); wall-clock ordering decided, so a skewed clock may have picked the wrong winner. Both revisions are preserved in the sync conflict ledger until you resolve it there.",
                c.id, c.kept_origin, c.kept_version_ms, c.dropped_origin, c.dropped_version_ms
            )
        })
        .collect()
}

/// One tracked round trip (issue #122): fetch → merge → per-entry push, tracking
/// exactly which entries landed before a mid-round backend failure. This is the
/// same sequence [`SyncEngine::sync_with_backend`] runs, minus its blind
/// all-or-nothing error handling: the encrypted manifest mirror is published
/// once at least one entry got through (issues #102 and #128), and a mirror
/// failure joins `remote_error` rather than replacing an entry failure.
async fn push_round(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<(Vec<String>, Option<String>, Vec<String>)> {
    // Remote state first — so the merges below see what other devices did. A
    // failure here happens before anything is pushed, so it stays a hard error.
    // The merge persists (issue #268) and its cross-device conflicts are recorded
    // for surfacing (issue #248 first finding): winner selection is unchanged, but
    // an edit dropped by wall-clock ordering becomes a visible warning instead of
    // vanishing without a trace.
    // Issue #292: the same fetch-merge also records every divergence in the
    // staging conflict ledger — both sides stay preserved (metadata plus a
    // stashed blob copy where one survives) until the user resolves it.
    let mut conflicts: Vec<MergeConflict> = Vec::new();
    if let Some((_, recorded)) = engine.fetch_merge_record(backend, master_key).await? {
        conflicts = recorded;
    }
    let mut pushed: Vec<String> = Vec::new();
    let mut remote_error: Option<String> = None;
    for (id, plaintext) in entries {
        match engine.push_entry(backend, id, plaintext, master_key).await {
            Ok(()) => pushed.push(id.clone()),
            Err(e) => {
                // Stop at the first failure: later entries stay local, earlier
                // ones are already durable on the backend. Which half diverged
                // is reported by the caller, not hidden (issue #122).
                // Flatten every error layer (issue #198 wraps remote failures
                // with recovery context) — Display alone would drop the cause.
                remote_error = Some(format!("entry {id:?}: {}", flatten_error(&e)));
                break;
            }
        }
    }
    if !pushed.is_empty() {
        if let Err(e) = engine.push_manifest_mirror(backend, master_key).await {
            let mirror_err = format!("manifest mirror: {e}");
            remote_error = Some(match remote_error {
                None => mirror_err,
                Some(prev) => format!("{prev}; {mirror_err}"),
            });
        }
    }
    // Issue #248: a remote that ignores RFC 4915 preconditions turns every
    // conditional write into an unconditional overwrite — surface the backend's
    // verdict as a warning instead of letting two devices silently clobber each
    // other. The backend probes once per host and caches the verdict.
    let mut notices = match backend.precondition_warning().await {
        Some(warning) => vec![warning],
        None => Vec::new(),
    };
    // Issue #248 first finding: cross-device divergences recorded at fetch-merge
    // time ride out as warnings — newest-wins still decided the winner, but the
    // dropped side is named instead of staying silent.
    notices.extend(merge_conflict_notices(&conflicts));
    Ok((pushed, remote_error, notices))
}

/// One line that keeps *every* layer of an anyhow error. The tracked round
/// trip reports failures as plain strings (issue #122), and push errors now
/// carry wrapped recovery context (issue #198) — formatting with Display
/// alone would drop the underlying cause from every surfaced message.
fn flatten_error(err: &anyhow::Error) -> String {
    let mut parts: Vec<String> = Vec::new();
    for layer in err.chain() {
        let text = layer.to_string();
        if text.is_empty() || parts.last().is_some_and(|last| *last == text) {
            continue; // skip empty layers and repeated context strings
        }
        parts.push(text);
    }
    if parts.is_empty() {
        return "unknown error".to_string();
    }
    parts.join(": ")
}

/// Shared tail of both push exits (issue #122): decide error-vs-warning, then
/// seal a restore generation for exactly the entries that reached the backend —
/// a partial round records what was pushed, so those blobs stay recoverable
/// instead of being stranded on the remote with no local history record.
/// Issue #248: backend degradation notices ride through to the outcome as
/// warnings; a fully failed push keeps the `Err` contract and drops them.
fn finish_round(
    engine: &SyncEngine,
    master_key: &str,
    entries: &BTreeMap<String, Vec<u8>>,
    pushed: Vec<String>,
    remote_error: Option<String>,
    notices: Vec<String>,
) -> Result<PushOutcome> {
    if pushed.is_empty() {
        // Nothing landed: a fully failed push keeps the old contract — `Err`,
        // nothing recorded locally. An empty round (nothing selected/pushed)
        // is a clean no-op.
        return match remote_error {
            Some(err) => Err(anyhow::anyhow!("{err}")),
            None => Ok(PushOutcome::default()),
        };
    }
    let sealed: BTreeMap<String, Vec<u8>> = entries
        .iter()
        .filter(|(id, _)| pushed.iter().any(|landed| landed.as_str() == id.as_str()))
        .map(|(id, bytes)| (id.clone(), bytes.clone()))
        .collect();
    // Issue 106/122: seal after durability on the backend — but a sealing
    // failure is now a warning, never an `Err` that masks the successful push.
    let (history_recorded, history_error) =
        match crate::sync_history::record_after_push(engine, master_key, &sealed) {
            Ok(_) => (true, None),
            Err(e) => (false, Some(e.to_string())),
        };
    Ok(PushOutcome {
        pushed,
        remote_error,
        history_recorded,
        history_error,
        notices,
    })
}

/// Push every allowlisted payload through the engine as one shared sync round
/// trip (issue #102) with per-entry tracking (issue #122): fetch → merge → push
/// entries → conflict-safe manifest mirror, then seal a restore point for what
/// landed. Every manual push from any surface (the GUI push button, TUI) rides
/// this exit, so it publishes the encrypted remote manifest other devices
/// preview against instead of leaving their previews stale. Ids outside the
/// allowlist are rejected with a typed error — the export filter is enforced
/// here, at the only exit to a backend, not just in the builders above; the
/// reserved mirror id stays engine-internal and never travels as a payload.
pub async fn push_allowlisted(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<PushOutcome> {
    for id in payloads.keys() {
        anyhow::ensure!(
            allowed_entry_ids().contains(&id.as_str()),
            "sync entry {id:?} is not allowlisted — refusing to push"
        );
    }
    let (pushed, remote_error, notices) = push_round(engine, backend, master_key, payloads).await?;
    finish_round(engine, master_key, payloads, pushed, remote_error, notices)
}

/// Push only the entries this machine selected for sync (issue #98). `selected`
/// is the sanitized [`crate::config::app_config::CloudSyncConfig::sync_entries`]
/// list; ids in `payloads` that are not selected are skipped *before* any blob
/// is sealed or sent — an unselected entry never leaves the machine, and its
/// manifest entry stays untouched (other devices keep their copy). Ids outside
/// the core allowlist are still rejected outright: selection narrows the
/// allowlist, it never widens it. The round is tracked per entry (issue #122):
/// entries pushed before a failure are recorded in sync history, and remote/
/// history divergence surfaces as warnings on [`PushOutcome`], not a masked `Err`.
pub async fn push_selected(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    selected: &[String],
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<PushOutcome> {
    for id in payloads.keys() {
        anyhow::ensure!(
            allowed_entry_ids().contains(&id.as_str()),
            "sync entry {id:?} is not allowlisted — refusing to push"
        );
    }

    // Build the selected subset: only these entries are sealed or sent.
    let mut recorded = BTreeMap::new();
    for id in selected {
        if let Some(plaintext) = payloads.get(id) {
            recorded.insert(id.clone(), plaintext.clone());
        }
    }

    if recorded.is_empty() {
        return Ok(PushOutcome::default());
    }

    // Use the shared tracked round trip. Calling push_entry directly would
    // update only this machine's local manifest; it leaves the encrypted remote
    // mirror stale for every other device.
    let (pushed, remote_error, notices) =
        push_round(engine, backend, master_key, &recorded).await?;
    finish_round(engine, master_key, &recorded, pushed, remote_error, notices)
}

// ---------------------------------------------------------------------------
// Outgoing preview (issue #170) — plan BEFORE this device is pushed to cloud
// ---------------------------------------------------------------------------

/// What a push would do to one entry's *remote* state. The mirror of
/// [`ImportAction`] for the outgoing direction: rendered verbatim in the GUI
/// push preview, and nothing is written before the user has seen these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutgoingAction {
    /// The remote copy already carries exactly this payload — a no-op.
    Unchanged,
    /// The local payload differs from what was last published and the remote
    /// copy is not newer than this device's own publish: applying replaces the
    /// remote copy (or creates it when none exists yet).
    Replace,
    /// Another device published a newer/different version since this device
    /// last published (or the remote copy was never published from here).
    /// Applying would overwrite that device's update — explicit confirmation
    /// is required before replace.
    ConcurrentUpdate {
        remote_version_ms: i64,
        remote_digest: String,
    },
}

impl OutgoingAction {
    /// One-line human-readable summary for preview surfaces.
    pub fn summary(&self) -> String {
        match self {
            Self::Unchanged => "already up to date — nothing to push".to_string(),
            Self::Replace => "replace the remote copy with this device's version".to_string(),
            Self::ConcurrentUpdate {
                remote_version_ms,
                remote_digest,
            } => format!(
                "CONFLICT — updated on another device since this device last published \
                 (remote version {remote_version_ms}, digest {remote_digest}); \
                 confirmation required before replacing it"
            ),
        }
    }
}

/// One planned outgoing change: entry id + action.
#[derive(Debug, Clone)]
pub struct OutgoingChange {
    pub entry_id: String,
    pub action: OutgoingAction,
}

/// The full preview of a push: every selected entry's outgoing action plus the
/// concurrent updates that would need confirmation. `conflicts` is exactly the
/// subset whose action is [`OutgoingAction::ConcurrentUpdate`].
#[derive(Debug, Clone, Default)]
pub struct OutgoingPlan {
    pub changes: Vec<OutgoingChange>,
}

impl OutgoingPlan {
    /// Concurrent updates requiring explicit confirmation before [`push_selected`]
    /// will replace them.
    pub fn conflicts(&self) -> Vec<&OutgoingChange> {
        self.changes
            .iter()
            .filter(|c| matches!(c.action, OutgoingAction::ConcurrentUpdate { .. }))
            .collect()
    }

    /// True when at least one entry would change remote state. False means a
    /// no-op push: every selected category is already up to date (or nothing
    /// was selected) and applying would move nothing.
    pub fn has_changes(&self) -> bool {
        self.changes
            .iter()
            .any(|c| !matches!(c.action, OutgoingAction::Unchanged))
    }
}

/// Decide, per *selected* entry, what a push would do remotely. Pure — no writes
/// happen here, which is exactly what makes the preview trustworthy (issue #170).
/// Only ids in `selection` are planned; deselected categories never ride, exactly
/// like [`plan_import`]. Classification against the last published state:
///
/// 1. remote copy carries the exact payload digest → [`OutgoingAction::Unchanged`];
/// 2. otherwise a remote entry newer than this device's own publish (or one this
///    device never published) → [`OutgoingAction::ConcurrentUpdate`], because
///    replacing it would clobber another device's update;
/// 3. otherwise → [`OutgoingAction::Replace`] — this device's payload differs and
///    the remote copy is older or absent.
///
/// A remote tombstone carries no digest and blocks nothing: pushing this device
/// resurrects the entry, so it classifies against the local publish history only.
pub fn plan_outgoing(
    local_manifest: &Manifest,
    remote_manifest: Option<&Manifest>,
    payloads: &BTreeMap<String, Vec<u8>>,
    selection: &SyncSelection,
) -> OutgoingPlan {
    let mut plan = OutgoingPlan::default();
    for entry_id in selection.selected.iter().map(|id| id.as_str()) {
        let Some(payload) = payloads.get(entry_id) else {
            continue; // nothing built for this id — nothing would ride
        };
        let payload_digest = hex_sha256(payload);
        let local_entry = local_manifest
            .entries
            .iter()
            .find(|e| e.id == entry_id && !e.deleted);
        let remote_entry =
            remote_manifest.and_then(|m| m.entries.iter().find(|e| e.id == entry_id && !e.deleted));
        let action = match remote_entry {
            Some(remote) if remote.sha256 == payload_digest => OutgoingAction::Unchanged,
            Some(remote) => {
                let newer_than_own_publish = match local_entry {
                    Some(local) => remote.version_ms > local.version_ms,
                    // Never published from this device: the remote copy belongs
                    // to another machine — replacing it needs confirmation.
                    None => true,
                };
                if newer_than_own_publish {
                    OutgoingAction::ConcurrentUpdate {
                        remote_version_ms: remote.version_ms,
                        remote_digest: remote.sha256.clone(),
                    }
                } else {
                    OutgoingAction::Replace
                }
            }
            // No remote copy yet — a first publish can only replace nothing.
            None => OutgoingAction::Replace,
        };
        plan.changes.push(OutgoingChange {
            entry_id: entry_id.to_string(),
            action,
        });
    }
    plan
}

/// The effective outgoing push at one moment in time (issue #170): the merged
/// manifest view, the plan derived from it plus this device's payloads, and a
/// fingerprint binding all three. `sync_push_preview` and `sync_push_apply` build
/// their view through [`build_outgoing_snapshot`] alone, so the push applied is
/// always exactly the push that was previewed — the outgoing mirror of issue #150.
#[derive(Debug, Clone)]
pub struct OutgoingSnapshot {
    /// Local staging merged newest-wins with the remote manifest mirror.
    pub merged_manifest: Manifest,
    /// What a push would do remotely against `merged_manifest` + `payloads`.
    pub plan: OutgoingPlan,
    /// Stable fingerprint of selection + merged-manifest versions + planned
    /// actions + the exact payload digests this device would send. Concurrent
    /// entries carry their remote version and digest.
    pub fingerprint: String,
}

/// Build the canonical outgoing snapshot (issue #170): fetch the remote manifest
/// mirror, merge it newest-wins with local staging, plan against both plus the
/// payloads this device would send. Both preview and apply ride this single path
/// so they can never diverge. Reads only — no blob is written or sealed here.
pub async fn build_outgoing_snapshot(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    selection: &SyncSelection,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> Result<OutgoingSnapshot> {
    let remote = engine.fetch_remote_manifest(backend, master_key).await?;
    let local = load_manifest(engine.staging_dir())?;
    // Merge against a borrow so `remote` stays available for planning below;
    // the manifest is tiny, so the None-branch clone is free.
    let merged = match remote.as_ref() {
        Some(remote) => Manifest::merge(&local, remote),
        None => local.clone(),
    };
    let plan = plan_outgoing(&local, remote.as_ref(), payloads, selection);
    let fingerprint = outgoing_fingerprint(selection, &merged, &plan, payloads);
    Ok(OutgoingSnapshot {
        merged_manifest: merged,
        plan,
        fingerprint,
    })
}

/// Stable fingerprint binding a confirmed push preview to the exact effective plan
/// (issue #170): the selection, every merged-manifest entry version, every planned
/// action — concurrent entries carry their remote version + digest — and the
/// payload digests this device would send, so an edit made between preview and
/// apply invalidates the confirmation exactly like a remote move does.
/// Deterministic: identical state always yields the same fingerprint.
fn outgoing_fingerprint(
    selection: &SyncSelection,
    merged: &Manifest,
    plan: &OutgoingPlan,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> String {
    let mut canonical = format!(
        "selected={};skipped={}",
        selection.selected.join(","),
        selection.skipped.join(",")
    );
    for entry in &merged.entries {
        // merge sorts by id, so iteration order is deterministic.
        canonical.push_str(&format!(
            "|{}:{}:{}:{}",
            entry.id, entry.version_ms, entry.sha256, entry.deleted
        ));
    }
    for change in &plan.changes {
        let tag = match &change.action {
            OutgoingAction::Unchanged => "unchanged".to_string(),
            OutgoingAction::Replace => "replace".to_string(),
            OutgoingAction::ConcurrentUpdate {
                remote_version_ms,
                remote_digest,
            } => format!("concurrent:{remote_version_ms}:{remote_digest}"),
        };
        canonical.push_str(&format!("|{}:{}", change.entry_id, tag));
    }
    for id in selection.selected.iter() {
        if let Some(payload) = payloads.get(id.as_str()) {
            canonical.push_str(&format!("|payload:{}:{}", id, hex_sha256(payload)));
        }
    }
    hex_sha256(canonical.as_bytes())
}

/// Issue #170 gate (mirror of [`require_matching_preview`]): apply proceeds only
/// against a recomputed snapshot whose fingerprint equals the one captured when
/// the user confirmed the preview. A changed plan (remote moved, local payload
/// edited, selection retuned) means the user never saw what would happen — demand
/// a fresh preview instead of silently pushing something else. Nothing is written
/// on rejection.
pub fn require_matching_outgoing_preview(
    previewed_fingerprint: Option<&str>,
    snapshot: &OutgoingSnapshot,
) -> Result<()> {
    match previewed_fingerprint {
        None => anyhow::bail!(
            "sync push requires a Preview first — no previewed push plan is on record for this run"
        ),
        Some(previewed) if previewed == snapshot.fingerprint => Ok(()),
        Some(_) => anyhow::bail!(
            "the effective push plan changed since the preview (remote or local state moved) \
             — run Preview again and confirm the new plan; nothing was pushed"
        ),
    }
}

/// Issue #170 confirmation gate (mirror of [`apply_import`]'s conflict refusal):
/// an unconfirmed preview carrying concurrent updates is refused outright, so
/// another device's update can never be replaced silently.
pub fn require_confirmed_outgoing(plan: &OutgoingPlan, confirmed: bool) -> Result<()> {
    if !confirmed && !plan.conflicts().is_empty() {
        let names: Vec<&str> = plan
            .conflicts()
            .iter()
            .map(|c| c.entry_id.as_str())
            .collect();
        anyhow::bail!(
            "sync push blocked: {} entr(ies) were updated on another device since this \
             device last published ({}) — review the preview and confirm the replacement \
             to proceed",
            names.len(),
            names.join(", ")
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Session-key handling (invariant 2)
// ---------------------------------------------------------------------------

/// Decrypt a pulled payload with the per-session sync key. The key is only
/// ever a caller-held `&str`; nothing here stores it. A wrong key and corrupted
/// data are indistinguishable at the GCM layer by design, so both surface as
/// one clear, actionable error naming neither secret nor blob contents.
pub fn decrypt_payload(blob: &[u8], master_key: &str) -> Result<Vec<u8>> {
    decrypt_blob(blob, master_key).map_err(|e| {
        anyhow::anyhow!(
            "sync data could not be opened — the sync key is wrong or the stored \
             blob is corrupted ({e}). Re-enter this session's sync key; it is \
             never saved to disk."
        )
    })
}

// ---------------------------------------------------------------------------
// Preview & confirm (invariants 3 + tombstones, issue #66 phase 3)
// ---------------------------------------------------------------------------

/// What an import would do to one entry's local state. Rendered verbatim in
/// the GUI preview and the TUI status line — nothing is written before the
/// user has seen these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportAction {
    /// No local file exists yet; it would be created.
    Create,
    /// Local content matches the incoming payload byte-for-byte: no-op.
    Unchanged,
    /// Local content differs and is *not* drifted since the last sync — a plain overwrite.
    Overwrite,
    /// Local content differs from what the manifest last recorded (edited on this
    /// machine after the last sync). Requires explicit confirmation before apply.
    Conflict { local_digest: String },
    /// The local target exists but could not be read (permissions, an exclusive
    /// lock, an I/O error). Issue #196: a read failure must never collapse into
    /// `Create` — the import never touches the file; the reason is surfaced so
    /// the user can fix access and re-preview.
    Blocked { reason: String },
    /// The merged manifest carries a tombstone for this id: the local copy is removed.
    Delete,
    /// `vault-refs` is reference information — shown, never written to disk.
    ReferenceOnly,
}

impl ImportAction {
    /// One-line human-readable summary for preview surfaces.
    pub fn summary(&self) -> String {
        match self {
            Self::Create => "create local file".to_string(),
            Self::Unchanged => "already up to date".to_string(),
            Self::Overwrite => "overwrite local copy with synced version".to_string(),
            Self::Conflict { local_digest } => format!(
                "CONFLICT — local copy was edited since the last sync (digest {local_digest}); \
                 confirmation required to overwrite"
            ),
            Self::Blocked { reason } => {
                format!("blocked — the local copy could not be read ({reason}); nothing written")
            }
            Self::Delete => "delete local copy (deleted on another device)".to_string(),
            Self::ReferenceOnly => "reference info only — nothing written".to_string(),
        }
    }
}

/// One planned change, entry id + action + short reason.
#[derive(Debug, Clone)]
pub struct PlannedChange {
    pub entry_id: String,
    pub action: ImportAction,
}

/// The full preview of an import: every allowlisted change plus the conflicts
/// that would need confirmation. `conflicts` is exactly the subset of changes
/// whose action is [`ImportAction::Conflict`].
#[derive(Debug, Clone, Default)]
pub struct SyncPlan {
    pub changes: Vec<PlannedChange>,
}

impl SyncPlan {
    /// Conflicts requiring explicit confirmation before [`apply_import`] will touch them.
    pub fn conflicts(&self) -> Vec<&PlannedChange> {
        self.changes
            .iter()
            .filter(|c| matches!(c.action, ImportAction::Conflict { .. }))
            .collect()
    }

    /// True when any change would modify local state (create/overwrite/delete).
    pub fn has_local_changes(&self) -> bool {
        self.changes.iter().any(|c| {
            !matches!(
                c.action,
                ImportAction::Unchanged | ImportAction::ReferenceOnly
            )
        })
    }
}

/// Lowercase hex sha256 — same digest vocabulary as the sync manifest.
fn hex_sha256(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = digest(&SHA256, bytes);
    let mut out = String::with_capacity(64);
    for b in digest.as_ref() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Local files an import writes. Injected so tests point at temp dirs; the
/// frontends build this from [`crate::utils::platform`].
#[derive(Debug, Clone)]
pub struct ImportPaths {
    pub hosts_toml: PathBuf,
    pub config_toml: PathBuf,
}

impl ImportPaths {
    /// Platform default locations (`hosts.toml` + `config.toml` in the app dir).
    pub fn from_platform() -> Result<Self> {
        let dir = crate::utils::platform::app_config_dir()
            .context("cannot determine the app config directory for sync import")?;
        Ok(Self {
            hosts_toml: dir.join("hosts.toml"),
            config_toml: dir.join("config.toml"),
        })
    }
}

/// Decide, per *selected* entry, what an import would do locally. Pure — no
/// writes happen here, which is exactly what makes the preview trustworthy.
/// Issue #151: only ids in `selection` are planned — a deselected category
/// never reaches local state, not even via a remote tombstone (deselection
/// retains remote data; it never deletes anything).
///
/// `payloads` are the decrypted incoming payloads (allowlisted ids only; other
/// ids are ignored). Tombstoned ids in `manifest` (merged newest-wins) become
/// [`ImportAction::Delete`]; entries whose local file differs from the digest
/// the manifest last recorded become [`ImportAction::Conflict`].
pub fn plan_import(
    manifest: &Manifest,
    payloads: &BTreeMap<String, Vec<u8>>,
    paths: &ImportPaths,
    selection: &SyncSelection,
) -> SyncPlan {
    let mut plan = SyncPlan::default();
    for entry_id in selection.selected.iter().map(|id| id.as_str()) {
        // Vault references are informational only: they never map to a local
        // file, even when a remote manifest contains a tombstone for them.
        // Handle them before tombstones so they can never resolve to config.toml.
        if entry_id == ENTRY_VAULT_REFS {
            if payloads.contains_key(entry_id) {
                plan.changes.push(PlannedChange {
                    entry_id: entry_id.to_string(),
                    action: ImportAction::ReferenceOnly,
                });
            }
            continue;
        }
        // Tombstones win over payloads for entries that have a local file.
        if manifest
            .entries
            .iter()
            .any(|e| e.id == entry_id && e.deleted)
        {
            // #205: only file-backed ids can be deleted locally; an unknown id
            // never plans a Delete that apply would later misresolve.
            if local_target(entry_id, paths).is_some() {
                plan.changes.push(PlannedChange {
                    entry_id: entry_id.to_string(),
                    action: ImportAction::Delete,
                });
            }
            continue;
        }
        let Some(payload) = payloads.get(entry_id) else {
            continue; // nothing synced for this id — leave local state alone
        };
        // #205: unknown ids resolve to no local file — skip instead of falling
        // through to config.toml.
        let Some(target) = local_target(entry_id, paths) else {
            continue;
        };
        // Issue #196: only a genuinely missing file counts as `Create`. Every
        // other read failure (permissions, exclusive lock, I/O) becomes
        // `Blocked` and is never written — a drifted local file can no longer be
        // clobbered by collapsing the error into "absent".
        let local = match std::fs::read(&target) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                plan.changes.push(PlannedChange {
                    entry_id: entry_id.to_string(),
                    action: ImportAction::Blocked {
                        reason: err.to_string(),
                    },
                });
                continue;
            }
        };
        let action = match local {
            None => ImportAction::Create,
            Some(bytes) => {
                // #183-on-arrival form: what a previously imported copy looks like
                // on THIS machine (app-managed source, remapped key paths). Compare
                // against that form so a clean import never masquerades as "edited
                // since the last sync"; the digest branch below keeps the manifest's
                // wire-raw vocabulary unchanged.
                let expected = if entry_id == ENTRY_HOSTS {
                    normalize_imported_hosts(payload)
                } else {
                    payload.clone()
                };
                if bytes == expected {
                    ImportAction::Unchanged
                } else {
                    let local_digest = hex_sha256(&bytes);
                    match manifest
                        .entries
                        .iter()
                        .find(|e| e.id == entry_id && !e.deleted)
                    {
                        // Local file matches what we last synced → a clean overwrite.
                        Some(entry) if entry.sha256 == local_digest => ImportAction::Overwrite,
                        // Local file drifted since the last sync → confirm first.
                        _ => ImportAction::Conflict { local_digest },
                    }
                }
            }
        };
        plan.changes.push(PlannedChange {
            entry_id: entry_id.to_string(),
            action,
        });
    }
    plan
}

/// Total resolution of an entry id to its local file (#205): anything outside
/// the file-backed pair — unknown ids included — resolves to no path at all.
/// The old `_ => config_toml` fall-through let a crafted selection or plan
/// reach the app config through an unexpected entry id.
fn local_target(entry_id: &str, paths: &ImportPaths) -> Option<PathBuf> {
    match entry_id {
        ENTRY_HOSTS => Some(paths.hosts_toml.clone()),
        ENTRY_SETTINGS => Some(paths.config_toml.clone()),
        _ => None,
    }
}

/// Outcome of an applied import — reported to the user verbatim.
#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    /// Entry ids whose local state changed.
    pub applied: Vec<String>,
    /// Entry ids intentionally left alone (unchanged / reference-only / blocked on an
    /// unreadable local file / unconfirmed conflicts).
    pub skipped: Vec<String>,
}

/// Issue #205: bind every entry an import is about to adopt to the digest its
/// merged-manifest entry last recorded. The payload is re-hashed here with the
/// same vocabulary the manifest uses ([`hex_sha256`]), so a stale, swapped, or
/// corrupted blob can never ride through apply just because the plan says so.
/// Tombstones and entries without a recorded binding carry no digest to check;
/// `vault-refs` and unknown ids are never adopted, so they are never checked
/// either. Pure — runs before any write, so a mismatch leaves pre-import state
/// untouched.
fn verify_import_bindings(
    plan: &SyncPlan,
    payloads: &BTreeMap<String, Vec<u8>>,
    manifest: &Manifest,
) -> Result<()> {
    for change in &plan.changes {
        let adopting = matches!(
            change.action,
            ImportAction::Create | ImportAction::Overwrite | ImportAction::Conflict { .. }
        );
        if !adopting {
            continue; // unchanged / reference-only / blocked / tombstone: nothing adopted
        }
        // A missing payload is reported by the write path itself — nothing to bind.
        let Some(payload) = payloads.get(change.entry_id.as_str()) else {
            continue;
        };
        let Some(entry) = manifest
            .entries
            .iter()
            .find(|e| e.id == change.entry_id && !e.deleted && !e.sha256.is_empty())
        else {
            continue; // no recorded binding for this id — nothing to verify against
        };
        anyhow::ensure!(
            hex_sha256(payload) == entry.sha256,
            "sync import refused: the payload for {} does not match its manifest \
             digest ({}) — stale or swapped blob; nothing was applied",
            change.entry_id,
            entry.sha256
        );
    }
    Ok(())
}

/// Apply a previewed plan. `confirm_conflicts` must be true when the plan
/// contains [`ImportAction::Conflict`] entries — apply then refuses outright,
/// so an un-confirmed overwrite can never happen silently (invariant 3).
/// Issue #205: every payload an entry is about to adopt is re-hashed and
/// compared against its merged-manifest digest ([`verify_import_bindings`])
/// before any write — a stale or swapped blob refuses the whole import with
/// pre-import state untouched.
///
/// Writes go through [`atomic_write_file`] (temp + rename, PR #90) for
/// `hosts.toml` and through the config transaction lock for the settings
/// subset; tombstoned entries remove their local copy. `vault-refs` is never
/// written — it carries only host names as reference information.
pub fn apply_import(
    plan: &SyncPlan,
    payloads: &BTreeMap<String, Vec<u8>>,
    manifest: &Manifest,
    paths: &ImportPaths,
    confirm_conflicts: bool,
) -> Result<ImportReport> {
    if !confirm_conflicts && !plan.conflicts().is_empty() {
        let names: Vec<&str> = plan
            .conflicts()
            .iter()
            .map(|c| c.entry_id.as_str())
            .collect();
        anyhow::bail!(
            "sync import blocked: {} local entry(ies) were edited since the last sync \
             ({}) — review the preview and confirm the overwrite to proceed",
            names.len(),
            names.join(", ")
        );
    }
    // #205: verify every payload against its manifest binding BEFORE the first
    // write — a mismatch refuses the whole import, local state untouched.
    verify_import_bindings(plan, payloads, manifest)?;
    let mut report = ImportReport::default();
    for change in &plan.changes {
        match &change.action {
            ImportAction::Unchanged
            | ImportAction::ReferenceOnly
            | ImportAction::Blocked { .. } => {
                report.skipped.push(change.entry_id.clone());
            }
            ImportAction::Delete => {
                // #205: a crafted plan with a non-file id is skipped — it must
                // never delete config.toml through the old fall-through.
                let Some(target) = local_target(&change.entry_id, paths) else {
                    report.skipped.push(change.entry_id.clone());
                    continue;
                };
                if target.exists() {
                    std::fs::remove_file(&target)
                        .with_context(|| format!("removing tombstoned {}", target.display()))?;
                }
                report.applied.push(change.entry_id.clone());
            }
            ImportAction::Create | ImportAction::Overwrite | ImportAction::Conflict { .. } => {
                let payload = payloads
                    .get(&change.entry_id)
                    .with_context(|| format!("no synced payload for {}", change.entry_id))?;
                write_local(&change.entry_id, payload, paths)?;
                report.applied.push(change.entry_id.clone());
            }
        }
    }
    Ok(report)
}

fn write_local(entry_id: &str, payload: &[u8], paths: &ImportPaths) -> Result<()> {
    match entry_id {
        // #183: machine-normalization happens at WRITE time — the stored copy
        // carries the locally-resolvable form while the manifest digest keeps
        // vouching for the wire-raw bytes it was recorded over.
        ENTRY_HOSTS => atomic_write_file(&paths.hosts_toml, &normalize_imported_hosts(payload)),
        ENTRY_SETTINGS => {
            let text =
                std::str::from_utf8(payload).context("synced settings payload is not UTF-8")?;
            let settings: SyncedSettings =
                toml::from_str(text).context("synced settings payload is not valid TOML")?;
            persist_config_at(&paths.config_toml, |config| {
                config.ui = settings.ui.clone();
                // #249: confirmations merge only in the *tightening* direction.
                // The import gate is a single generic "apply these changes"
                // consent, so a hostile or compromised remote store must not be
                // able to switch OFF local guards for destructive operations
                // under it: a synced `true` (ask) turns the guard on, but a
                // synced `false` never relaxes a local `true`. Relaxation stays
                // a deliberate local action. With more confirmation fields this
                // merge must stay per-field and monotone — never wholesale.
                if settings.confirmations.confirm_close_tab {
                    config.confirmations.confirm_close_tab = true;
                }
            })
        }
        other => anyhow::bail!("refusing to write non-file sync entry {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Force-overwrite import & local-clear escape hatch (wedged sync state)
// ---------------------------------------------------------------------------

/// Outcome of a force import — reported to the user verbatim.
#[derive(Debug, Clone, Default)]
pub struct ForceImportReport {
    /// Entry ids whose local state was overwritten with the server snapshot
    /// (or removed because the server tombstoned them).
    pub applied: Vec<String>,
    /// Entry ids intentionally left alone: deselected categories, reference-only
    /// `vault-refs`, and ids the remote mirror carries no payload for.
    pub skipped: Vec<String>,
}

/// Force-overwrite import: the server snapshot wins **wholesale**, deterministically.
/// Built for the wedged case — local copies flagged as edited since the last sync
/// while the cloud store itself is consistent — behind an explicit caller-side
/// confirmation; this function itself takes no confirm flag because every intake
/// path (TUI/GUI) gates it on a shown-and-confirmed prompt first.
///
/// One fresh pass, no cached state: the manifest mirror AND every selected blob
/// are re-fetched together, each decrypted payload is verified AFTER decryption
/// against the freshly-fetched mirror digest (the raw wire vocabulary the manifest
/// records — the mismatch the old apply path spuriously hit), and only then does
/// anything move locally:
///
/// - every locally-synced store (hosts.toml, the settings subset of config.toml)
///   is overwritten with the server snapshot; conflicts are ignored by design;
/// - remote tombstones remove their local copy (the retained remote blob stays);
/// - the local baselines adopt the server entries wholesale via
///   [`SyncEngine::adopt_remote_entries`] (version_ms, digest, origin stamp), so
///   the next preview/round runs against true remote state instead of a stale or
///   clock-skewed baseline.
///
/// All integrity checks happen before the first write: a server-side blob/manifest
/// disagreement refuses the whole import with pre-import state untouched. The
/// session key is only borrowed here; nothing stores it.
pub async fn force_import(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    selection: &SyncSelection,
    paths: &ImportPaths,
) -> Result<ForceImportReport> {
    // 1. Fresh mirror — the only authority for this pass. A wrong key, corruption
    //    or an absent mirror degrades fetch to None: refuse rather than overwrite
    //    from local state alone (that would be a silent downgrade, not a force).
    let remote = engine
        .fetch_remote_manifest(backend, master_key)
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "force import needs a reachable cloud manifest mirror — none could be \
             fetched with this session key; check the sync key and backend, nothing \
             was applied"
            )
        })?;

    // 2. One fresh pass: pull + decrypt + verify EVERY selected payload against
    //    the freshly-fetched mirror BEFORE any write. Verification uses the raw
    //    decrypted bytes — exactly the vocabulary the manifest digest was recorded
    //    over — so correctly-paired blobs can never be refused as stale again.
    let mut prepared: Vec<(String, Option<Vec<u8>>)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for id in allowed_entry_ids() {
        if !selection.is_selected(id) {
            skipped.push((*id).to_string()); // deselected: never touched (#151)
            continue;
        }
        if *id == ENTRY_VAULT_REFS {
            // Reference information is never written to disk — nothing to force.
            skipped.push((*id).to_string());
            continue;
        }
        let Some(entry) = remote.entries.iter().find(|e| e.id == *id) else {
            skipped.push((*id).to_string()); // nothing synced remotely — leave local alone
            continue;
        };
        if entry.deleted {
            // Tombstone: the server deleted this category — the local copy goes.
            prepared.push(((*id).to_string(), None));
            continue;
        }
        let Some(blob) = backend.pull(id).await? else {
            skipped.push((*id).to_string()); // blob absent: nothing to overwrite with
            continue;
        };
        let plaintext = decrypt_payload(&blob, master_key)?;
        anyhow::ensure!(
            hex_sha256(&plaintext) == entry.sha256,
            "force import refused: the freshly pulled payload for {id} does not match \
             the freshly fetched manifest digest ({}) — the cloud blob and manifest \
             disagree; nothing was applied",
            entry.sha256
        );
        prepared.push(((*id).to_string(), Some(plaintext)));
    }

    // 3. Adopt the server snapshot into the local baselines wholesale for the
    //    selected ids — server-wins even against a clock-skewed local baseline —
    //    persisted under the engine's per-root transaction lock.
    let selected_refs: Vec<&str> = selection.selected.iter().map(|s| s.as_str()).collect();
    engine.adopt_remote_entries(&remote, &selected_refs).await?;

    // 4. Wholesale overwrite of the locally-synced stores. Every check above
    //    passed, so no write can carry stale or swapped bytes.
    let mut report = ForceImportReport {
        skipped,
        ..Default::default()
    };
    for (entry_id, payload) in prepared {
        match payload {
            None => {
                // Tombstoned remotely: remove the local copy (the blob stays remote).
                if let Some(target) = local_target(&entry_id, paths) {
                    if target.exists() {
                        std::fs::remove_file(&target).with_context(|| {
                            format!("removing tombstoned {entry_id:?} during force import")
                        })?;
                    }
                    report.applied.push(entry_id);
                } else {
                    report.skipped.push(entry_id);
                }
            }
            Some(plaintext) => {
                write_local(&entry_id, &plaintext, paths)?;
                report.applied.push(entry_id);
            }
        }
    }
    Ok(report)
}

/// What clearing local sync data erased — reported to the user verbatim.
#[derive(Debug, Clone, Default)]
pub struct ClearLocalReport {
    /// Human names of the local synced copies that were erased ("hosts", "settings").
    pub removed: Vec<String>,
    /// True when the sync baseline (staging manifest: digests, versions, origin
    /// stamps) existed and was erased.
    pub baseline_cleared: bool,
}

/// Escape hatch for wedged sync state: erase the LOCAL synced copies and the sync
/// baseline so the next pull rebuilds cleanly from the cloud mirror. The remote
/// store is untouched — this only ever destroys local state, deliberately, behind
/// an explicit caller-side confirmation. Callers must warn that local-only state
/// living inside those files (hosts edited only here, the settings subset) is lost
/// with them; vault secrets and sealed restore generations are NOT touched.
pub fn clear_local_sync_data(
    staging_dir: &std::path::Path,
    paths: &ImportPaths,
) -> Result<ClearLocalReport> {
    let mut report = ClearLocalReport::default();
    for (name, file) in [
        ("hosts", &paths.hosts_toml),
        ("settings", &paths.config_toml),
    ] {
        match std::fs::remove_file(file) {
            Ok(()) => report.removed.push(name.to_string()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => anyhow::bail!("could not erase the local {name} sync copy ({err})"),
        }
    }
    let baseline = staging_dir.join(crate::sync::MANIFEST_FILE);
    match std::fs::remove_file(&baseline) {
        Ok(()) => report.baseline_cleared = true,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => anyhow::bail!("could not erase the sync baseline ({err})"),
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// Convenience: pull + plan in one call (used by the Tauri/TUI surfaces)
// ---------------------------------------------------------------------------

/// Pull every *selected* entry through `engine`/`backend` and return the
/// decrypted payloads (issue #151). A deselected category is never downloaded
/// — and therefore never decrypted either. The per-session sync key is only
/// borrowed here; absent blobs are simply skipped; wrong keys surface as
/// pull_entry's decrypt error.
pub async fn pull_payloads(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    selection: &SyncSelection,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut payloads = BTreeMap::new();
    for id in allowed_entry_ids() {
        if !selection.is_selected(id) {
            continue; // deselected: never downloaded, never decrypted (#151)
        }
        if let Some(plaintext) = engine.pull_entry(backend, id, master_key).await? {
            // The payload stays wire-RAW here: the manifest digest vouches for the
            // bytes the source machine sealed, so every digest comparison on this
            // path (pull integrity check, plan classification, binding verification)
            // uses that same vocabulary. Machine-normalization for hosts (#183) now
            // happens at PLAN and WRITE time instead of pull time — hashing the
            // normalized form against the raw-recorded digest used to refuse
            // correctly-paired fresh blobs as "stale or swapped" whenever arriving
            // entries carried another machine's key paths or a non-manual source.
            payloads.insert((*id).to_string(), plaintext);
        }
    }
    Ok(payloads)
}

/// The effective import at one moment in time (issue #150): the canonical
/// merged manifest, the selected payloads pulled against it, the plan derived
/// from both — and a fingerprint binding all three. `sync_preview` and
/// `sync_apply` build their view through [`build_import_snapshot`] alone, so
/// the plan applied is always exactly the plan that was previewed.
#[derive(Debug, Clone)]
pub struct ImportSnapshot {
    /// Local staging merged newest-wins with the remote manifest mirror.
    pub manifest: Manifest,
    /// Decrypted payloads for the selected entries only.
    pub payloads: BTreeMap<String, Vec<u8>>,
    /// What an import would do locally against `manifest` + `payloads`.
    pub plan: SyncPlan,
    /// Stable fingerprint of selection + merged-manifest versions + planned
    /// actions (conflict entries carry their local digest).
    pub fingerprint: String,
}

/// Build the canonical import snapshot (issues #150/#97): fetch the remote
/// manifest mirror (degrading to local-only on a wrong key or corruption),
/// merge it newest-wins with local staging, pull ONLY the selected entries'
/// payloads, and plan against the merged state. Both preview and apply ride
/// this single path so they can never diverge.
pub async fn build_import_snapshot(
    engine: &SyncEngine,
    backend: &dyn crate::sync::SyncBackend,
    master_key: &str,
    selection: &SyncSelection,
    paths: &ImportPaths,
) -> Result<ImportSnapshot> {
    let remote = engine.fetch_remote_manifest(backend, master_key).await?;
    // The merge the plan rides on must also be the PERSISTED one: pull_entry
    // integrity-checks every pulled blob against the on-disk staging manifest.
    // Merging in memory only (the old shape here) left a machine that had ever
    // synced an entry verifying another device's freshly pushed blob against
    // its own stale digest — the reported "synced blob ... fails plaintext
    // integrity check" on preview import. push_round and sync_with_backend
    // already persist their merges; the import path does the same now. With no
    // remote state there is nothing to merge and staging stays untouched.
    let manifest = match remote {
        Some(remote) => engine.merge_remote(&remote).await?,
        None => load_manifest(engine.staging_dir())?,
    };
    let payloads = pull_payloads(engine, backend, master_key, selection).await?;
    let plan = plan_import(&manifest, &payloads, paths, selection);
    let fingerprint = snapshot_fingerprint(selection, &manifest, &plan, &payloads);
    Ok(ImportSnapshot {
        manifest,
        payloads,
        plan,
        fingerprint,
    })
}

/// Stable fingerprint binding a confirmed preview to the exact effective plan
/// (issue #150): the selection, every merged-manifest entry version (id,
/// version_ms, digest, tombstone flag), every planned action — conflict entries
/// carry their local digest — and, since issue #195, every selected payload's
/// digest (mirroring [`outgoing_fingerprint`]): a server that swaps blob bytes
/// without touching the manifest mirror can no longer keep the fingerprint
/// intact. Deterministic: identical state always yields the same fingerprint.
fn snapshot_fingerprint(
    selection: &SyncSelection,
    manifest: &Manifest,
    plan: &SyncPlan,
    payloads: &BTreeMap<String, Vec<u8>>,
) -> String {
    let mut canonical = format!(
        "selected={};skipped={}",
        selection.selected.join(","),
        selection.skipped.join(",")
    );
    for entry in &manifest.entries {
        // merge sorts by id, so iteration order is deterministic.
        canonical.push_str(&format!(
            "|{}:{}:{}:{}",
            entry.id, entry.version_ms, entry.sha256, entry.deleted
        ));
    }
    for change in &plan.changes {
        let tag = match &change.action {
            ImportAction::Create => "create".to_string(),
            ImportAction::Unchanged => "unchanged".to_string(),
            ImportAction::Overwrite => "overwrite".to_string(),
            ImportAction::Conflict { local_digest } => format!("conflict:{local_digest}"),
            ImportAction::Blocked { reason } => format!("blocked:{reason}"),
            ImportAction::Delete => "delete".to_string(),
            ImportAction::ReferenceOnly => "reference".to_string(),
        };
        canonical.push_str(&format!("|{}:{}", change.entry_id, tag));
    }
    // Issue #195: bind each selected payload's digest into the fingerprint, so a
    // byte-swap behind an unchanged manifest mirror fails the confirm gate.
    for id in selection.selected.iter() {
        if let Some(payload) = payloads.get(id.as_str()) {
            canonical.push_str(&format!("|payload:{}:{}", id, hex_sha256(payload)));
        }
    }
    hex_sha256(canonical.as_bytes())
}

/// Issue #150 gate: apply proceeds only against a recomputed snapshot whose
/// fingerprint equals the one captured when the user confirmed the preview.
/// A changed plan (remote moved, local drifted, selection retuned) means the
/// user never saw what would happen — demand a fresh preview instead of
/// silently applying a different plan. Nothing is written on rejection.
pub fn require_matching_preview(
    previewed_fingerprint: Option<&str>,
    snapshot: &ImportSnapshot,
) -> Result<()> {
    match previewed_fingerprint {
        None => anyhow::bail!(
            "sync apply requires a Preview first — no previewed plan is on record for this run"
        ),
        Some(previewed) if previewed == snapshot.fingerprint => Ok(()),
        Some(_) => anyhow::bail!(
            "the effective import plan changed since the preview (remote or local state moved) \
             — run Preview again and confirm the new plan; nothing was applied"
        ),
    }
}

/// Record a deletion so other devices see it: tombstone under the engine's
/// transaction lock, then drop the local copy (design doc §5, phase 3).
pub async fn delete_entry(engine: &SyncEngine, paths: &ImportPaths, entry_id: &str) -> Result<()> {
    // Only entries backed by local files can be deleted here. In particular,
    // vault-refs is informational and must never fall through local_target's
    // config.toml fallback.
    anyhow::ensure!(
        entry_id == ENTRY_HOSTS || entry_id == ENTRY_SETTINGS,
        "sync entry {entry_id:?} has no deletable local file"
    );
    engine.push_tombstone(entry_id).await?;
    // The ensure! above guarantees a file-backed id; Option keeps that honest (#205).
    let target = local_target(entry_id, paths)
        .ok_or_else(|| anyhow::anyhow!("sync entry {entry_id:?} has no deletable local file"))?;
    if target.exists() {
        std::fs::remove_file(&target)
            .with_context(|| format!("removing local {} after delete", target.display()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests — the allowlist filter proves secrets never leave (issue #66 §1/§2)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::app_config::AppConfig;
    use crate::ssh::client::HostSource;
    use crate::sync::{LocalDirBackend, StoredBlob, SyncBackend};

    const SECRET_PASSWORD: &str = "sup3r-s3cret-passphrase-never-sync";

    fn test_host(name: &str) -> Host {
        Host {
            name: name.to_string(),
            hostname: format!("{name}.example.org"),
            user: String::from("deploy"),
            password: Some(SECRET_PASSWORD.to_string()),
            source: HostSource::Manual,
            ..Default::default()
        }
    }

    #[test]
    fn export_includes_ssh_config_hosts_and_strips_passwords() {
        let mut from_config = test_host("ai-mazemaker");
        from_config.source = HostSource::SshConfig;
        from_config.identity_file = Some(String::from("C:\\Users\\silence\\.ssh\\id_ed25519"));
        let payload = hosts_payload(&[from_config, test_host("web-prod-1")]).expect("payload");
        let text = std::str::from_utf8(&payload).expect("utf-8");
        assert!(
            text.contains("ai-mazemaker"),
            "SSH-config-sourced hosts must sync too (#183)"
        );
        assert!(!text.contains(SECRET_PASSWORD), "passwords never travel");
    }

    #[test]
    fn imported_hosts_become_app_managed_with_locally_resolvable_paths() {
        let dir = std::env::temp_dir().join(format!("vsk-normalize-183-{}", std::process::id()));
        let ssh_dir = dir.join(".ssh");
        std::fs::create_dir_all(&ssh_dir).expect("temp .ssh dir");
        std::fs::write(ssh_dir.join("id_keep"), b"key").expect("fixture key");
        let existing = ssh_dir.join("id_keep").display().to_string();

        let mut local_ok = test_host("keep-me");
        local_ok.identity_file = Some(existing.clone());

        let mut windows_key = test_host("ai-unsloth");
        windows_key.source = HostSource::SshConfig;
        windows_key.identity_file = Some(String::from("C:\\Users\\silence\\.ssh\\id_ed25519"));
        windows_key.certificate_file = Some(String::from("/home/other/.ssh/id_ed25519-cert.pub"));

        let mut wsl_key = test_host("wsl-box");
        wsl_key.identity_file = Some(String::from("/mnt/c/Users/silence/.ssh/id_wsl"));

        let mut untouched = test_host("project-key");
        untouched.identity_file = Some(String::from("C:\\keys\\deploy.pem"));

        let file = HostsExport {
            hosts: vec![local_ok, windows_key, wsl_key, untouched],
        };
        let payload = toml::to_string_pretty(&file)
            .expect("serialize")
            .into_bytes();
        let normalized = normalize_imported_hosts(&payload);
        let back: HostsExport =
            toml::from_str(std::str::from_utf8(&normalized).expect("utf-8")).expect("parses");

        assert_eq!(back.hosts.len(), 4);
        for host in &back.hosts {
            assert_eq!(
                host.source,
                HostSource::Manual,
                "arrived entries are app-managed (#183)"
            );
        }
        let by_name = |n: &str| {
            back.hosts
                .iter()
                .find(|h| h.name == n)
                .expect("host present")
        };
        assert_eq!(
            by_name("keep-me").identity_file.as_deref(),
            Some(existing.as_str()),
            "a path that resolves locally stays"
        );
        assert_eq!(
            by_name("ai-unsloth").identity_file.as_deref(),
            Some("~/.ssh/id_ed25519")
        );
        assert_eq!(
            by_name("ai-unsloth").certificate_file.as_deref(),
            Some("~/.ssh/id_ed25519-cert.pub")
        );
        assert_eq!(
            by_name("wsl-box").identity_file.as_deref(),
            Some("~/.ssh/id_wsl")
        );
        assert_eq!(
            by_name("project-key").identity_file.as_deref(),
            Some("C:\\keys\\deploy.pem"),
            "no .ssh segment -> untouched"
        );
    }

    #[test]
    fn normalize_passes_unparseable_payloads_through() {
        let junk = b"this is not toml ===";
        assert_eq!(normalize_imported_hosts(junk), junk);
    }

    fn temp_paths(tag: &str) -> ImportPaths {
        let dir = std::env::temp_dir().join(format!("vsk-user-sync-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        ImportPaths {
            hosts_toml: dir.join("hosts.toml"),
            config_toml: dir.join("config.toml"),
        }
    }

    #[test]
    fn export_allowlist_never_carries_secrets() {
        let hosts = vec![test_host("web-prod-1")];
        let bundle = build_export_bundle(
            &hosts,
            Some(&SyncedSettings::from_config(&AppConfig::default())),
            None,
        )
        .expect("bundle builds");

        // Only allowlisted ids exist in the bundle.
        for id in bundle.keys() {
            assert!(
                allowed_entry_ids().contains(&id.as_str()),
                "{id:?} not allowlisted"
            );
        }
        // The secret appears nowhere in any payload — plaintext or otherwise.
        for (id, payload) in &bundle {
            let text = String::from_utf8_lossy(payload);
            assert!(
                !text.contains(SECRET_PASSWORD),
                "secret leaked into entry {id:?}: {text}"
            );
        }
        // Hosts survive the round trip minus the password.
        let hosts_json = String::from_utf8_lossy(bundle.get(ENTRY_HOSTS).unwrap());
        assert!(hosts_json.contains("web-prod-1"), "{hosts_json}");
        assert!(hosts_json.contains("deploy"), "{hosts_json}");
    }

    #[test]
    fn vault_refs_carry_names_only() {
        let hosts = vec![test_host("web-prod-1"), test_host("db-1")];
        let mut store = crate::config::vault::MemoryStore::new();
        store.store("web-prod-1", SECRET_PASSWORD).expect("store");
        // db-1 has no vault entry.
        let names = vault_reference_names(&hosts, Some(&store));
        assert_eq!(names, vec![String::from("web-prod-1")]);
        let refs_bytes = vault_refs_payload(&names).expect("payload");
        let payload = String::from_utf8_lossy(&refs_bytes);
        assert!(payload.contains("web-prod-1"));
        assert!(!payload.contains(SECRET_PASSWORD));
        assert!(!payload.contains("db-1")); // hosts without a secret are not refs either
    }

    #[tokio::test]
    async fn push_rejects_non_allowlisted_ids() {
        let dir = std::env::temp_dir().join(format!("vsk-push-reject-{}", std::process::id()));
        let staging = dir.join("staging");
        let backend_root = dir.join("backend");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(&backend_root);

        let mut payloads = BTreeMap::new();
        payloads.insert(String::from("id_tokens"), vec![0u8; 4]); // not allowlisted
        let err = push_allowlisted(&engine, &backend, "session-key", &payloads)
            .await
            .expect_err("must reject");
        assert!(err.to_string().contains("not allowlisted"));

        // The reserved manifest mirror id (issue #97) is engine-internal: it may
        // never travel as a *payload* entry through the user surface.
        let mut payloads = BTreeMap::new();
        payloads.insert(crate::sync::MANIFEST_ENTRY.to_string(), b"{}".to_vec());
        let err = push_allowlisted(&engine, &backend, "session-key", &payloads)
            .await
            .expect_err("manifest id must not be a payload entry");
        assert!(err.to_string().contains("not allowlisted"));
    }

    /// Issue #102 — the shared exit every manual push rides (the GUI `sync_push`
    /// button included) publishes the encrypted manifest mirror, so another
    /// device's preview sees what was pushed instead of stale local state.
    #[tokio::test]
    async fn push_allowlisted_publishes_the_manifest_mirror() {
        let dir = std::env::temp_dir().join(format!(
            "vsk-push-mirror-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("epoch")
                .as_millis()
        ));
        let staging = dir.join("staging");
        let backend_root = dir.join("backend");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(&backend_root);

        let mut payloads = BTreeMap::new();
        payloads.insert(
            ENTRY_HOSTS.to_string(),
            hosts_payload(&[test_host("web-prod-1")]).expect("payload"),
        );
        let outcome = push_allowlisted(&engine, &backend, "session-key", &payloads)
            .await
            .expect("allowlisted push");
        assert!(
            outcome.is_clean(),
            "clean mirror push: {:?}",
            outcome.warnings()
        );
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);

        // The entry itself is on the backend...
        assert!(backend
            .pull(ENTRY_HOSTS)
            .await
            .expect("pull hosts")
            .is_some());
        // ...and the mirror is there too: another device can fetch and open it.
        let stored = backend
            .pull(crate::sync::MANIFEST_ENTRY)
            .await
            .expect("pull mirror")
            .expect("mirror must be published by a manual push");
        assert_eq!(
            &stored[..4],
            b"VSC1",
            "mirror must be sealed like every blob"
        );
        let mirror = engine
            .fetch_remote_manifest(&backend, "session-key")
            .await
            .expect("fetch mirror")
            .expect("mirror present");
        assert!(mirror.entries.iter().any(|entry| entry.id == ENTRY_HOSTS));
    }

    /// Issue #248 (part 2): a backend whose remote ignores RFC 4915 preconditions
    /// must surface the degradation as a user-visible warning on the push summary
    /// — the round still succeeds (nothing failed), but `is_clean` goes false and
    /// the warning channel carries cause + remedy. Mirrors the WebDAV probe
    /// verdict from sync.rs through the real push exit without an HTTP server here.
    struct PreconditionIgnoringBackend {
        inner: LocalDirBackend,
    }

    #[async_trait::async_trait]
    impl SyncBackend for PreconditionIgnoringBackend {
        async fn push(&self, entry_id: &str, blob: &[u8]) -> Result<()> {
            self.inner.push(entry_id, blob).await
        }
        async fn pull(&self, entry_id: &str) -> Result<Option<Vec<u8>>> {
            self.inner.pull(entry_id).await
        }
        async fn pull_versioned(&self, entry_id: &str) -> Result<Option<StoredBlob>> {
            self.inner.pull_versioned(entry_id).await
        }
        async fn push_conditional(
            &self,
            entry_id: &str,
            blob: &[u8],
            expected: Option<&str>,
        ) -> Result<bool> {
            self.inner.push_conditional(entry_id, blob, expected).await
        }
        async fn precondition_warning(&self) -> Option<String> {
            Some(
                "cloud-sync server mock-remote ignores RFC 4915 write preconditions: conditional pushes silently degrade to unconditional overwrites. Remedy: use a precondition-aware WebDAV server or keep one writer per remote.".to_string(),
            )
        }
    }

    #[tokio::test]
    async fn push_summary_surfaces_precondition_degradation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let staging = dir.path().join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = PreconditionIgnoringBackend {
            inner: LocalDirBackend::new(dir.path().join("backend")),
        };

        let mut payloads = BTreeMap::new();
        payloads.insert(
            ENTRY_HOSTS.to_string(),
            hosts_payload(&[test_host("web-prod-1")]).expect("payload"),
        );
        let outcome = push_allowlisted(&engine, &backend, "session-key", &payloads)
            .await
            .expect("a degraded remote still pushes cleanly");

        // Nothing failed — the degradation is a warning, never an error.
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);
        assert!(outcome.remote_error.is_none());
        // ...but the round is not clean and the summary carries the notice.
        assert!(
            !outcome.is_clean(),
            "degradation notices make a round unclean"
        );
        let warnings = outcome.warnings();
        assert_eq!(
            warnings.len(),
            1,
            "exactly the degradation notice: {warnings:?}"
        );
        assert!(warnings[0].contains("ignores RFC 4915"), "{warnings:?}");
        assert!(warnings[0].contains("Remedy"), "{warnings:?}");
    }

    /// Selective per-entry sync (issue #98): a deselected entry is skipped
    /// before sealing — nothing about it reaches the backend or the manifest —
    /// while selected entries push exactly as before. An unselected id that is
    /// also *not* allowlisted still errors: selection narrows, never widens.
    #[tokio::test]
    async fn push_selected_skips_deselected_entries() {
        let dir = std::env::temp_dir().join(format!("vsk-push-selected-{}", std::process::id()));
        let staging = dir.join("staging");
        let backend_root = dir.join("backend");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(&backend_root);

        let mut payloads = BTreeMap::new();
        payloads.insert(ENTRY_HOSTS.to_string(), b"hosts v1".to_vec());
        payloads.insert(ENTRY_SETTINGS.to_string(), b"settings v1".to_vec());
        payloads.insert(ENTRY_VAULT_REFS.to_string(), b"refs v1".to_vec());

        // Only hosts is selected: settings and vault-refs stay local.
        let selected = vec![ENTRY_HOSTS.to_string()];
        let outcome = push_selected(&engine, &backend, "session-key", &selected, &payloads)
            .await
            .expect("push succeeds");
        assert!(
            outcome.is_clean(),
            "clean selective push: {:?}",
            outcome.warnings()
        );
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);

        // The backend holds exactly the hosts blob — no settings/refs blob was sealed.
        let stored: Vec<String> = std::fs::read_dir(&backend_root)
            .expect("backend readable")
            .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            stored.iter().any(|f| f.contains(ENTRY_HOSTS)),
            "hosts blob missing: {stored:?}"
        );
        assert!(
            !stored.iter().any(|f| f.contains(ENTRY_SETTINGS)),
            "settings must not sync when deselected: {stored:?}"
        );
        assert!(
            !stored.iter().any(|f| f.contains(ENTRY_VAULT_REFS)),
            "vault-refs must not sync when deselected: {stored:?}"
        );

        // The manifest records only the pushed entry.
        let manifest = crate::sync::load_manifest(&staging).expect("manifest loads");
        let ids: Vec<&str> = manifest.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec![ENTRY_HOSTS]);

        // Selective pushes must also update the encrypted remote manifest
        // mirror, otherwise another device's preview remains stale.
        let mirror = engine
            .fetch_remote_manifest(&backend, "session-key")
            .await
            .expect("fetch remote mirror")
            .expect("selective push must publish remote mirror");
        let mirrored_ids: Vec<&str> = mirror.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(mirrored_ids, vec![ENTRY_HOSTS]);

        // Selection never widens the allowlist.
        let mut bad = BTreeMap::new();
        bad.insert(String::from("secrets"), vec![0u8; 4]);
        let err = push_selected(&engine, &backend, "session-key", &selected, &bad)
            .await
            .expect_err("non-allowlisted id must still be rejected");
        assert!(err.to_string().contains("not allowlisted"));
    }

    /// Test double (issue #122): a backend that fails `push` for one chosen entry
    /// id, so a multi-entry round diverges mid-flight exactly like a flaky remote.
    struct FailOnEntry<'a> {
        inner: &'a crate::sync::LocalDirBackend,
        fail_id: &'a str,
    }

    #[async_trait::async_trait]
    impl SyncBackend for FailOnEntry<'_> {
        async fn push(&self, entry_id: &str, blob: &[u8]) -> Result<()> {
            if entry_id == self.fail_id {
                return Err(anyhow::anyhow!("simulated backend failure for {entry_id}"));
            }
            self.inner.push(entry_id, blob).await
        }

        async fn pull(&self, entry_id: &str) -> Result<Option<Vec<u8>>> {
            self.inner.pull(entry_id).await
        }

        async fn pull_versioned(&self, entry_id: &str) -> Result<Option<crate::sync::StoredBlob>> {
            self.inner.pull_versioned(entry_id).await
        }

        async fn push_conditional(
            &self,
            entry_id: &str,
            blob: &[u8],
            expected: Option<&str>,
        ) -> Result<bool> {
            self.inner.push_conditional(entry_id, blob, expected).await
        }
    }

    fn three_entry_bundle() -> BTreeMap<String, Vec<u8>> {
        let mut payloads = BTreeMap::new();
        payloads.insert(
            ENTRY_HOSTS.to_string(),
            b"[[hosts]]\nname = \"alpha\"\n".to_vec(),
        );
        payloads.insert(ENTRY_SETTINGS.to_string(), b"settings v1".to_vec());
        payloads.insert(
            ENTRY_VAULT_REFS.to_string(),
            br#"{"hosts_with_secret": ["alpha"]}"#.to_vec(),
        );
        payloads
    }

    /// Issue #122 scenario 2 — remote write succeeds for the early entries, a
    /// later entry fails: the pushed entries must be recorded as a restore point
    /// (recoverable), and the failure surfaces as a warning, not a silent Err.
    #[tokio::test]
    async fn partial_push_records_restore_point_for_the_entries_that_landed() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let staging = tmp.path().join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(tmp.path().join("remote"));

        // Alphabetical push order: hosts, settings, vault-refs — fail mid-round.
        let failing = FailOnEntry {
            inner: &backend,
            fail_id: ENTRY_SETTINGS,
        };
        let selected: Vec<String> = vec![
            ENTRY_HOSTS.to_string(),
            ENTRY_SETTINGS.to_string(),
            ENTRY_VAULT_REFS.to_string(),
        ];
        let outcome = push_selected(
            &engine,
            &failing,
            "session-key",
            &selected,
            &three_entry_bundle(),
        )
        .await
        .expect("partial success is Ok with warnings, not Err");

        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);
        assert!(
            outcome.remote_error.is_some(),
            "the failed entry must be reported"
        );
        // The restore point covers exactly what landed — hosts, not the rest.
        assert!(outcome.history_recorded);
        let listed = crate::sync_history::list_history(&tmp.path().join("history"));
        assert_eq!(listed.len(), 1, "the partial push sealed one generation");
        assert_eq!(listed[0].counts.hosts, Some(1));
        // The warning channel carries the partial failure for the UI.
        let warnings = outcome.warnings();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("partially successful"));
    }

    /// Issue #122 scenario 3 — backend push succeeds but the history dir is not
    /// writable: the result must distinguish the two outcomes — durable remote
    /// state, failed local sealing — as an Ok with a warning, never an Err that
    /// hides what actually reached the backend.
    #[tokio::test]
    async fn unwritable_history_dir_is_a_warning_not_an_error() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let staging = tmp.path().join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        // record_after_push seals into <staging parent>/history — block it with a file.
        std::fs::write(tmp.path().join("history"), b"not a directory").expect("block history dir");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(tmp.path().join("remote"));

        let selected = vec![ENTRY_HOSTS.to_string()];
        let outcome = push_selected(
            &engine,
            &backend,
            "session-key",
            &selected,
            &three_entry_bundle(),
        )
        .await
        .expect("history failure must not mask the successful push");
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);
        assert!(!outcome.history_recorded);
        assert!(outcome.history_error.is_some());
        assert!(!outcome.is_clean());
        // The backend really holds the blob — that durability is not masked.
        assert!(backend.pull(ENTRY_HOSTS).await.expect("pull").is_some());
        assert!(outcome
            .warnings()
            .iter()
            .any(|w| w.contains("restore point")));
    }

    /// Issue #122 — a fully clean push reports no warnings and sealed history;
    /// the divergence surface stays silent when nothing diverged.
    #[tokio::test]
    async fn clean_push_reports_no_warnings_and_seals_history() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let staging = tmp.path().join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(tmp.path().join("remote"));

        let selected = vec![ENTRY_HOSTS.to_string()];
        let outcome = push_selected(
            &engine,
            &backend,
            "session-key",
            &selected,
            &three_entry_bundle(),
        )
        .await
        .expect("clean push");
        assert!(outcome.is_clean(), "{:?}", outcome.warnings());
        assert_eq!(outcome.pushed, vec![ENTRY_HOSTS.to_string()]);
        assert!(outcome.history_recorded);
    }

    /// Issue #122 — the old contract survives for total failure: when nothing
    /// landed, the push is still an Err and no generation is sealed.
    #[tokio::test]
    async fn total_remote_failure_stays_an_error() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let staging = tmp.path().join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let engine = SyncEngine::new(&staging);
        let backend = crate::sync::LocalDirBackend::new(tmp.path().join("remote"));
        let failing = FailOnEntry {
            inner: &backend,
            fail_id: ENTRY_HOSTS,
        };

        let selected = vec![ENTRY_HOSTS.to_string()];
        let err = push_selected(
            &engine,
            &failing,
            "session-key",
            &selected,
            &three_entry_bundle(),
        )
        .await
        .expect_err("nothing landed — hard error");
        assert!(err.to_string().contains("simulated backend failure"));
        assert!(
            !tmp.path().join("history").exists(),
            "no generation may be sealed"
        );
    }

    #[test]
    fn preview_before_overwrite_and_conflicts_are_reported() {
        let paths = temp_paths("preview");
        std::fs::write(&paths.hosts_toml, b"local v1").expect("seed local");
        let mut payloads = BTreeMap::new();
        payloads.insert(ENTRY_HOSTS.to_string(), b"remote v2".to_vec());

        // No manifest entry → the local file counts as drifted → conflict.
        let empty = Manifest::default();
        let plan = plan_import(&empty, &payloads, &paths, &SyncSelection::all());
        let hosts_change = plan
            .changes
            .iter()
            .find(|c| c.entry_id == ENTRY_HOSTS)
            .expect("hosts planned");
        assert!(matches!(hosts_change.action, ImportAction::Conflict { .. }));
        assert_eq!(plan.conflicts().len(), 1);

        // Un-confirmed apply is refused outright.
        let err = apply_import(&plan, &payloads, &empty, &paths, false).expect_err("must block");
        assert!(err.to_string().contains("confirm"), "{err}");
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local v1"); // untouched

        // Confirmed apply overwrites atomically.
        let report = apply_import(&plan, &payloads, &empty, &paths, true).expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"remote v2");

        // Re-planning now sees the synced state as up to date.
        let manifest = Manifest {
            entries: vec![crate::sync::ManifestEntry::new(
                ENTRY_HOSTS,
                b"remote v2",
                1_700_000_000_000,
            )],
        };
        let plan2 = plan_import(&manifest, &payloads, &paths, &SyncSelection::all());
        assert!(matches!(
            plan2
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Unchanged
        ));
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-preview-{}", std::process::id())),
        )
        .ok();
    }

    #[test]
    fn tombstone_deletes_local_copy_on_import() {
        let paths = temp_paths("tombstone");
        std::fs::write(&paths.hosts_toml, b"local copy").expect("seed local");
        let manifest = Manifest {
            entries: vec![crate::sync::ManifestEntry::deleted(
                ENTRY_HOSTS,
                1_700_000_000_000,
            )],
        };
        let plan = plan_import(&manifest, &BTreeMap::new(), &paths, &SyncSelection::all());
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Delete
        ));
        let report =
            apply_import(&plan, &BTreeMap::new(), &manifest, &paths, false).expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert!(!paths.hosts_toml.exists());
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-tombstone-{}", std::process::id())),
        )
        .ok();
    }

    /// Issue #196: a read failure that is not NotFound must never collapse into
    /// `Create` (which would clobber the local file without confirmation). A
    /// directory standing at the target path fails to read on every platform,
    /// so this covers Linux and Windows alike.
    #[test]
    fn unreadable_local_target_is_blocked_never_create() {
        let paths = temp_paths("blocked-dir");
        std::fs::create_dir(&paths.hosts_toml).expect("directory stand-in");
        let payloads = BTreeMap::from([(ENTRY_HOSTS.to_string(), b"remote".to_vec())]);

        let plan = plan_import(
            &Manifest::default(),
            &payloads,
            &paths,
            &SyncSelection::all(),
        );
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .expect("hosts planned")
                .action,
            ImportAction::Blocked { .. }
        ));

        let report =
            apply_import(&plan, &payloads, &Manifest::default(), &paths, false).expect("apply");
        assert!(
            report.applied.is_empty(),
            "blocked entries are never written"
        );
        assert!(report.skipped.iter().any(|id| id == ENTRY_HOSTS));
        assert!(paths.hosts_toml.is_dir(), "the local target is untouched");
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-blocked-dir-{}", std::process::id())),
        )
        .ok();
    }

    /// Issue #196: a permission-denied read is Blocked with the OS reason
    /// surfaced, not Create. Skipped when the process can still read chmod-000
    /// files (running as root), where the premise does not hold.
    #[cfg(unix)]
    #[test]
    fn permission_denied_local_target_is_blocked() {
        use std::os::unix::fs::PermissionsExt;
        let paths = temp_paths("blocked-perm");
        std::fs::write(&paths.hosts_toml, b"drifted local").expect("seed local");
        std::fs::set_permissions(&paths.hosts_toml, std::fs::Permissions::from_mode(0o000))
            .expect("chmod 000");
        if std::fs::read(&paths.hosts_toml).is_ok() {
            // Root (or a privileged harness) ignores the mode bits — premise gone.
            std::fs::set_permissions(&paths.hosts_toml, std::fs::Permissions::from_mode(0o644))
                .ok();
            std::fs::remove_dir_all(
                std::env::temp_dir()
                    .join(format!("vsk-user-sync-blocked-perm-{}", std::process::id())),
            )
            .ok();
            return;
        }
        let payloads = BTreeMap::from([(ENTRY_HOSTS.to_string(), b"remote".to_vec())]);
        let plan = plan_import(
            &Manifest::default(),
            &payloads,
            &paths,
            &SyncSelection::all(),
        );
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .expect("hosts planned")
                .action,
            ImportAction::Blocked { .. }
        ));
        let report =
            apply_import(&plan, &payloads, &Manifest::default(), &paths, false).expect("apply");
        assert!(report.applied.is_empty());
        std::fs::set_permissions(&paths.hosts_toml, std::fs::Permissions::from_mode(0o644)).ok();
        assert_eq!(
            std::fs::read(&paths.hosts_toml).expect("restore mode"),
            b"drifted local",
            "the drifted local file survives"
        );
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-blocked-perm-{}", std::process::id())),
        )
        .ok();
    }

    /// Issue #195: the import fingerprint must bind every selected payload's
    /// digest. Identical manifest + plan with different payload bytes yields a
    /// different fingerprint — a server swapping blob bytes behind an unchanged
    /// manifest mirror can no longer satisfy the confirm gate. Determinism is
    /// pinned in the same test: identical state → identical fingerprint.
    #[test]
    fn import_fingerprint_binds_payload_digests() {
        let paths = temp_paths("fp-bind");
        let selection = SyncSelection::all();
        let manifest = Manifest::default(); // no local files → same Create plan either way
        let payloads_a = BTreeMap::from([(ENTRY_HOSTS.to_string(), b"payload-a".to_vec())]);
        let payloads_b = BTreeMap::from([(ENTRY_HOSTS.to_string(), b"payload-b".to_vec())]);
        let plan = plan_import(&manifest, &payloads_a, &paths, &selection);

        let fp_a = snapshot_fingerprint(&selection, &manifest, &plan, &payloads_a);
        let fp_b = snapshot_fingerprint(&selection, &manifest, &plan, &payloads_b);
        let fp_a2 = snapshot_fingerprint(&selection, &manifest, &plan, &payloads_a);
        assert_ne!(fp_a, fp_b, "payload byte-swap must change the fingerprint");
        assert_eq!(fp_a, fp_a2, "identical state must be deterministic");
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-fp-bind-{}", std::process::id())),
        )
        .ok();
    }

    #[test]
    fn vault_reference_tombstone_never_deletes_local_config() {
        let paths = temp_paths("vault-refs-tombstone");
        let original_config = b"[ui]\ntheme = \"dark\"\n".to_vec();
        std::fs::write(&paths.config_toml, &original_config).expect("seed config");
        let manifest = Manifest {
            entries: vec![crate::sync::ManifestEntry::deleted(
                ENTRY_VAULT_REFS,
                1_700_000_000_000,
            )],
        };

        let plan = plan_import(&manifest, &BTreeMap::new(), &paths, &SyncSelection::all());
        assert!(plan
            .changes
            .iter()
            .all(|change| change.entry_id != ENTRY_VAULT_REFS));
        apply_import(&plan, &BTreeMap::new(), &manifest, &paths, false).expect("apply");

        assert_eq!(
            std::fs::read(&paths.config_toml).expect("config must survive"),
            original_config
        );
        std::fs::remove_dir_all(std::env::temp_dir().join(format!(
            "vsk-user-sync-vault-refs-tombstone-{}",
            std::process::id()
        )))
        .ok();
    }

    #[tokio::test]
    async fn delete_entry_rejects_vault_refs_without_touching_config() {
        let paths = temp_paths("delete-vault-refs");
        let original_config = b"[ui]\ntheme = \"dark\"\n".to_vec();
        std::fs::write(&paths.config_toml, &original_config).expect("seed config");
        let staging = paths.config_toml.parent().unwrap().join("staging");
        let engine = SyncEngine::new(staging);

        let err = delete_entry(&engine, &paths, ENTRY_VAULT_REFS)
            .await
            .expect_err("vault-refs has no local file to delete");
        assert!(err.to_string().contains("no deletable local file"));
        assert_eq!(
            std::fs::read(&paths.config_toml).expect("config must survive"),
            original_config
        );
        std::fs::remove_dir_all(paths.config_toml.parent().unwrap()).ok();
    }

    #[test]
    fn settings_subset_round_trips_through_config_file() {
        let paths = temp_paths("settings");
        let mut config = AppConfig::default();
        config.ui.theme = String::from("nord");
        config.confirmations.confirm_close_tab = false;
        let payload = settings_payload(&SyncedSettings::from_config(&config)).expect("payload");
        let plan_payloads: BTreeMap<String, Vec<u8>> = [(ENTRY_SETTINGS.to_string(), payload)]
            .into_iter()
            .collect();
        let manifest = Manifest::default();
        let plan = plan_import(&manifest, &plan_payloads, &paths, &SyncSelection::all());
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_SETTINGS)
                .unwrap()
                .action,
            ImportAction::Create
        ));
        apply_import(&plan, &plan_payloads, &manifest, &paths, false).expect("apply");
        let written = std::fs::read_to_string(&paths.config_toml).expect("config written");
        assert!(written.contains("nord"));
        // #249: the payload relaxes confirmations (false) while the seeded file
        // has no [confirmations] section, so the strict default (true) governs;
        // relaxation never lands — only the UI subset applies wholesale.
        assert!(written.contains("confirm_close_tab = true"));
        // The untouched [cloud-sync] section keeps its defaults — sync config
        // itself never travels (design doc §1).
        std::fs::remove_dir_all(
            std::env::temp_dir().join(format!("vsk-user-sync-settings-{}", std::process::id())),
        )
        .ok();
    }

    #[test]
    fn confirmations_import_tightens_but_never_relaxes() {
        // Tightening: a strict local file meets a payload that asks for MORE
        // confirmation -> the synced value lands (#249).
        let paths = temp_paths("confirm-tighten");
        std::fs::write(
            &paths.config_toml,
            b"[ui]\ntheme = \"nord\"\n\n[confirmations]\nconfirm_close_tab = false\n",
        )
        .expect("seed config");
        let mut tightener = AppConfig::default();
        tightener.ui.theme = String::from("nord");
        tightener.confirmations.confirm_close_tab = true;
        let payload = settings_payload(&SyncedSettings::from_config(&tightener)).expect("payload");
        let plan_payloads: BTreeMap<String, Vec<u8>> = [(ENTRY_SETTINGS.to_string(), payload)]
            .into_iter()
            .collect();
        let manifest = Manifest::default();
        let plan = plan_import(&manifest, &plan_payloads, &paths, &SyncSelection::all());
        // The seeded local file differs from the payload, so the plan is a
        // Conflict; `true` is the confirmation the UI gives after preview —
        // this test targets the merge direction inside write_local, not the gate.
        apply_import(&plan, &plan_payloads, &manifest, &paths, true).expect("apply");
        let written = std::fs::read_to_string(&paths.config_toml).expect("config written");
        assert!(written.contains("confirm_close_tab = true"));
        std::fs::remove_dir_all(paths.config_toml.parent().unwrap()).ok();

        // Relaxation: an explicitly strict local file meets a payload that asks
        // for FEWER confirmations -> the guard stays on. Proven against a real
        // local value, not just the deserialization default.
        let relax_paths = temp_paths("confirm-relax");
        std::fs::write(
            &relax_paths.config_toml,
            b"[ui]\ntheme = \"nord\"\n\n[confirmations]\nconfirm_close_tab = true\n",
        )
        .expect("seed config");
        let mut relaxer = AppConfig::default();
        relaxer.ui.theme = String::from("nord");
        relaxer.confirmations.confirm_close_tab = false; // payload relaxes
        let payload2 = settings_payload(&SyncedSettings::from_config(&relaxer)).expect("payload");
        let plan_payloads2: BTreeMap<String, Vec<u8>> = [(ENTRY_SETTINGS.to_string(), payload2)]
            .into_iter()
            .collect();
        let plan2 = plan_import(
            &manifest,
            &plan_payloads2,
            &relax_paths,
            &SyncSelection::all(),
        );
        apply_import(&plan2, &plan_payloads2, &manifest, &relax_paths, true).expect("apply");
        let written2 = std::fs::read_to_string(&relax_paths.config_toml).expect("config written");
        assert!(written2.contains("confirm_close_tab = true"));
        std::fs::remove_dir_all(relax_paths.config_toml.parent().unwrap()).ok();
    }

    #[test]
    fn decrypt_error_is_clear_and_key_free() {
        let sealed = crate::sync::encrypt_blob(b"payload", "right-key").expect("seal");
        let err = decrypt_payload(&sealed, "wrong-key").expect_err("must fail");
        let msg = err.to_string();
        assert!(msg.contains("sync key"), "{msg}");
        assert!(
            !msg.contains("right-key") && !msg.contains("payload"),
            "error must not carry secrets: {msg}"
        );
    }

    // -----------------------------------------------------------------------
    // Issue #151 — selective-sync selection enforced on pull/preview/apply
    // -----------------------------------------------------------------------

    /// Test double (issue #151): records every entry id a pull touches, so a
    /// test can prove a deselected payload was never downloaded at all.
    struct RecordingBackend {
        inner: crate::sync::LocalDirBackend,
        pulled: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl RecordingBackend {
        fn new(root: impl Into<PathBuf>) -> Self {
            Self {
                inner: crate::sync::LocalDirBackend::new(root),
                pulled: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            }
        }

        fn pulled_ids(&self) -> Vec<String> {
            self.pulled.lock().expect("recorder lock").clone()
        }
    }

    #[async_trait::async_trait]
    impl SyncBackend for RecordingBackend {
        async fn push(&self, entry_id: &str, blob: &[u8]) -> Result<()> {
            self.inner.push(entry_id, blob).await
        }

        async fn pull(&self, entry_id: &str) -> Result<Option<Vec<u8>>> {
            self.pulled
                .lock()
                .expect("recorder lock")
                .push(entry_id.to_string());
            self.inner.pull(entry_id).await
        }

        async fn pull_versioned(&self, entry_id: &str) -> Result<Option<crate::sync::StoredBlob>> {
            self.pulled
                .lock()
                .expect("recorder lock")
                .push(entry_id.to_string());
            self.inner.pull_versioned(entry_id).await
        }

        async fn push_conditional(
            &self,
            entry_id: &str,
            blob: &[u8],
            expected: Option<&str>,
        ) -> Result<bool> {
            self.inner.push_conditional(entry_id, blob, expected).await
        }
    }

    /// Table-driven (issue #151): for each allowlisted category — hosts,
    /// settings, vault-refs — deselecting it removes it from push, pull,
    /// preview and apply alike, while the remote copy is retained: no
    /// tombstone is generated and nothing local or remote is deleted.
    #[tokio::test]
    async fn deselected_categories_never_reach_push_pull_preview_or_apply() {
        for deselected in [ENTRY_HOSTS, ENTRY_SETTINGS, ENTRY_VAULT_REFS] {
            let dir = std::env::temp_dir()
                .join(format!("vsk-selective-{deselected}-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("staging-a")).expect("staging a");
            std::fs::create_dir_all(dir.join("staging-b")).expect("staging b");
            let backend_root = dir.join("backend");
            let backend = crate::sync::LocalDirBackend::new(&backend_root);

            // Device A pushes all three categories and mirrors the manifest.
            let remote_engine = SyncEngine::new(dir.join("staging-a"));
            let all = SyncSelection::all();
            push_selected(
                &remote_engine,
                &backend,
                "session-key",
                &all.selected,
                &three_entry_bundle(),
            )
            .await
            .expect("device A push");
            remote_engine
                .push_manifest_mirror(&backend, "session-key")
                .await
                .expect("mirror");

            // This machine B deselects one category; local files exist for the
            // file-backed categories so we can prove they stay untouched.
            // The seeds carry exactly what is already synced, so plan_import
            // classifies them Unchanged and apply writes nothing — no drift
            // means no confirmation needed (#150 keeps drifted locals behind
            // an explicit confirm; that path has its own regression tests).
            let local_engine = SyncEngine::new(dir.join("staging-b"));
            let paths = temp_paths(&format!("selective-{deselected}-{}", std::process::id()));
            let bundle = three_entry_bundle();
            std::fs::write(&paths.hosts_toml, &bundle[ENTRY_HOSTS]).expect("seed hosts");
            std::fs::write(&paths.config_toml, &bundle[ENTRY_SETTINGS]).expect("seed config");
            let selection = SyncSelection::from_sync_entries(
                &all.selected
                    .iter()
                    .filter(|id| *id != deselected)
                    .cloned()
                    .collect::<Vec<String>>(),
            );
            assert!(selection.skipped.iter().any(|id| id == deselected));

            // Push surface: the deselected id never rides.
            let outcome = push_selected(
                &local_engine,
                &backend,
                "session-key",
                &selection.selected,
                &three_entry_bundle(),
            )
            .await
            .expect("selective push");
            assert!(
                !outcome.pushed.iter().any(|id| id == deselected),
                "{deselected} must not push when deselected: {:?}",
                outcome.pushed
            );

            // Pull surface: never downloaded — and therefore never decrypted.
            let recorder = RecordingBackend::new(backend_root.clone());
            let payloads = pull_payloads(&local_engine, &recorder, "session-key", &selection)
                .await
                .expect("pull");
            assert!(
                !payloads.contains_key(deselected),
                "{deselected} must not be pulled when deselected"
            );
            for pulled in recorder.pulled_ids() {
                if allowed_entry_ids().contains(&pulled.as_str()) {
                    assert!(
                        selection.is_selected(&pulled),
                        "unselected {pulled} was downloaded"
                    );
                }
            }

            // Preview surface: the canonical snapshot plans nothing for it.
            let snapshot =
                build_import_snapshot(&local_engine, &recorder, "session-key", &selection, &paths)
                    .await
                    .expect("snapshot");
            assert!(
                snapshot
                    .plan
                    .changes
                    .iter()
                    .all(|change| change.entry_id != deselected),
                "{deselected} must not be planned when deselected"
            );

            // Apply surface: nothing applied for it; local state untouched.
            let report = apply_import(
                &snapshot.plan,
                &snapshot.payloads,
                &snapshot.manifest,
                &paths,
                false,
            )
            .expect("apply");
            assert!(
                !report.applied.iter().any(|id| id == deselected),
                "{deselected} must not apply when deselected"
            );
            assert_eq!(
                std::fs::read(&paths.hosts_toml).unwrap(),
                bundle[ENTRY_HOSTS]
            );
            assert_eq!(
                std::fs::read(&paths.config_toml).unwrap(),
                bundle[ENTRY_SETTINGS]
            );

            // Deselection semantics: remote data retained — the blob is still
            // stored and the mirror entry is present, NOT tombstoned.
            let mirror = local_engine
                .fetch_remote_manifest(&backend, "session-key")
                .await
                .expect("fetch mirror")
                .expect("mirror present");
            let entry = mirror
                .entries
                .iter()
                .find(|e| e.id == deselected)
                .expect("remote entry retained");
            assert!(
                !entry.deleted,
                "deselection must never generate a tombstone"
            );
            let stored: Vec<String> = std::fs::read_dir(&backend_root)
                .expect("backend readable")
                .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
                .collect();
            assert!(
                stored.iter().any(|f| f.contains(deselected)),
                "remote blob must be retained: {stored:?}"
            );

            std::fs::remove_dir_all(&dir).ok();
            std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
        }
    }

    // -----------------------------------------------------------------------
    // Issue #150 — apply against the same merged manifest shown in preview
    // -----------------------------------------------------------------------

    /// Fixture: two devices sharing one backend. `remote_engine` stands in for
    /// whatever another device pushed; `local_engine` is this machine's staging.
    fn import_fixture(
        tag: &str,
    ) -> (
        std::path::PathBuf,
        SyncEngine,
        SyncEngine,
        crate::sync::LocalDirBackend,
    ) {
        let dir = std::env::temp_dir().join(format!("vsk-150-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("staging-a")).expect("staging a");
        std::fs::create_dir_all(dir.join("staging-b")).expect("staging b");
        let backend = crate::sync::LocalDirBackend::new(dir.join("backend"));
        let remote_engine = SyncEngine::new(dir.join("staging-a"));
        let local_engine = SyncEngine::new(dir.join("staging-b"));
        (dir, remote_engine, local_engine, backend)
    }

    /// Issue #150 — preview and apply agree: a remote-only entry is planned as
    /// Create by the canonical snapshot, applying that same snapshot writes
    /// exactly what the preview showed, and a fresh preview then sees Unchanged.
    #[tokio::test]
    async fn remote_only_entry_is_planned_and_applied_identically() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("agree");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote hosts v2", "session-key")
            .await
            .expect("push");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("150-agree-{}", std::process::id()));
        let selection = SyncSelection::all();
        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot");
        let change = snapshot
            .plan
            .changes
            .iter()
            .find(|c| c.entry_id == ENTRY_HOSTS)
            .expect("hosts planned");
        assert!(matches!(change.action, ImportAction::Create));
        // The merged manifest carries the remote version — preview saw remote state.
        assert!(snapshot
            .manifest
            .entries
            .iter()
            .any(|e| e.id == ENTRY_HOSTS && !e.deleted));

        require_matching_preview(Some(&snapshot.fingerprint), &snapshot).expect("binding holds");
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert_eq!(
            std::fs::read(&paths.hosts_toml).unwrap(),
            b"remote hosts v2"
        );

        // A fresh preview of the same state now classifies it Unchanged — the
        // applied result is exactly what was confirmed, no drift.
        let after =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot after apply");
        assert!(matches!(
            after
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Unchanged
        ));

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Issue #150 — a remote tombstone surfaces as Delete in the preview and is
    /// applied ONLY when the recomputed plan matches the confirmed fingerprint;
    /// with any mismatch nothing is touched, and the remote blob stays put.
    #[tokio::test]
    async fn remote_tombstone_applies_only_after_matching_confirmation() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("tombstone");
        // Device A syncs hosts, then tombstones it and mirrors the tombstone.
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote copy", "session-key")
            .await
            .expect("push");
        remote_engine
            .push_tombstone(ENTRY_HOSTS)
            .await
            .expect("tombstone");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("150-tombstone-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"local copy").expect("seed local");
        let selection = SyncSelection::all();
        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot");
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Delete
        ));

        // No preview on record, or a fingerprint from any other plan: refuse.
        let err = require_matching_preview(None, &snapshot).expect_err("must require a preview");
        assert!(err.to_string().contains("Preview"), "{err}");
        let err = require_matching_preview(Some("stale-fingerprint"), &snapshot)
            .expect_err("must not apply a different plan");
        assert!(err.to_string().contains("Preview"), "{err}");
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local copy"); // untouched

        // Matching confirmation: the tombstone applies; the remote blob stays.
        require_matching_preview(Some(&snapshot.fingerprint), &snapshot).expect("binding holds");
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert!(!paths.hosts_toml.exists());
        let stored: Vec<String> = std::fs::read_dir(dir.join("backend"))
            .expect("backend readable")
            .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            stored.iter().any(|f| f.contains(ENTRY_HOSTS)),
            "tombstone keeps the remote blob: {stored:?}"
        );

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    // -----------------------------------------------------------------------
    // Regression (reported 2026-12-20): "Preview import from cloud" failed
    // with `synced blob for hosts fails plaintext integrity check` after
    // another device had pushed. Both wedges below compare the pulled blob
    // against the WRONG local record — a stale digest or a tombstone.
    // -----------------------------------------------------------------------

    /// Bug 1: this machine once synced `hosts`; another machine then pushed a
    /// newer version and mirrored it. Preview merged the mirror in memory but
    /// verified the pulled blob against the on-disk staging — the stale local
    /// digest — so preview died instead of planning the remote content. The
    /// merge is persisted before pulling now (as push_round already did), and
    /// verification rides the merged truth: foreign v2 passes, the old local
    /// file surfaces as an honest Conflict for confirmation (#150/#205).
    #[tokio::test]
    async fn preview_after_foreign_push_verifies_remote_not_stale_local() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("stale-wedge");

        // Foreign push: blob sealed on the backend; its staging entry is
        // restamped deterministically so merge order cannot race now().
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v2", "session-key")
            .await
            .expect("foreign push");
        crate::sync::save_manifest(
            remote_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::new(
                    ENTRY_HOSTS,
                    b"hosts v2",
                    2_000,
                )],
            },
        )
        .expect("seed remote staging");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        // This machine's staging still records the OLD version — exactly the
        // state that wedged preview against a moved remote.
        crate::sync::save_manifest(
            local_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::new(
                    ENTRY_HOSTS,
                    b"hosts v1",
                    1_000,
                )],
            },
        )
        .expect("seed stale staging");

        let paths = temp_paths(&format!("wedge-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"hosts v1").expect("seed local");
        let selection = SyncSelection::all();

        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("preview must plan against the remote state, not fail integrity");

        // Remote truth won newest-wins and rode through to the payload.
        assert_eq!(
            snapshot.payloads.get(ENTRY_HOSTS),
            Some(&b"hosts v2".to_vec())
        );
        // The persisted staging now carries the merged entry — pull_entry's
        // verification basis moved with the remote state.
        let staging = load_manifest(local_engine.staging_dir()).expect("reload staging");
        let entry = staging
            .entries
            .iter()
            .find(|e| e.id == ENTRY_HOSTS)
            .expect("hosts entry persisted");
        assert_eq!(entry.version_ms, 2_000);
        assert!(!entry.deleted);
        // Local file is the old version → honest Conflict (confirm before
        // overwrite), never an integrity failure.
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .map(|c| &c.action),
            Some(ImportAction::Conflict { .. })
        ));

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Bug 2, same error message: a tombstoned entry keeps its remote blob by
    /// design (the manifest is the authority on "deleted", not the object
    /// store) and carries no digest — verifying against that empty placeholder
    /// can never pass. Once this machine deleted `hosts` itself (staging
    /// tombstone via push_tombstone or a persisted merge), every preview
    /// wedged on the retained blob. pull_entry now reports no payload for
    /// tombstones; plan_import surfaces Delete from the manifest alone, and
    /// apply removes the local file while the remote blob stays put (#150).
    #[tokio::test]
    async fn tombstoned_local_entry_with_retained_blob_plans_delete_not_error() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("tomb-wedge");

        // Blob present on the backend — deletion never removes it.
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("seed blob");

        // Both machines carry the tombstone (deterministic stamp): the mirror
        // agrees, so the merge keeps it either way.
        let tomb = Manifest {
            entries: vec![crate::sync::ManifestEntry::deleted(ENTRY_HOSTS, 2_000)],
        };
        crate::sync::save_manifest(local_engine.staging_dir(), &tomb)
            .expect("seed local tombstone");
        crate::sync::save_manifest(remote_engine.staging_dir(), &tomb)
            .expect("seed remote tombstone");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror tombstone");

        let paths = temp_paths(&format!("tomb-wedge-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"hosts v1").expect("seed local file");
        let selection = SyncSelection::all();

        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("a tombstone must not fail plaintext integrity check");

        // Nothing importable: the leftover blob is never offered as content.
        assert!(!snapshot.payloads.contains_key(ENTRY_HOSTS));
        let change = snapshot
            .plan
            .changes
            .iter()
            .find(|c| c.entry_id == ENTRY_HOSTS)
            .expect("hosts planned");
        assert!(matches!(change.action, ImportAction::Delete));

        // Apply: the local file goes; the remote blob stays (design).
        require_matching_preview(Some(&snapshot.fingerprint), &snapshot).expect("binding holds");
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert!(!paths.hosts_toml.exists());

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Issue #150 — the remote manifest moves between preview and apply: the
    /// recomputed fingerprint differs (and the classification changes too), so
    /// apply demands a fresh preview instead of silently drifting.
    #[tokio::test]
    async fn remote_change_between_preview_and_apply_forces_repreview() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("drift");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote hosts v1", "session-key")
            .await
            .expect("push v1");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v1");

        let paths = temp_paths(&format!("150-drift-{}", std::process::id()));
        let selection = SyncSelection::all();
        let before =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot");
        assert!(matches!(
            before
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Create
        ));

        // The user edits locally AND another device publishes a newer version
        // after the preview — both moves must invalidate the confirmation.
        std::fs::write(&paths.hosts_toml, b"local edit").expect("local drift");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote hosts v2", "session-key")
            .await
            .expect("push v2");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v2");

        let after =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot after");
        assert_ne!(before.fingerprint, after.fingerprint);
        // Classification changed too: Create -> Conflict (drifted local vs newer remote).
        assert!(matches!(
            after
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Conflict { .. }
        ));
        let err = require_matching_preview(Some(&before.fingerprint), &after)
            .expect_err("must reject silent drift");
        assert!(err.to_string().contains("Preview"), "{err}");
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local edit"); // untouched

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Issue #150 — the pre-existing local-drift/conflict gate still fires under
    /// the new binding: an unconfirmed conflict apply is refused outright;
    /// confirming the previewed plan overwrites atomically.
    #[tokio::test]
    async fn local_drift_conflict_protection_still_fires() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("conflict");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote v2", "session-key")
            .await
            .expect("push");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("150-conflict-{}", std::process::id()));
        // Local copy drifted: differs from the payload and from the manifest digest.
        std::fs::write(&paths.hosts_toml, b"local edited").expect("seed drift");
        let selection = SyncSelection::all();
        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot");
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Conflict { .. }
        ));
        // Nothing moved between preview and apply — the binding holds.
        require_matching_preview(Some(&snapshot.fingerprint), &snapshot).expect("binding holds");

        // Un-confirmed apply is refused outright; the local copy survives.
        let err = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect_err("must block");
        assert!(err.to_string().contains("confirm"), "{err}");
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local edited");

        // Confirmed apply overwrites atomically — the conflict the preview showed.
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            true,
        )
        .expect("confirmed apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"remote v2");

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    // ---------------------------------------------------------------------
    // Issue #170 — outgoing (push) preview
    // ---------------------------------------------------------------------

    /// Build a payload bundle from (entry id, plaintext) pairs.
    fn outgoing_bundle(entries: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
        entries
            .iter()
            .map(|(id, bytes)| ((*id).to_string(), bytes.to_vec()))
            .collect()
    }

    /// Issue #170 — the preview classifies each selected category against the
    /// last published state (unchanged vs replace) and never writes: the remote
    /// blob is byte-identical before and after a preview round.
    #[tokio::test]
    async fn outgoing_preview_reports_unchanged_and_changed_categories() {
        let (dir, _other_engine, local_engine, backend) = import_fixture("outgoing-basic");
        // This device publishes hosts once — its staging manifest now records
        // that payload's digest as the last published state.
        local_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("publish v1");
        local_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v1");

        let selection = SyncSelection::all();
        let blob_before = backend
            .pull(ENTRY_HOSTS)
            .await
            .expect("pull")
            .expect("blob present");

        // Same payload as published → unchanged, and a no-op plan.
        let snapshot = build_outgoing_snapshot(
            &local_engine,
            &backend,
            "session-key",
            &selection,
            &outgoing_bundle(&[(ENTRY_HOSTS, b"hosts v1")]),
        )
        .await
        .expect("snapshot");
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            OutgoingAction::Unchanged
        ));
        assert!(!snapshot.plan.has_changes());

        // Edited payload → replace (remote is not newer than own publish).
        let snapshot = build_outgoing_snapshot(
            &local_engine,
            &backend,
            "session-key",
            &selection,
            &outgoing_bundle(&[(ENTRY_HOSTS, b"hosts v2")]),
        )
        .await
        .expect("snapshot after edit");
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            OutgoingAction::Replace
        ));
        assert!(snapshot.plan.has_changes());

        // Preview performed no writes: the stored blob is untouched.
        let blob_after = backend
            .pull(ENTRY_HOSTS)
            .await
            .expect("pull")
            .expect("blob");
        assert_eq!(blob_before, blob_after, "preview must never write");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #170 — deselected categories never appear in the outgoing plan:
    /// only selected ids ride, exactly like the import side (#151).
    #[tokio::test]
    async fn deselected_categories_never_appear_in_outgoing_preview() {
        let (dir, _other_engine, local_engine, backend) = import_fixture("outgoing-select");
        local_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("publish");
        local_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        // Only `settings` selected; hosts deselected.
        let selection = SyncSelection::from_sync_entries(&[ENTRY_SETTINGS.to_string()]);
        let snapshot = build_outgoing_snapshot(
            &local_engine,
            &backend,
            "session-key",
            &selection,
            &outgoing_bundle(&[
                (ENTRY_HOSTS, b"hosts v1"),
                (ENTRY_SETTINGS, b"settings payload"),
            ]),
        )
        .await
        .expect("snapshot");
        let planned: Vec<&str> = snapshot
            .plan
            .changes
            .iter()
            .map(|c| c.entry_id.as_str())
            .collect();
        assert_eq!(planned, vec![ENTRY_SETTINGS]);
        assert!(selection.skipped.contains(&ENTRY_HOSTS.to_string()));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #170 — a remote copy newer than this device's own publish is a
    /// concurrent update: it must be confirmed before replacing, and nothing
    /// reaches the backend while unconfirmed.
    #[tokio::test]
    async fn concurrent_remote_update_requires_confirmation_before_replacing() {
        let (dir, other_engine, local_engine, backend) = import_fixture("outgoing-conflict");
        // This device publishes v1; another device later publishes different content.
        local_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("publish v1");
        local_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v1");
        // Guarantee a strictly newer version stamp than this device's publish.
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        other_engine
            .push_entry(&backend, ENTRY_HOSTS, b"other device v2", "session-key")
            .await
            .expect("remote push v2");
        other_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v2");

        let selection = SyncSelection::all();
        let snapshot = build_outgoing_snapshot(
            &local_engine,
            &backend,
            "session-key",
            &selection,
            &outgoing_bundle(&[(ENTRY_HOSTS, b"hosts edited here")]),
        )
        .await
        .expect("snapshot");
        let change = snapshot
            .plan
            .changes
            .iter()
            .find(|c| c.entry_id == ENTRY_HOSTS)
            .expect("hosts planned");
        assert!(
            matches!(change.action, OutgoingAction::ConcurrentUpdate { .. }),
            "expected concurrent update, got {:?}",
            change.action
        );
        assert_eq!(snapshot.plan.conflicts().len(), 1);

        // Unconfirmed apply is refused outright — the remote copy survives.
        let err = require_confirmed_outgoing(&snapshot.plan, false).expect_err("must block");
        assert!(err.to_string().contains("confirm"), "{err}");
        // Confirmed apply passes the gate (the actual push rides push_selected).
        require_confirmed_outgoing(&snapshot.plan, true).expect("confirmed passes");

        let blob = backend
            .pull(ENTRY_HOSTS)
            .await
            .expect("pull")
            .expect("blob");
        assert_eq!(
            decrypt_blob(&blob, "session-key").expect("decrypt"),
            b"other device v2"[..],
            "the other device's copy must survive an unconfirmed apply"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #170 mirror of `remote_change_between_preview_and_apply_forces_repreview`:
    /// a remote move — or a local payload edit — between preview and apply changes
    /// the fingerprint and forces a fresh preview; nothing is pushed on rejection.
    #[tokio::test]
    async fn remote_change_between_outgoing_preview_and_apply_forces_repreview() {
        let (dir, other_engine, local_engine, backend) = import_fixture("outgoing-drift");
        local_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("publish v1");
        local_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v1");

        let selection = SyncSelection::all();
        let bundle = outgoing_bundle(&[(ENTRY_HOSTS, b"hosts v1")]);
        let before =
            build_outgoing_snapshot(&local_engine, &backend, "session-key", &selection, &bundle)
                .await
                .expect("snapshot");

        // No preview on record → apply refuses even before any drift.
        let err = require_matching_outgoing_preview(None, &before).expect_err("needs preview");
        assert!(err.to_string().contains("Preview"), "{err}");

        // Another device publishes a newer version after the preview.
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        other_engine
            .push_entry(&backend, ENTRY_HOSTS, b"other device v2", "session-key")
            .await
            .expect("remote push v2");
        other_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v2");

        let after =
            build_outgoing_snapshot(&local_engine, &backend, "session-key", &selection, &bundle)
                .await
                .expect("snapshot after remote move");
        assert_ne!(before.fingerprint, after.fingerprint);
        let err = require_matching_outgoing_preview(Some(&before.fingerprint), &after)
            .expect_err("must reject silent drift");
        assert!(err.to_string().contains("Preview"), "{err}");

        // A local payload edit between preview and apply is drift too: the
        // fingerprint binds the exact digests this device would send.
        let edited = outgoing_bundle(&[(ENTRY_HOSTS, b"hosts v1 - edited locally")]);
        let local_drift =
            build_outgoing_snapshot(&local_engine, &backend, "session-key", &selection, &edited)
                .await
                .expect("snapshot after local edit");
        assert_ne!(before.fingerprint, local_drift.fingerprint);
        require_matching_outgoing_preview(Some(&before.fingerprint), &local_drift)
            .expect_err("must reject local drift");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// Issue #170 — a push whose every selected category is already up to date is
    /// a clean no-op: `has_changes` is false, the fingerprint is deterministic, and
    /// an empty selection plans nothing at all.
    #[tokio::test]
    async fn no_op_outgoing_push_is_reported_cleanly() {
        let (dir, _other_engine, local_engine, backend) = import_fixture("outgoing-noop");
        local_engine
            .push_entry(&backend, ENTRY_HOSTS, b"hosts v1", "session-key")
            .await
            .expect("publish v1");
        local_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror v1");

        let bundle = outgoing_bundle(&[(ENTRY_HOSTS, b"hosts v1")]);
        let selection = SyncSelection::all();
        let first =
            build_outgoing_snapshot(&local_engine, &backend, "session-key", &selection, &bundle)
                .await
                .expect("snapshot 1");
        let second =
            build_outgoing_snapshot(&local_engine, &backend, "session-key", &selection, &bundle)
                .await
                .expect("snapshot 2");
        assert!(!first.plan.has_changes());
        assert!(first
            .plan
            .changes
            .iter()
            .all(|c| matches!(c.action, OutgoingAction::Unchanged)));
        // Deterministic: identical state always yields the same fingerprint, so
        // the confirmed preview binds cleanly to an unchanged apply.
        assert_eq!(first.fingerprint, second.fingerprint);
        require_matching_outgoing_preview(Some(&first.fingerprint), &second)
            .expect("binding holds");

        // Nothing selected → nothing planned → also a no-op.
        let empty = build_outgoing_snapshot(
            &local_engine,
            &backend,
            "session-key",
            &SyncSelection::from_sync_entries(&[]),
            &bundle,
        )
        .await
        .expect("empty snapshot");
        assert!(empty.plan.changes.is_empty());
        assert!(!empty.plan.has_changes());

        std::fs::remove_dir_all(&dir).ok();
    }

    /// #205 defense-in-depth: entry ids outside the file-backed pair never resolve
    /// to a local path — crafted selections or plans cannot reach config.toml
    /// through an unexpected id.
    #[test]
    fn unknown_entry_ids_never_resolve_to_local_files() {
        let dir = std::env::temp_dir().join(format!(
            "vsk-user-sync-unknown-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let paths = ImportPaths {
            hosts_toml: dir.join("hosts.toml"),
            config_toml: dir.join("config.toml"),
        };
        std::fs::write(&paths.config_toml, b"original").expect("seed config");

        // Preview: an unknown id carried in a hand-crafted selection is never planned.
        let selection = SyncSelection {
            selected: vec!["totally-unknown".to_string()],
            skipped: vec![],
        };
        let mut payloads = BTreeMap::new();
        payloads.insert("totally-unknown".to_string(), b"evil".to_vec());
        let plan = plan_import(&Manifest::default(), &payloads, &paths, &selection);
        assert!(
            plan.changes.iter().all(|c| c.entry_id != "totally-unknown"),
            "unknown id must never be planned: {:?}",
            plan.changes
        );

        // Apply: a crafted Delete for an unknown id is skipped; config.toml stays.
        let mut crafted = SyncPlan::default();
        crafted.changes.push(PlannedChange {
            entry_id: "totally-unknown".to_string(),
            action: ImportAction::Delete,
        });
        let report = apply_import(
            &crafted,
            &BTreeMap::new(),
            &Manifest::default(),
            &paths,
            false,
        )
        .expect("apply should skip non-file ids, not fail");
        assert!(report.skipped.contains(&"totally-unknown".to_string()));
        assert_eq!(
            std::fs::read(&paths.config_toml).expect("config intact"),
            b"original"
        );

        std::fs::remove_dir_all(&dir).ok();
    }
    /// Issue #205: an imported entry is adopted only when the payload it carries
    /// re-hashes to the digest the merged manifest recorded for that id — the
    /// binding is checked before any write, and a matching payload imports.
    #[test]
    fn apply_import_adopts_entry_when_manifest_digest_matches() {
        let paths = temp_paths("205-binding-match");
        let payload = b"remote v2".to_vec();
        let mut payloads = BTreeMap::new();
        payloads.insert(ENTRY_HOSTS.to_string(), payload.clone());
        let manifest = Manifest {
            entries: vec![crate::sync::ManifestEntry::new(
                ENTRY_HOSTS,
                &payload,
                1_700_000_000_000,
            )],
        };
        let plan = plan_import(&manifest, &payloads, &paths, &SyncSelection::all());
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Create
        ));
        let report = apply_import(&plan, &payloads, &manifest, &paths, false).expect("apply");
        assert_eq!(report.applied, vec![ENTRY_HOSTS.to_string()]);
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), payload);
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Issue #205: a payload whose bytes do not re-hash to the manifest's
    /// recorded digest is refused outright — confirmed or not — and the local
    /// state stays exactly as it was before the import.
    #[test]
    fn apply_import_refuses_mismatched_digest_and_leaves_state_untouched() {
        let paths = temp_paths("205-binding-mismatch");
        std::fs::write(&paths.hosts_toml, b"local v1").expect("seed local");
        let mut payloads = BTreeMap::new();
        payloads.insert(ENTRY_HOSTS.to_string(), b"remote v2".to_vec());
        // The manifest vouches for different bytes than the payload carries —
        // a stale or swapped blob behind an untouched manifest entry.
        let manifest = Manifest {
            entries: vec![crate::sync::ManifestEntry::new(
                ENTRY_HOSTS,
                b"swapped blob",
                1_700_000_000_000,
            )],
        };
        let plan = plan_import(&manifest, &payloads, &paths, &SyncSelection::all());
        assert!(matches!(
            plan.changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Conflict { .. }
        ));
        // Even with conflicts confirmed, the broken binding refuses the import.
        let err = apply_import(&plan, &payloads, &manifest, &paths, true)
            .expect_err("mismatched binding must refuse");
        assert!(
            err.to_string().contains("does not match its manifest"),
            "{err}"
        );
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local v1"); // untouched
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Issue #248 first finding: a push whose staging state diverges from the remote
    /// mirror — same entry, different content, stamped by *different* devices — must
    /// surface a conflict warning naming both sides instead of silently resolving by
    /// wall clock. The winner stays deterministic newest-wins and convergence is
    /// unchanged; only the silence is gone.
    #[tokio::test]
    async fn push_surfaces_cross_device_merge_conflict() {
        let dir = std::env::temp_dir().join(format!("vsk-conflict-248-{}", std::process::id()));
        let staging = dir.join("staging");
        std::fs::create_dir_all(&staging).expect("staging");
        let backend = LocalDirBackend::new(dir.join("backend"));

        // This machine's staging carries an entry stamped by "device-a".
        let engine = SyncEngine::new(&staging);
        let local = Manifest {
            entries: vec![
                crate::sync::ManifestEntry::new(ENTRY_HOSTS, b"local-edit", 1_000)
                    .with_origin("device-a"),
            ],
        };
        crate::sync::save_manifest(engine.staging_dir(), &local).expect("seed staging");

        // The remote mirror carries the same entry with different content stamped by
        // "device-b" — two devices, independently edited.
        let remote = Manifest {
            entries: vec![
                crate::sync::ManifestEntry::new(ENTRY_HOSTS, b"remote-edit", 2_000)
                    .with_origin("device-b"),
            ],
        };
        let blob = crate::sync::encrypt_blob(
            &serde_json::to_vec(&remote).expect("serialize mirror"),
            "session-key",
        )
        .expect("seal mirror");
        backend
            .push(crate::sync::MANIFEST_ENTRY, &blob)
            .await
            .expect("seed mirror");

        // This round pushes a fresh hosts edit: the fetch-merge sees both foreign
        // stamps diverging on the same entry.
        let mut payloads = BTreeMap::new();
        payloads.insert(ENTRY_HOSTS.to_string(), b"this-machine-edit".to_vec());
        let outcome = push_allowlisted(&engine, &backend, "session-key", &payloads)
            .await
            .expect("conflicted round");

        assert!(
            !outcome.is_clean(),
            "a cross-device conflict must make the round unclean"
        );
        let warnings = outcome.warnings();
        let conflict = warnings
            .iter()
            .find(|w| w.contains("sync conflict"))
            .cloned()
            .expect("cross-device conflict must be surfaced as a warning");
        assert!(
            conflict.contains("device-a") && conflict.contains("device-b"),
            "{conflict}"
        );
        // The round still converged: the entry pushed, and the merge winner stayed
        // deterministic (newest-wins) — only the silence is gone.
        assert!(outcome.pushed.iter().any(|id| id == ENTRY_HOSTS));
        std::fs::remove_dir_all(&dir).ok();
    }

    // -----------------------------------------------------------------------
    // Wedged-sync escape hatches + the normalization/digest root cause
    // -----------------------------------------------------------------------

    /// Root-cause regression (#183 x #205): a hosts payload carrying another
    /// machine's `.ssh` key path and a non-manual source is normalized for THIS
    /// machine on arrival, while the manifest digest vouches for the RAW pushed
    /// bytes. The old path re-hashed the normalized form against the raw digest
    /// and refused the correctly-paired fresh blob as "stale or swapped"; the
    /// plan likewise flagged clean imports as permanent conflicts. Payloads now
    /// stay wire-raw through pull/plan/verify; normalization happens at write
    /// time only.
    #[tokio::test]
    async fn foreign_key_path_hosts_import_passes_the_digest_binding() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("foreign-key");
        // The raw payload exactly as the source machine sealed it.
        let raw: &[u8] = b"[[hosts]]\nname = \"web\"\nhostname = \"10.0.0.8\"\nsource = \"ssh_config\"\nidentity_file = \"/vsk-no-such-dir/.ssh/id_ed25519\"\n";
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, raw, "session-key")
            .await
            .expect("push raw");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("foreign-key-{}", std::process::id()));
        let selection = SyncSelection::all();
        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot");
        // Pulled payloads are wire-raw: the vocabulary the manifest digest uses.
        assert_eq!(
            snapshot
                .payloads
                .get(ENTRY_HOSTS)
                .expect("payload")
                .as_slice(),
            raw
        );

        // Plain apply (no conflicts — fresh install) passes the binding and
        // writes the machine-normalized form.
        let report = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect("a correctly-paired fresh blob must pass the binding");
        assert!(report.applied.contains(&ENTRY_HOSTS.to_string()));
        let written =
            String::from_utf8(std::fs::read(&paths.hosts_toml).expect("written")).expect("utf8");
        assert!(
            written.contains("~/.ssh/id_ed25519"),
            "key path remapped locally: {written}"
        );
        assert!(
            !written.contains("/vsk-no-such-dir"),
            "foreign path gone: {written}"
        );

        // The imported copy previews as Unchanged — no perpetual "edited since
        // the last sync" conflict for a file nobody edited.
        let after =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot after apply");
        assert!(matches!(
            after
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Unchanged
        ));
        assert!(after.plan.conflicts().is_empty());

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Force import overrides a drifted local copy with NO confirm flag: the
    /// server wins wholesale, the baselines adopt the server entries instead of
    /// the stale local record, and the next preview is clean (Unchanged, zero
    /// conflicts) — the wedge is gone.
    #[tokio::test]
    async fn force_import_overrides_drifted_local_copy_server_wins() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("force-drift");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote hosts v2", "session-key")
            .await
            .expect("push");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("force-drift-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"local edited").expect("seed drift");
        // A stale local baseline recording different bytes — the wedged case.
        crate::sync::save_manifest(
            local_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::new(
                    ENTRY_HOSTS,
                    b"other bytes",
                    1_000,
                )],
            },
        )
        .expect("seed stale baseline");

        let selection = SyncSelection::all();
        let report = force_import(&local_engine, &backend, "session-key", &selection, &paths)
            .await
            .expect("force import over drift");
        assert!(report.applied.contains(&ENTRY_HOSTS.to_string()));
        assert_eq!(
            std::fs::read(&paths.hosts_toml).unwrap(),
            b"remote hosts v2"
        );

        // Baselines adopted wholesale from the server snapshot — not left to
        // newest-wins against the clock-skewed local entry.
        let staged = load_manifest(local_engine.staging_dir()).expect("staged");
        let entry = staged
            .entries
            .iter()
            .find(|e| e.id == ENTRY_HOSTS)
            .expect("adopted");
        assert!(!entry.deleted && !entry.sha256.is_empty());

        // Next preview is clean: the overwritten copy previews Unchanged.
        let after =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("snapshot after force");
        assert!(matches!(
            after
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Unchanged
        ));
        assert!(after.plan.conflicts().is_empty());

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Force import verifies AFTER decryption against the freshly-fetched mirror:
    /// a server-side blob/manifest disagreement refuses the whole import with
    /// local state untouched — fail-closed even in force mode.
    #[tokio::test]
    async fn force_import_refuses_server_side_blob_manifest_mismatch() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("force-mismatch");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote v1", "session-key")
            .await
            .expect("push v1");
        // Corrupt the pairing server-side: restamp the mirror with a digest for
        // DIFFERENT bytes while the stored blob still carries v1.
        crate::sync::save_manifest(
            remote_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::new(
                    ENTRY_HOSTS,
                    b"remote v2",
                    2_000,
                )],
            },
        )
        .expect("restamp");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror with v2 digest");

        let paths = temp_paths(&format!("force-mismatch-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"local v1").expect("seed");
        let selection = SyncSelection::all();
        let err = force_import(&local_engine, &backend, "session-key", &selection, &paths)
            .await
            .expect_err("must refuse a mismatched pair");
        assert!(err.to_string().contains("does not match"), "{err}");
        assert_eq!(std::fs::read(&paths.hosts_toml).unwrap(), b"local v1"); // untouched

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Force import propagates a server tombstone by removing the local copy —
    /// the retained remote blob stays (design) and the baseline adopts the marker.
    #[tokio::test]
    async fn force_import_removes_locally_copied_tombstoned_entry() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("force-tomb");
        let paths = temp_paths(&format!("force-tomb-{}", std::process::id()));
        std::fs::write(&paths.hosts_toml, b"local hosts").expect("seed local copy");

        // Server-side tombstone, mirrored.
        crate::sync::save_manifest(
            remote_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::deleted(ENTRY_HOSTS, 2_000)],
            },
        )
        .expect("seed tombstone");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror tombstone");

        let selection = SyncSelection::all();
        let report = force_import(&local_engine, &backend, "session-key", &selection, &paths)
            .await
            .expect("force tombstone");
        assert!(report.applied.contains(&ENTRY_HOSTS.to_string()));
        assert!(!paths.hosts_toml.exists());
        let staged = load_manifest(local_engine.staging_dir()).expect("staged");
        assert!(
            staged
                .entries
                .iter()
                .any(|e| e.id == ENTRY_HOSTS && e.deleted),
            "tombstone adopted into the baseline"
        );

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }

    /// Clear-then-pull: erasing the local synced copies and the baseline makes
    /// the next snapshot rebuild cleanly from the cloud — Create, zero conflicts,
    /// baseline re-seeded — and applying restores exact remote state.
    #[tokio::test]
    async fn clear_local_sync_data_then_pull_rebuilds_clean_state() {
        let (dir, remote_engine, local_engine, backend) = import_fixture("clear-pull");
        remote_engine
            .push_entry(&backend, ENTRY_HOSTS, b"remote hosts v1", "session-key")
            .await
            .expect("push");
        remote_engine
            .push_manifest_mirror(&backend, "session-key")
            .await
            .expect("mirror");

        let paths = temp_paths(&format!("clear-pull-{}", std::process::id()));
        // Wedged local state: drifted copy + settings copy + stale baseline.
        std::fs::write(&paths.hosts_toml, b"local edited").expect("drift");
        std::fs::write(&paths.config_toml, b"[ui]\n").expect("settings copy");
        crate::sync::save_manifest(
            local_engine.staging_dir(),
            &Manifest {
                entries: vec![crate::sync::ManifestEntry::new(
                    ENTRY_HOSTS,
                    b"other bytes",
                    1_000,
                )],
            },
        )
        .expect("stale baseline");

        let report = clear_local_sync_data(local_engine.staging_dir(), &paths).expect("clear");
        assert_eq!(
            report.removed,
            vec!["hosts".to_string(), "settings".to_string()]
        );
        assert!(report.baseline_cleared);
        assert!(!paths.hosts_toml.exists());
        assert!(!paths.config_toml.exists());
        assert!(!local_engine
            .staging_dir()
            .join(crate::sync::MANIFEST_FILE)
            .exists());

        let selection = SyncSelection::all();
        let snapshot =
            build_import_snapshot(&local_engine, &backend, "session-key", &selection, &paths)
                .await
                .expect("fresh snapshot after clear");
        assert!(matches!(
            snapshot
                .plan
                .changes
                .iter()
                .find(|c| c.entry_id == ENTRY_HOSTS)
                .unwrap()
                .action,
            ImportAction::Create
        ));
        assert!(snapshot.plan.conflicts().is_empty());
        let applied = apply_import(
            &snapshot.plan,
            &snapshot.payloads,
            &snapshot.manifest,
            &paths,
            false,
        )
        .expect("apply after clear");
        assert!(applied.applied.contains(&ENTRY_HOSTS.to_string()));
        assert_eq!(
            std::fs::read(&paths.hosts_toml).unwrap(),
            b"remote hosts v1"
        );
        // The baseline was re-seeded from the mirror during the snapshot.
        let staged = load_manifest(local_engine.staging_dir()).expect("re-seeded");
        assert!(staged
            .entries
            .iter()
            .any(|e| e.id == ENTRY_HOSTS && !e.deleted));

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(paths.hosts_toml.parent().unwrap()).ok();
    }
}
