# Security review — SSH, vault, sync and update paths (#331)

Threat-model-driven internal review of the security-sensitive paths before any enterprise
scope expands. Basis: `main` at `de9393c` (2027-01-02; re-reviewed security-sensitive changes
since `e66fee0`). This is a **code-and-design review, not a penetration test**; nothing here
claims external adversarial validation.

## Trust boundaries

| Boundary | Where enforced | Notes |
|---|---|---|
| Network ↔ core SSH client | `core/src/ssh/session.rs`, `client.rs` (russh) | Host keys pinned via known_hosts; changed keys surface a prompt, not a silent accept |
| Passphrase ↔ vault key | `config/vault.rs` | Argon2id KDF per vault; key never persisted plaintext outside the process memory map |
| Secrets ↔ logs/exports | `diagnostics/mod.rs`, `ssh/fleet_ops.rs`, `config/app_config.rs` redaction (#294 support bundle) | Bundle generation redacts credentials/host data by construction |
| Frontend ↔ core (Tauri IPC) | `gui/src/lib.rs` plugin allowlist + capability gating; e2e suite in CI | UI-only hiding is never the enforcement point; commands are gated in the core |
| Update feed ↔ installed app | Signed Desktop GUI updater (`tauri-plugin-updater`, Ed25519 pubkey + `latest.json`, #398) + TUI self-updater (`core/src/update.rs`) | Both channels enforce strict monotonic upgrades (`candidate > current`) and cryptographic verification (Ed25519 `.sig` on GUI, `SHA256SUMS` on TUI). Manual download remains fallback. See finding F4 |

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
   path-boundary risk class is covered by the diagnostics/e2e hygiene guard. Post-`e66fee0`
   hardening (`d34cad4`): updater temp files (`#350`) and transfer-history journal/ledger writes
   (`#360`, `#362`) now use exclusive `create_new(true)` creation; WebDAV precondition probes
   use unique random object IDs (`#352`); Windows SFTP downloads use kernel-level handle-relative
   `NtCreateFile` (`RootDirectory` + `FILE_OPEN_REPARSE_POINT`) traversal (`#354`); `zbus` and
   `zvariant` were updated to `5.19.2` / `5.15.2` (`#359`). Verdict: low residual risk.
6. **Updates** — see F4 below.
7. **Logging/diagnostics** — redaction shipped (#294); support bundles are the export path reviewed.
8. **IPC/CSP/plugins & internal Ops Agent** — allowlisted plugins, capability checks in core;
   e2e covers permission denial paths (Android #288 wave included). The clean-room internal
   Ops Agent (`core/src/ai/agent.rs`, `v2.9.9`) redacts and byte-caps all read-only tool outputs,
   gates all mutating/SSH actions (`update_setting`, `set_host_maintenance`, `run_ssh_command`)
   behind explicit user approval, and hard-blocks `read_only` hosts. Android's active-session
   keep-alive service uses `specialUse` with defensive `onTimeout(...)` cleanup (`#365`).
   Verdict: boundary enforced server-side (core), not UI-only.

## Findings

| ID | Finding | Impact | Status / remediation |
|---|---|---|---|
| F1 | Argon2id parameters (`m=19 MiB, t=3, p=1`) meet/exceed current OWASP Password Storage Cheat Sheet minimums (`19 MiB, t=2, p=1` or `12 MiB, t=3, p=1`), though OWASP password-storage defaults are a baseline rather than a complete offline-vault KDF policy | Acceptable baseline for interactive mobile/desktop unlock; raising memory cost further for offline-leak headroom requires benchmarking low-end Android devices and a versioned vault migration | Accurate baseline recorded (#343); benchmark low-end Android + desktop hardware and define a versioned KDF migration before raising `m_cost` |
| F2 | Resume continued by file size alone (or fingerprinting only one side) could splice mismatched content | Integrity loss on replaced remotes or modified partials | **Fixed** in PR #338 (#325) + #339: downloads fingerprint actual local partial bytes; uploads verify both local source and retained remote partial prefixes; fails closed on mismatch/unreadable/oversized |
| F3 | Concurrent ledger writers could drop each other's entries within or across processes | Lost resume records across sessions or concurrent GUI/TUI instances | **Fixed** in PR #338 (#326) + #342: in-process `Mutex` + OS-level inter-process `File::try_lock` with bounded wait and real multi-process contention test |
| F4 | Updater downgrade/replay depends on the updater feed's version semantics; artifact integrity must be verified cryptographically on both TUI and GUI channels | Stale/malicious feed metadata could re-propose old versions | **Mitigated (#372, #398):** strict monotonic upgrade floor (`candidate > max(current, high_water_mark)`), draft/prerelease rejection on stable channel, `published_at` RFC-3339 sanity + 24h clock-skew guard, pre-network downgrade refusal in TUI `perform_update`, and Ed25519-signed Desktop GUI updater (`tauri-plugin-updater` + `latest.json` + monotonic guard in `install_update`); explicit manual rollback documented in [updater-policy.md](updater-policy.md). Residual limitation: GitHub Releases JSON is TLS-authenticated, not TUF-timestamp-signed |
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
