# Capability matrix (#295)

Status map for the post-audit workstreams, verified against `main` at `de9393c` (2027-01-02).
This is the index deliverable of [#295](https://github.com/mwbreur/ValkyrieSSH/issues/295): one place
that separates **shipped and verified**, **shipped but unverified**, **planned** and **not supported**.
Every row cites a concrete artifact (source file, PR number, or doc). Enterprise rows follow the
explicit rule in [wiki/Enterprise-Roadmap.md](wiki/Enterprise-Roadmap.md): *planned, not currently available*.

**Verification basis:** CI runs `cargo test` and the Playwright e2e suite per PR
(`.github/workflows/ci.yml`), plus Android cross-compile + dex gates (`android.yml`). PRs #316/#317/#318/#319
were closed after being squash-merged into main, so their content is on `main` but the PR pages show *closed*, not merged.

## Status legend

| Status | Meaning |
|---|---|
| shipped-and-verified | Code/doc on `main`, covered by tests or CI gates that ran green |
| shipped-but-unverified | Code/doc on `main`, but the proof (e.g. physical device) has not been recorded |
| planned | Roadmap entry / design doc only; no implementation may be claimed |
| not supported | No implementation and no committed roadmap plan |

## Identity and access

| Capability | Status | Artifact |
|---|---|---|
| SSH key auth, key setup flow, host-key prompts | shipped-and-verified | `crates/valkyriessh-core/src/ssh/identity.rs`, `ssh/session.rs`; e2e `keysetup.spec.ts`, `password.spec.ts` (CI) |
| Encrypted credential vault + passphrase lifecycle | shipped-and-verified | `core/src/config/vault.rs`, `core/src/secrets.rs`; e2e `passphrase.spec.ts`; [wiki/Security-and-Vault.md](wiki/Security-and-Vault.md) |
| Monotonic confirmation guards for destructive ops (sync cannot relax local confirmations) | shipped-and-verified | `core/src/user_sync.rs` (fix #260, CHANGELOG 2.9.1); `ui/src/lib/stores/confirmations.ts` |
| OIDC/SSO, MFA/passkeys, SCIM account lifecycle | planned | [wiki/Enterprise-Roadmap.md](wiki/Enterprise-Roadmap.md) P1 #231; ADR-001 identity section ([design/enterprise-control-plane-adr.md](design/enterprise-control-plane-adr.md)) |
| RBAC, team/project/host permissions, approval separation | planned | Enterprise-Roadmap P1/P2 #232/#233; ADR-001 default-deny enforcement points. Local analog only: preview-then-confirm snippet ops (`design/fleet-operations.md`) |

## Governance

| Capability | Status | Artifact |
|---|---|---|
| Local fleet operation history (redacted) | shipped-and-verified | `core/src/fleet_history.rs`; [design/fleet-operations.md](design/fleet-operations.md) (#189 F0–F4); fix #237 lineage per Enterprise-Roadmap P0 |
| Tamper-evident central audit trail | planned | Enterprise-Roadmap P2 #233; ADR-001. Local history is explicitly *not* an org audit ledger (wiki disclaimer) |
| Session governance / device inventory / revocation | planned | Enterprise-Roadmap #231/#233; ADR-001 OIDC/device/rotation lifecycle |
| SIEM/webhook export, signed policy bundles, offline fail-closed defaults | planned | Enterprise-Roadmap P2 #234; ADR-001 abuse-case matrix. No implementation on `main` |

## Operations

| Capability | Status | Artifact |
|---|---|---|
| Fleet health scan matrix (GUI screen F2) | shipped-and-verified | `ui/src/lib/screens/FleetMatrix.svelte`, `stores/fleet.ts`; e2e `fleet-health.spec.ts` (CI); PR #226 merged |
| Group-level drill-down chips + filter (#296 slice) | shipped-and-verified | commit `49c19a3` on main (PR #317, closed-after-squash); `FleetMatrix.svelte` |
| Maintenance/suppression mode (#304 slice 1) | shipped-and-verified | `gui/src/dto.rs` `maintenance` flag; e2e `maintenance.spec.ts` (CI) |
| Host groups + favourites dashboard organisation (#307) | shipped-and-verified | `ui/src/lib/stores/dashboardView.ts` (`groupByGroup`, `favouritesOnly`) + `dashboardView.test.ts`; issue #307 closed |
| Backup/restore of local state via vault + cloud-sync snapshots | shipped-and-verified | `core/src/sync.rs`, `sync_history.rs`; [design/cloud-sync.md](design/cloud-sync.md); CHANGELOG 2.9.3 escape hatches; server-side DB backup/restore is planned (#236) |
| Metrics, alert thresholds, history modal | shipped-and-verified | `stores/metrics.ts`, `metricAlerts.ts` (+ persistence tests), `MetricHistoryModal.svelte`; surfacing fixes #262 (CHANGELOG 2.9.2) |
| Update check / upgrade path | shipped-and-verified | `core/src/update.rs`; `stores/update.test.ts`; tray update flow |
| Fleet rollout / staged multi-host execution | planned | Enterprise-Roadmap P3 #235; local snippet runner is single-fleet scope only |
| Server deployment guide, rollback procedure | not supported | No artifact on `main`; #236 cross-cutting if enterprise mode is approved |

## Security

| Capability | Status | Artifact |
|---|---|---|
| Threat model / trust boundaries documented | shipped-and-verified | [wiki/Security-and-Vault.md](wiki/Security-and-Vault.md); [design/enterprise-architecture.md](design/enterprise-architecture.md) (plan-level boundaries, #230 P0) |
| Secret lifecycle: encrypted vault, sealed restore generations | shipped-and-verified | `core/src/secrets.rs`, `config/vault.rs`; CHANGELOG 2.9.3 (sealed restore generations untouched by sync resets) |
| SSH CA / short-lived credentials, external secret providers | planned | Enterprise-Roadmap P2 #234 only; nothing on `main` (`ssh/identity.rs` covers ordinary key loading, FIDO keys refused) |
| Central policy enforcement | planned | ADR-001 signed-policy section; local confirmations store is the only shipped analog |

## Release quality

| Capability | Status | Artifact |
|---|---|---|
| Single authoritative version source (Cargo/Tauri/packaged) | shipped-and-verified | PR #297 merged; `crates/valkyriessh-gui/tauri.conf.json` = 2.9.12 matches workspace (#290), checked by `scripts/check-release-coherence.sh` (#340, #404) |
| CI gates: cargo test, Playwright e2e, Android cross-compile + dex verify | shipped-and-verified | `.github/workflows/ci.yml`, `android.yml`; PR #300 Kotlin unit tests (CI) |
| Durable SFTP transfer history panel (#293 slice) | shipped-and-verified | `ui/src/lib/transferHistory.ts`; PR #316 closed-after-squash; e2e `sftp.spec.ts` |
| SHA-256 checksum tier + integrity verdicts (#293) | shipped-and-verified | commit `9606f0b` = main tip (PR #319); PR #303 merged for core verdicts |
| Live throughput readout on transfer strip | shipped-and-verified | commit `78c3b9e` (PR #318); `stores/sftp.ts`, `throughput.test.ts` |
| Resumable transfers across restarts | shipped-and-verified | `ssh/sftp.rs` guarded resume + persistent ledger, hardened in PR #338 (#325/#326), #339 (local-partial download fingerprint + remote-partial upload verification), and #342 (cross-process `File::try_lock` with multi-process contention test) |
| Android WorkManager background sync (code side) | shipped-but-unverified | `gui/src/headless.rs`, `android_init.rs`; Kotlin `sync/BackgroundSync.kt`, `SyncWorker.kt`; POCO F9 Ultra run recorded in [android-device-qualification.md](android-device-qualification.md) (#341: rows 1–5 **PARTIAL** — scheduler/JNI/reboot verified with sync off; end-to-end sync rounds outstanding) |
| Keystore-persisted sync key (`DeviceVaultLayer`) | shipped-but-unverified | JNI bridge in `android_init.rs`; physical-device proof outstanding (qualification rows 6–9 NOT RUN) |
| Android local-network permission lifecycle | shipped-and-verified (Android 17 device + unit tests) | `PermissionPolicy` unit tests in CI + POCO F9 Ultra Android 17 physical-device Row 10 **PASS** in [android-device-qualification.md](android-device-qualification.md) |
| Android physical-device qualification checklist | shipped (doc) — evidence pending | [android-device-qualification.md](android-device-qualification.md); physical-device execution and evidence tracked in #329 |
| macOS artifact completeness (.dmg assets) | shipped-but-unverified | CHANGELOG 2.9.5: macOS leg attaches `.dmg` when it completes but is not a gating check since #192 (CI 2.9.1 entry) |
| Release SBOM (CycloneDX 1.5) & SLSA build provenance | shipped-and-verified | `scripts/generate-sbom.py` (CI validated), `.github/workflows/release.yml` (`actions/attest-build-provenance`), [supply-chain.md](supply-chain.md) (#371) |
| Reproducible binary builds | not supported | Not claimed; builds use pinned lockfiles and signed GitHub provenance attestations instead |

## Documentation

| Capability | Status | Artifact |
|---|---|---|
| README/wiki/changelog alignment process | shipped-and-verified | [docs/README.md](README.md) maintenance checklist; `CHANGELOG.md` Keep-a-Changelog format; `docs/wiki/` full page set |
| Shipped vs planned distinction in user docs | shipped-and-verified | [wiki/Enterprise-Roadmap.md](wiki/Enterprise-Roadmap.md) explicit "planned, not currently available" banner + today-exists section |
| Capability matrix (this document) | shipped — new with this PR (#295 deliverable) | `docs/capability-matrix.md` |

## Prioritised next-release milestones

1. **M1 — Run the Android qualification matrix on real hardware** (gate for claims). Execute the manual rows in [android-device-qualification.md](android-device-qualification.md) and record device/version/commit/result per release candidate. Until then, no release may claim durable background sync or Keystore recovery (#329).
2. **M2 — Resumable SFTP correctness (done):** the content-identity guard and serialized ledger persistence shipped in PR #338 (main `93cd924`) with regression tests for identity refusal, concurrent writers and restart reloads.
3. **M3 — Remaining #296 slices** under the umbrella issue: dashboard/terminal workflow items beyond the shipped drill-down (`49c19a3`) and split-pane layouts (`stores/workspaceLayout.ts` + test).
4. **M4 — Android permission verification**: retain the distinction between unit-tested policy logic and actual OS enforcement; close validation only with M1 device evidence (#329).
5. **M5 — ADR-001 maintainer review decision** (#230): approve or reject the control-plane proposal before any enterprise implementation starts; if approved, sequence per Enterprise-Roadmap P1→P3 (#231–#236).
6. **Release hygiene**: restore a macOS evidence leg for artifact completeness (currently non-gating since #192); keep the version-alignment gate from PR #297 in place; verify published release assets independently from tags.

## Additional release-quality follow-up

- **Transfer integrity semantics (#327/#328, done):** local history stays distinct from remote-equality proof; directories classify Unavailable and zero-byte files verify (PR #338).
- **Resume ledger concurrency (#326, done):** process-wide serialization plus unique temp renames; concurrent writers keep their own keys (PR #338 test).
- **Broader security and reliability qualification (#331/#332):** recorded in [security-review.md](security-review.md) and [workload-matrix.md](workload-matrix.md); stress runs pending under the bounded rules defined there.
- **Enterprise control plane (#333):** staged as milestones E0–E5 in [design/enterprise-staged-plan.md](design/enterprise-staged-plan.md); no enterprise capability is presented as shipped until implemented and tested.
- **UX consolidation:** task-based host, terminal and SFTP workflow improvements are tracked in #334.

## Explicit non-goals

- **No enterprise implementation claims.** OIDC/SSO, RBAC, central audit, SIEM export and SSH CA remain roadmap-only (#230–#236) until ADR-001 is reviewed; the wiki's shipped-vs-planned banner is binding.
- **Local analogs are not enterprise substitutes** (per Enterprise-Roadmap): WebDAV sync ≠ control plane, local vault ≠ team credential governance, local history ≠ audit ledger.
- **No hardware-backed or biometric vault claims** before the qualification matrix passes (#172).
- **No Play Store distribution claim** — the APK is a sideload build (docs/README.md Android status).
- **Do not reopen closed enterprise issues #229–#240 as new scopes**; their delivered state is verified in this matrix. Individual work stays in focused issues (#288, #289, #293, #296), with #295 as the coordination index only.
- **No placeholder screens or speculative UI rows**: every row above cites an artifact that exists on `main` today.