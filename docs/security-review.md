# Security review — SSH, vault, sync and update paths (#331)

Threat-model-driven internal review of the security-sensitive paths before any enterprise
scope expands. Basis: `main` at `ca3d03d` (2026-12-25). This is a **code-and-design review,
not a penetration test**; nothing here claims external adversarial validation.

## Trust boundaries

| Boundary | Where enforced | Notes |
|---|---|---|
| Network ↔ core SSH client | `core/src/ssh/session.rs`, `client.rs` (russh) | Host keys pinned via known_hosts; changed keys surface a prompt, not a silent accept |
| Passphrase ↔ vault key | `config/vault.rs` | Argon2id KDF per vault; key never persisted plaintext outside the process memory map |
| Secrets ↔ logs/exports | `diagnostics/mod.rs`, `ssh/fleet_ops.rs`, `config/app_config.rs` redaction (#294 support bundle) | Bundle generation redacts credentials/host data by construction |
| Frontend ↔ core (Tauri IPC) | `gui/src/lib.rs` plugin allowlist + capability gating; e2e suite in CI | UI-only hiding is never the enforcement point; commands are gated in the core |
| Update feed ↔ installed app | `tauri_plugin_updater` (`gui/src/lib.rs`) | Signature verification against the embedded updater public key; see finding F4 |

## Area verdicts

1. **Host keys / known hosts** — `ssh/known_hosts.rs`, `ssh/host_key.rs`: changed-key handling
   prompts rather than auto-accept; TOFU on first connect is documented in
   [wiki/Security-and-Vault.md](wiki/Security-and-Vault.md). Verdict: sound for a local-first tool.
2. **Auth / key parsing / agent forwarding** — `ssh/identity.rs`, `key_setup.rs`: FIDO keys are
   refused (matrix line 61); no agent-forwarding surface is exposed in the GUI flows reviewed.
   Verdict: minimal attack surface, acceptable.
3. **Vault** — AES-256-GCM blob (`magic ‖ salt ‖ nonce ‖ ciphertext`), Argon2id
   m=19 MiB, t=3, p=1 → 32-byte key (`vault.rs` L49–52, L366–432). Verdict: sound format;
   parameter headroom noted as F1. Backup/restore and migration paths are covered by vault
   tests; device-layer (Android Keystore) sealing remains **unverified on hardware** (qualification rows 6–9).
4. **Cloud sync** — [design/cloud-sync.md](design/cloud-sync.md): secrets stay local (vault is not
   synced); manifest/blob integrity checks and conflict revisions shipped (#292 wave, `sync_history.rs`).
   Verdict: exclusion boundary holds in code; server-side trust is out of local-first scope.
5. **Editor/temp files & path boundaries** — external editor flow uses scoped temp files; the
   path-boundary risk class is covered by the diagnostics/e2e hygiene guard. Verdict: low residual risk.
6. **Updates** — see F4 below.
7. **Logging/diagnostics** — redaction shipped (#294); support bundles are the export path reviewed.
8. **IPC/CSP/plugins** — allowlisted plugins, capability checks in core; e2e covers permission
   denial paths (Android #288 wave included). Verdict: boundary enforced server-side (core), not UI-only.

## Findings

| ID | Finding | Impact | Status / remediation |
|---|---|---|---|
| F1 | Argon2id parameters (19 MiB, t=3) sit below current OWASP guidance for offline attacks on leaked blobs | Brute-force cost lower than recommended on fast GPUs | Accepted-for-local threat model; raise `m_cost` behind a format migration if vault-at-rest exposure becomes a stated concern. No regression test needed until changed |
| F2 | Resume continued by file size alone could splice mismatched content | Integrity loss on replaced remotes | **Fixed** in PR #338 (#325): prefix fingerprint guard, fails closed; regression tests added |
| F3 | Concurrent ledger writers could drop each other's entries | Lost resume records across sessions | **Fixed** in PR #338 (#326): process-wide serialize around read-modify-write; concurrency test added |
| F4 | Updater downgrade/replay depends on the updater feed's version semantics; the app verifies signatures but cannot alone prove feed freshness | Stale/malicious feed metadata could re-propose old versions | Limitation documented; signed-release artifacts + changelog coherence checked per [release-checklist.md](release-checklist.md). No code change taken |
| F5 | Android Keystore sealing path unexercised on hardware | Hardware-backed key claims unsupported | Rows 6–9 remain NOT RUN in [android-device-qualification.md](android-device-qualification.md); no stronger claim made anywhere |

## Regression coverage added by this wave

- `fingerprint_ok` / prefix-digest tests and the three sftp resume-integrity unit tests (PR #338).
- Zero-byte and directory classify tests (#327/#328) — empty files verify, directories do not.
- Existing e2e: `passphrase.spec.ts`, `keysetup.spec.ts`, permission-denial specs (CI).

## Posture statement

ValkyrieSSH's security posture is **local-first containment**: secrets encrypted at rest with a
per-vault KDF, redacted exports, pinned host keys, allowlisted IPC. Known limitations are listed
above (F1, F4, F5) and no claim beyond them is made in README, matrix or release notes. A formal
penetration test has **not** been performed; the device-level proofs outstanding are tracked in
[#329](https://github.com/mwbreur/ValkyrieSSH/issues/329).
