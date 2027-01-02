# ValkyrieSSH documentation

This folder contains maintained project documentation and implementation notes. The README is the user-facing overview; this page is the index for deeper topics.

## User documentation

- [Main README](../README.md) — installation, supported platforms, feature overview, security model, SSH key setup, troubleshooting and TUI usage.
- [Changelog](../CHANGELOG.md) — version-by-version changes. Check the GitHub Releases page separately for what has actually been published.
- [Capability matrix](capability-matrix.md) — per-workstream status map (#295): shipped-and-verified / shipped-but-unverified / planned / not supported, with the artifact each row cites.
- [Contributing](../CONTRIBUTING.md) — development setup, tests, conventions and pull-request checklist.
- [Android release signing](android-signing.md) — release keystore handling, CI signing and safe password rotation. Never put signing secrets in source control or issues.
- [Android device qualification](android-device-qualification.md) — the physical-device checklist that gates claims of durable background sync and Keystore key recovery (#289); separates CI-proven gates from manual matrix rows.
- [Release checklist](release-checklist.md) — repeatable tag/release gate: version coherence, CI evidence, claim separation (#330).
- [Release SBOMs & verifiable build provenance](supply-chain.md) — SHA-256 checksum manifests, CycloneDX SBOM, GitHub build-provenance attestations, and how to verify a download (#371).
- [Updater policy](updater-policy.md) — strict monotonic upgrades, downgrade refusal and release-metadata validation for the in-app updater (#372).
- [SSH interoperability](ssh-interoperability.md) — the automated OpenSSH/Dropbear compatibility matrix and what it proves (#368).
- [Security review](security-review.md) — threat-model review of SSH, vault, sync and update paths with findings and the posture statement (#331); internal review, not a pen test.
- [Workload matrix](workload-matrix.md) — cross-platform stress/recovery qualification scenarios with fixtures and bounded-run rules (#332).

## Design and implementation notes

- [Cloud sync design](design/cloud-sync.md) — data allowlist, encryption, transports, merge rules and preview/apply semantics.
- [Mobile companion roadmap](design/mobile-companion.md) — Android feasibility gates, platform integration and remaining device validation.
- [Sudo autofill design](design/sudo-autofill.md) — security constraints and implementation plan.
- [Enterprise architecture and delivery plan](design/enterprise-architecture.md) — proposed self-hosted control plane, trust boundaries, identity, RBAC, audit, policy, fleet governance and release gates. This is a plan, not an implementation claim.
- [Fleet operations design](design/fleet-operations.md) — health scans, preview-then-confirm snippet operations, schedules and redacted local history (#189 foundations F0–F4).
- [ADR-001: enterprise control-plane decisions](design/enterprise-control-plane-adr.md) — proposed decision record for the optional control plane (#230): API boundary, metadata-only data ownership, identity/device lifecycle, RBAC enforcement points, offline fail-closed defaults, storage evaluation and abuse-case matrix. Awaiting maintainer review; no implementation starts before approval.
- [GUI information architecture](design/gui-information-architecture.md) — IA specification for #240: proposed sections mapped to shipped surfaces, enterprise gating rules, UX requirement checklist and rollout waves. No placeholder screens at any point.
- [Enterprise staged plan](design/enterprise-staged-plan.md) — milestone breakdown E0–E5 of ADR-001 with boundary definitions and acceptance measures (#333); design only, implementation after approval.
- [UX & operations assessment](ux-assessment.md) — task-based friction review of advanced host/terminal/SFTP workflows with priorities (#334).

Design documents are engineering records, not promises that every proposed or partially completed capability is production-ready. Confirm current implementation and open tracking issues before relying on a roadmap item.

## Android support status (2026-12-25)

- **Distribution:** the tag workflow builds a V2-signed `arm64-v8a` release APK named `Valkyriessh.<version>.apk`. It is a sideload build, not a Play Store release.
- **Validation:** CI proves the Android core cross-compile, Kotlin unit tests, and APK dex/version integrity. Physical-device qualification is recorded in [android-device-qualification.md](android-device-qualification.md) (#289, #341): on POCO F9 Ultra (Android 17 / API 37, `v2.9.6`), **Row 10** (Android 17 `ACCESS_LOCAL_NETWORK` prompt) passed, **Rows 1–5** are **PARTIAL** (JNI boot guard, reboot/eviction WorkManager scheduling, and JobScheduler constraints verified with sync off; end-to-end sync rounds with sync enabled remain outstanding), and **Rows 6–9** (Keystore sealing/invalidation) are **NOT RUN**.
- **Cloud sync:** manual preview, push and apply remain available. On Android, sync rounds are scheduled by the OS (WorkManager, network-gated) with a headless one-round worker; scheduler/boot/JNI lifecycle is verified on Android 17 (`v2.9.6`), while full end-to-end background sync rounds with sync enabled remain outstanding (#341). See [#169](https://github.com/mwbreur/ValkyrieSSH/issues/169) and tracking issue [#182](https://github.com/mwbreur/ValkyrieSSH/issues/182).
- **Live Android sessions (v2.9.10):** an Android foreground service and partial wake lock are requested while terminals, SFTP sessions or tunnels are active. It stops when the last session closes or the app is swiped away. Physical-device validation of socket continuity and OEM battery behaviour is pending (qualification matrix row 11).
- **Vault:** the password-based encrypted file vault remains the source of truth/recovery path. The `DeviceVaultLayer` implementation exists, but physical-device Keystore sealing/invalidation proof (matrix rows 6–9) is still outstanding. Do not claim complete hardware-backed or biometric vault protection yet. See [#172](https://github.com/mwbreur/ValkyrieSSH/issues/172) and [the mobile roadmap](design/mobile-companion.md).

## User wiki

The native GitHub Wiki is initialized at [mwbreur/ValkyrieSSH/wiki](https://github.com/mwbreur/ValkyrieSSH/wiki) with a condensed user-facing guide set. The complete, version-controlled page set lives in [`docs/wiki/`](wiki/Home.md) and receives normal code review:

- [Home](wiki/Home.md)
- [Getting started](wiki/Getting-Started.md)
- [SSH hosts and connections](wiki/SSH-Hosts-and-Connections.md)
- [Fleet health scans](wiki/Fleet-Health.md)
- [Security and credential vault](wiki/Security-and-Vault.md)
- [Cloud configuration sync](wiki/Cloud-Sync.md)
- [Android app](wiki/Android.md)
- [Troubleshooting](wiki/Troubleshooting.md)
- [Enterprise roadmap](wiki/Enterprise-Roadmap.md) — planned Community/Personal and optional Enterprise modes, proposed capabilities and delivery order.

The two sets are not one-to-one: the native wiki carries a shorter tour (Home, Getting Started, Features & Workflows, Security & Vault, Troubleshooting), while `docs/wiki/` keeps the full per-topic pages including Android and cloud sync. Update both when user-visible features change.

## Documentation maintenance checklist

When a user-visible feature changes:

1. Update the relevant README feature or platform section.
2. Add a concise entry under the appropriate version in the changelog; keep `Unreleased` for changes not yet included in a release.
3. Update the relevant guide/design note when implementation details or limitations change.
4. Check release assets and tags independently — a source tag or changelog entry does not prove that a GitHub Release was published.
5. Keep claims about security, mobile support, background work and platform packaging aligned with verified tests and open issues.
