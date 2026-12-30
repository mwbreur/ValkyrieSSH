# Cloud configuration sync — design (issue #66)

Upstream request from timhartmann7/omnyssh #166: optionally sync the host list
and settings across machines via user-owned cloud storage. Privacy-sensitive —
**the vault master password must never sync**. Design first, engine second, UI
last.

## 1. What syncs — and what never does

| Item | Synced? | Form |
|---|---|---|
| `hosts.toml` (host entries: name, host, port, user, key paths) | yes | encrypted blob |

Every host travels — including ones parsed from `~/.ssh/config` on the source machine (#183). On arrival each entry becomes app-managed and its SSH key paths are remapped for the local platform (foreign `.ssh` paths that don't resolve locally become `~/.ssh/<file>`), so a Windows workstation and a Linux laptop share one host list without carrying impossible absolute paths across.
| Settings subset (`config.toml`: UI prefs, confirmations, `[ai]` toggles) | yes, selected keys only | encrypted blob |
| Vault *references* (which hosts have a stored secret) | yes — names only | encrypted blob |
| Vault secrets / master password | **never** | — |
| Private keys, agent tokens, session data | **never** | — |

Syncing is opt-in and per-machine: two machines each keep their own local
state; the cloud is a dumb rendezvous point, not an authority.

## 2. Threat model

- **The server sees opaque blobs only.** Every payload is sealed before it
  leaves the machine: argon2id KDF (same OWASP-floor parameters as the password
  vault) → AES-256-GCM envelope `VSC1` = magic(4) ‖ salt(16) ‖ nonce(12) ‖
  ciphertext‖tag. The crypto helpers are *reused* from `config::vault`, not
  reimplemented, so vault and sync share one audited code path.
- A compromised or curious storage provider learns: blob sizes, timestamps,
  entry ids (metadata visible to any backend), nothing about hostnames, users,
  or secrets. Plaintext never exists server-side; the client decrypts with the
  user's passphrase/sync key.
- **Tamper detection is structural**: GCM authentication means a flipped bit,
  truncation, or substituted blob fails decryption indistinguishably from a
  wrong key — no "corrupted but usable" fallback path exists (same discipline
  as the vault: corruption ≠ unlock).
- **Integrity double-check**: the local manifest records the sha256 of each
  *plaintext* payload; after decrypting a pulled blob the digest is verified,
  so even a validly-resealed-by-mistake blob is rejected.
- The master password itself never touches disk or network; a wrong sync key
  is indistinguishable from corruption at the GCM layer.

## 3. Transport: a generic backend trait (pluggable)

The network is deliberately *not* part of phase 1. Phase 1 ships
`SyncBackend` — an async `push(entry_id, blob)` / `pull(entry_id)` trait —
because WebDAV and S3 are the two most likely user-owned targets and both map
onto "put/get an opaque object under a key":

```rust
#[async_trait]
pub trait SyncBackend: Send + Sync {
    async fn push(&self, entry_id: &str, blob: &[u8]) -> Result<()>;
    async fn pull(&self, entry_id: &str) -> Result<Option<Vec<u8>>>;
}
```

- `LocalDirBackend` (plain directory) is the reference implementation used by
  tests and phase-1 dry runs.
- Phase 2 added `WebDAVBackend` (reqwest) behind the same trait; entry ids are
  validated as safe single path components. `LocalDirBackend` and WebDAV are
  implemented; an S3 backend is not currently implemented.
- No SDK dependencies enter the workspace for phase 1; nothing compiles that
  isn't used yet.

## 4. Local state: manifest & staging folder

Under the app config dir, `sync/staging/` holds `manifest.json`:

```json
{ "entries": [ { "id": "hosts", "version_ms": 1738000000000,
                 "sha256": "<hex digest of plaintext>" } ] }
```

Only ids, timestamps and digests — never payloads or secrets. The manifest is
the merge substrate; blobs are content-addressed by nothing (phase 1 keeps it
simple: one blob per entry id, last push wins remotely, merge happens locally).

## 5. Merge policy

**Newest-wins per entry id**, deterministic:

- Compare `version_ms` (unix millis) per entry; the higher version replaces.
- Ties keep the *local* side — merges are stable and repeatable.
- The result is always sorted by id, so two machines that merge the same pair
  of manifests converge to byte-identical JSON regardless of iteration order.
- The original phase-1 engine had no tombstones. Phase 3 added explicit delete
  markers (`ManifestEntry.deleted`) so deletions participate in newest-wins
  reconciliation rather than being inferred from a missing blob.

## 6. Phase plan

| Phase | Scope | Status |
|---|---|---|
| **1 — this change** | `sync.rs` engine: `VSC1` blob crypto (reusing vault helpers), manifest type + JSON staging persistence, `SyncBackend` trait + `LocalDirBackend`, newest-wins merge, unit tests (round-trip, GCM tamper detection, merge ordering). **No network, no GUI/IPC wiring.** | done |
| 2 — transport & UI | WebDAV and Valkyrie Cloud backends behind the shared trait; settings screen (sync key and backend URL/token); IPC bindings for TUI/GUI. | shipped (WebDAV + HTTPS guard #84; Valkyrie Cloud bearer-token backend + conditional ETag writes; `[cloud-sync]` config persistence; no S3 backend) |
| 3 — user-facing sync | Tombstones/deletes, conflict surfacing with preview→confirm, GUI settings section, TUI status, remote manifest mirror, selective sync and push preview. | shipped (issues #66, #102, #150, #151, #170) |

### Phase-3 delivery (issue #66)

- **Tombstones** (§5): `ManifestEntry.deleted` propagates newest-wins;
  `SyncEngine::push_tombstone` records a deletion under the transaction lock and
  leaves the remote blob in place — other devices apply it by clearing their
  local copy.
- **User-facing orchestration** (`user_sync.rs`): allowlisted export (only
  `hosts`, `settings`, `vault-refs`; host/vault secrets are filtered out at the
  only exit to a backend, proven by tests), per-session sync key borrowed and
  normally never stored (Android has a separate explicit Keystore-persistence
  opt-in for WorkManager), `plan_import` preview (create / unchanged / overwrite / conflict /
  delete / reference-only), `apply_import` that refuses unconfirmed conflicts,
  and tombstone-aware reconcile.
- **GUI** (#66): `sync_status` / `sync_configure` / `sync_preview` /
  `sync_apply` / `sync_push` commands take the session sync key per call; desktop
  commands do not persist it in state, config, or logs. Android's explicit
  **Keep the session key** opt-in stores a protected copy through the Keystore
  layer for headless WorkManager rounds. The Settings screen has an enable toggle,
  backend selection, URL/username or Valkyrie Cloud token fields, and a
  preview→confirm import flow with explicit conflict confirmation.
- **TUI**: `--sync-status` prints the `[cloud-sync]` configuration and the local
  staging manifest (digests only) and exits — no sync key required.

### Post-phase-3 delivery and remaining limits

The original deferred items have since been implemented:

- **Remote manifest mirror (#102):** WebDAV uses ETag-conditional writes and
  bounded re-merge/retry so concurrent devices do not silently overwrite each
  other's manifest entries. The mirror is fetched for cross-device previews.
- **Vault-reference enumeration and selective sync (#151):** vault references
  are enumerated, and selected categories are enforced on push, pull, preview
  and apply. Deselected categories remain remote-only and are not downloaded.
- **Background push (#99):** desktop periodic pushes use the in-process scheduler
  and never perform an unattended pull or apply. Android uses WorkManager with a
  network-connected constraint and a 15-minute OS floor; the worker self-throttles
  to the configured cadence. Android headless rounds require the explicit **Keep
  the session key** opt-in, which uses the Keystore persistence layer. Scheduler
  and boot/JNI behaviour have partial device evidence, but end-to-end sync with
  sync enabled and Keystore recovery remain unqualified; see the [device matrix](../android-device-qualification.md)
  and [#341](https://github.com/mwbreur/ValkyrieSSH/issues/341).
- **Outgoing push preview (#170):** users can preview the exact outgoing plan;
  apply is bound to the preview fingerprint and refuses a changed plan.
- **Encrypted restore history:** successful pushes can create bounded local
  encrypted generations that can be inspected before an explicit restore.

The cloud-sync engine and desktop/TUI workflows are delivered. Android's
WorkManager scheduler is implemented, while end-to-end device qualification of
background rounds and the opt-in Keystore key path remains outstanding.

`LocalDirBackend` remains the offline reference path for regression tests: the
engine pushes into a temporary directory and pulls back through digest
verification. The WebDAV backend exercises the same `SyncBackend` contract
against remote storage.

## 7. Atomic updates & concurrency (#85)

Reliability rules layered on top of the merge policy:

- **Atomic replacement everywhere local state lives.** The manifest and every
  `LocalDirBackend` blob are written to a same-directory temp file with a fixed
  `<name>.tmp` predicate, fsynced, then renamed into place. A crash or disk-full
  at any point leaves the *previous* version intact; readers never see a torn
  intermediate. Files are restricted to 0600 on unix before the rename.
- **Deterministic temp cleanup.** Because the temp name is fixed per target, a
  leftover from a crashed write is always found and removed before the next
  replacement of that target — no garbage accumulates, and cleanup never guesses
  at arbitrary filenames.
- **Serialized transactions.** Each `SyncEngine::push_entry` holds a per-staging-root
  lock (shared by every engine instance in the process) across remote PUT +
  manifest read/merge/write, so two overlapping syncs cannot interleave and drop
  entries or desync the manifest digest from the stored blob. Entry versions are
  stamped strictly increasing per id, so newest-wins stays deterministic even for
  pushes inside the same millisecond. Pulls need no lock: rename atomicity makes
  every manifest read see exactly one complete version.
- **Remote-side note.** WebDAV object replacement is atomic per PUT as far as the
  server guarantees it. Cross-device serialization of the shared manifest mirror
  is no longer outstanding: issue #102 landed a conditional-write protocol (§8).

## 8. Manifest-mirror conflict safety (issue #102)

The reserved `manifest` mirror is a *shared, mutable* object: two devices can read
the same old version, push different entries, and each merge independently — a plain
overwrite then loses the loser's updates (last writer wins). The mirror protocol is
conflict-safe instead:

- **Versioned reads.** `SyncBackend::pull_versioned` returns the stored blob plus an
  opaque version token — a WebDAV `ETag`, or for `LocalDirBackend` the content hash.
  A server that sends no ETag exposes no versioning and degrades to unconditional
  writes rather than pretending to detect races.
- **Conditional writes.** `SyncBackend::push_conditional` stores only while the remote
  is still in the observed state: `If-Match` on WebDAV (412 ⇒ conflict), compare-and-
  rename under the write lock locally, create-only-if-absent (`If-None-Match: *`) when
  nothing was seen. A lost race returns `Ok(false)` — never reported as success.
- **Bounded re-merge.** Every mirror attempt re-reads the remote manifest, decrypts it,
  merges newest-wins into local staging, and writes back with a short backoff between
  attempts; one shared round trip (`sync_with_backend`, and every `push_allowlisted`
  caller including the GUI push button) rides that loop. Regression test:
  `two_writers_race_never_lose_entries` — both devices' entries survive.
- **Fail-closed everywhere.** The read path degrades to `Ok(None)` for *absent,
  undecryptable and malformed* mirrors alike (preview falls back to local staging).
  The write path refuses to overwrite a mirror it cannot decrypt or parse: skipping a
  best-effort mirror degrades freshness; clobbering would silently destroy the other
  device's entries.