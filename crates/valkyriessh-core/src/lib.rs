//! OmnySSH core — the frontend-agnostic engine.
//!
//! Hosts the SSH engine, configuration handling, domain events, and the
//! self-updater. Frontends (the `omnyssh` TUI today, others later) depend on
//! this crate and never the other way around: nothing here may depend on
//! terminal-rendering, input, or CLI crates.

/// Optional lightweight AI assistant foundation (#17, Phase-2a): settings section,
/// privacy redaction guard, provider trait, deterministic diagnostics. No UI, no
/// bundled model, nothing enabled or started automatically.
pub mod ai;
pub mod config;
pub mod diagnostics;
pub mod event;
pub mod fleet_history;
/// Platform-neutral secret storage (#96 phase 2): a `SecretStore` trait, a volatile
/// in-memory backend for tests/desktop fallback, and an Android Keystore adapter
/// behind `cfg(target_os = "android")`. Production consumer (issue #172): the
/// device vault layer below wires it in as an ADDITIONAL OS-backed protection;
/// physical-device runtime proof is pending (#96 phase 4).
pub mod secrets;
pub mod ssh;
pub mod sync;
/// Encrypted restore points for cloud sync (issue 106): sealed generation
/// snapshots, retention pruning, and preview/apply rollback that rides the same
/// import transaction engine as user_sync.
pub mod sync_history;
/// Issue #291: classified, deduplicated warnings for app-config read failures in
/// the background sync loop — visible degradation instead of silent skipping.
pub mod sync_warning;
pub mod update;
/// User-facing cloud-sync orchestration (issue #66 phase 3): allowlisted export/import,
/// preview-before-overwrite, per-session sync key. Built on the `sync` engine.
pub mod user_sync;
pub mod utils;
/// OS-backed device protection layer over the password vault (issue #172):
/// composes `secrets` (Android Keystore on device) to wrap the vault's derived
/// master-key material. FileVault stays source of truth and recovery path;
/// desktop seam inactive — FileVault behaviour byte-identical there.
pub mod vault_device;
