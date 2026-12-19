# ValkyrieSSH documentation

This folder contains maintained project documentation and implementation notes. The README is the user-facing overview; this page is the index for deeper topics.

## User documentation

- [Main README](../README.md) — installation, supported platforms, feature overview, security model, SSH key setup, troubleshooting and TUI usage.
- [Changelog](../CHANGELOG.md) — version-by-version changes. Check the GitHub Releases page separately for what has actually been published.
- [Contributing](../CONTRIBUTING.md) — development setup, tests, conventions and pull-request checklist.
- [Android release signing](android-signing.md) — release keystore handling, CI signing and safe password rotation. Never put signing secrets in source control or issues.

## Design and implementation notes

- [Cloud sync design](design/cloud-sync.md) — data allowlist, encryption, transports, merge rules and preview/apply semantics.
- [Mobile companion roadmap](design/mobile-companion.md) — Android feasibility gates, platform integration and remaining device validation.
- [Sudo autofill design](design/sudo-autofill.md) — security constraints and implementation plan.
- [Enterprise architecture and delivery plan](design/enterprise-architecture.md) — proposed self-hosted control plane, trust boundaries, identity, RBAC, audit, policy, fleet governance and release gates. This is a plan, not an implementation claim.

Design documents are engineering records, not promises that every proposed or partially completed capability is production-ready. Confirm current implementation and open tracking issues before relying on a roadmap item.

## Android support status (2026-12-19)

- **Distribution:** the tag workflow builds a V2-signed `arm64-v8a` release APK named `Valkyriessh(<version>).apk`. It is a sideload build, not a Play Store release.
- **Validation:** CI proves the Android core cross-compile and builds the APK. Physical-device acceptance remains tracked under [#96](https://github.com/mwbreur/ValkyrieSSH/issues/96).
- **Cloud sync:** manual preview, push and apply remain available. On Android, sync rounds are now scheduled by the OS (WorkManager, network-gated) with a headless one-round worker, so background sync survives app kill and reboot once this ships in a release; physical-device proof is outstanding. See [#169](https://github.com/mwbreur/ValkyrieSSH/issues/169) and tracking issue [#182](https://github.com/mwbreur/ValkyrieSSH/issues/182).
- **Vault:** the password-based encrypted file vault remains the source of truth/recovery path. The `DeviceVaultLayer` implementation exists, but app-shell JNI initialization, Keystore invalidation propagation and physical-device proof are still outstanding. Do not claim complete hardware-backed or biometric vault protection yet. See [#172](https://github.com/mwbreur/ValkyrieSSH/issues/172) and [the mobile roadmap](design/mobile-companion.md).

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
