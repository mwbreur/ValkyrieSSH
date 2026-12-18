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

Design documents are engineering records, not promises that every proposed or partially completed capability is production-ready. Confirm current implementation and open tracking issues before relying on a roadmap item.

## Android support status (2026-12-18)

- **Distribution:** the tag workflow builds a V2-signed `arm64-v8a` release APK named `Valkyriessh(<version>).apk`. It is a sideload build, not a Play Store release.
- **Validation:** CI proves the Android core cross-compile and builds the APK. Physical-device acceptance remains tracked under [#96](https://github.com/mwbreur/ValkyrieSSH/issues/96).
- **Cloud sync:** manual preview, push and apply remain available. The periodic background-sync loop is an in-process task and is not a durable Android schedule; Android may suspend or kill it. See [#169](https://github.com/mwbreur/ValkyrieSSH/issues/169).
- **Vault:** the password-based encrypted file vault remains the source of truth/recovery path. The `DeviceVaultLayer` implementation exists, but app-shell JNI initialization, Keystore invalidation propagation and physical-device proof are still outstanding. Do not claim complete hardware-backed or biometric vault protection yet. See [#172](https://github.com/mwbreur/ValkyrieSSH/issues/172) and [the mobile roadmap](design/mobile-companion.md).

## User wiki (wiki-ready pages)

The repository's GitHub Wiki feature is enabled, but the native wiki repository has not yet been initialized (GitHub returns 404 for `mwbreur/ValkyrieSSH.wiki`). To avoid leaving users without guides, a complete, version-controlled wiki page set is maintained in [`docs/wiki/`](wiki/Home.md):

- [Home](wiki/Home.md)
- [Getting started](wiki/Getting-Started.md)
- [SSH hosts and connections](wiki/SSH-Hosts-and-Connections.md)
- [Security and credential vault](wiki/Security-and-Vault.md)
- [Cloud configuration sync](wiki/Cloud-Sync.md)
- [Android app](wiki/Android.md)
- [Troubleshooting](wiki/Troubleshooting.md)

These pages are ready to seed the native GitHub Wiki when it is initialized. They are kept in the main repository in the meantime, so they receive normal code review and version history. The available GitHub integration can update repository files but cannot create the first native Wiki page; therefore no claim is made that the separate GitHub Wiki has already been published.

## Documentation maintenance checklist

When a user-visible feature changes:

1. Update the relevant README feature or platform section.
2. Add a concise entry under the appropriate version in the changelog; keep `Unreleased` for changes not yet included in a release.
3. Update the relevant guide/design note when implementation details or limitations change.
4. Check release assets and tags independently — a source tag or changelog entry does not prove that a GitHub Release was published.
5. Keep claims about security, mobile support, background work and platform packaging aligned with verified tests and open issues.
