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

## Wiki

GitHub Wiki is enabled for this repository, but the wiki currently has no initialized pages (the wiki repository and its Home page are not present). Until a first wiki page is created, use this documentation index and the linked files as the maintained documentation entry point. When the wiki is initialized, its landing page should link here rather than duplicate the implementation details.

## Documentation maintenance checklist

When a user-visible feature changes:

1. Update the relevant README feature or platform section.
2. Add a concise entry under the appropriate version in the changelog; keep `Unreleased` for changes not yet included in a release.
3. Update the relevant guide/design note when implementation details or limitations change.
4. Check release assets and tags independently — a source tag or changelog entry does not prove that a GitHub Release was published.
5. Keep claims about security, mobile support, background work and platform packaging aligned with verified tests and open issues.
