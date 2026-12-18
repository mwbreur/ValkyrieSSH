# ValkyrieSSH user guide

ValkyrieSSH is a Rust + Tauri SSH client and server manager with a desktop GUI and a maintained terminal UI (TUI).

## Start here

- [Getting started](Getting-Started.md) — install, import SSH hosts and make your first connection.
- [SSH hosts and connections](SSH-Hosts-and-Connections.md) — OpenSSH config, host keys, keys, bastions and tunnels.
- [Security and credential vault](Security-and-Vault.md) — trust prompts, encrypted local secrets and safe operation.
- [Cloud configuration sync](Cloud-Sync.md) — optional Local/WebDAV sync, encryption, previews and restore history.
- [Android](Android.md) — experimental sideload APK, known limitations and installation.
- [Troubleshooting](Troubleshooting.md) — common connection, platform and packaging problems.

## Project references

- [Main README](../../README.md) — full feature list, downloads and installation.
- [Changelog](../../CHANGELOG.md) — version history and unreleased documentation changes.
- [Engineering documentation index](../README.md) — design notes, signing procedure and implementation status.
- [GitHub Releases](https://github.com/mwbreur/ValkyrieSSH/releases) — only published releases contain downloadable release assets.

## Important status note

The Android app is experimental and distributed by sideloaded APK, not through Google Play. Physical-device validation, durable Android background sync and end-to-end Android Keystore integration remain incomplete. See [Android](Android.md) and [the mobile roadmap](../design/mobile-companion.md).

Cloud sync is opt-in. The vault master password, vault secrets, private keys and session data are not synced. See [Cloud sync](Cloud-Sync.md).

This guide set is maintained in `docs/wiki/` because the repository's GitHub Wiki is enabled but has not yet been initialized. It can be copied into GitHub Wiki pages once that feature is initialized.
