# Updater Freshness, Ordering & Downgrade Policy (#372)

This document defines ValkyrieSSH's update ordering, freshness, and rollback policy across the TUI self-updater (`crates/valkyriessh-core/src/update.rs`), the Desktop GUI updater (`tauri-plugin-updater`), and platform package managers.

## Threat Model & Trust Boundaries

| Channel | Transport & Integrity | Ordering / Freshness Enforcement |
|---|---|---|
| **Desktop GUI** (`tauri-plugin-updater`) | HTTPS (`releases/latest/download/latest.json`) + mandatory Ed25519 signature verification against the embedded public key in `crates/valkyriessh-gui/tauri.conf.json` (#398) | `install_update` enforces strict monotonic upgrade (`candidate > current`) before download; tampered or unsigned bundles are rejected by `tauri-plugin-updater`. Manual installer download from Releases + `SHA256SUMS` verification remains available as fallback/rollback |
| **TUI self-updater** (`core/src/update.rs`) | HTTPS (GitHub Releases) + SHA-256 verified against `SHA256SUMS` / `SHA256SUMS-macos` | `validate_release_metadata` enforces strict monotonic upgrade (`candidate > max(current, high_water_mark)`), rejects drafts/prereleases on stable channel, validates RFC-3339 `published_at` with 24h clock-skew bound, and `perform_update` refuses any non-upgrade before making a network call |
| **Android APK** | GitHub Releases + Android V2 APK signing certificate | Android OS enforces monotonic `versionCode` and matching signing certificate on sideload upgrades |
| **Package managers** (WinGet, Cargo, Nix) | Package-manager manifest SHA-256 / lockfile verification | Managed by the user's package manager |

## Ordering & No-Downgrade Rule

- **In-app updaters NEVER perform automatic downgrades or same-version replays.** Both the TUI self-updater (`core/src/update.rs`) and the Desktop GUI updater (`gui/src/commands/update.rs`) enforce this rule before downloading any update artifact.
- A candidate version is accepted only when `semver(candidate) > semver(current)` (and `> high_water_mark` when tracked).
- **Explicit manual rollback:** If a user intentionally needs to roll back to an older release, they must download the specific release asset manually from https://github.com/mwbreur/ValkyrieSSH/releases, verify its `SHA256SUMS` entry (and `gh attestation verify` where available), and install it explicitly.

## Clock Skew & Offline Behavior

- **Offline / unreachable:** Update checks return a typed error (never silently falling back to unsigned or cached stale metadata) and never disrupt startup.
- **Clock skew:** `published_at` timestamps up to **24 hours** ahead of the local system clock are tolerated to handle minor client clock drift; timestamps further in the future are rejected as `FutureTimestamp`. Malformed timestamps are rejected as `MalformedTimestamp`.
- **Stale metadata:** When a policy configures `max_age_days`, metadata older than that window is rejected as `StaleMetadata`.

## Residual Limitations (Honest Boundary)

- GitHub's `/releases/latest` JSON API is authenticated by TLS, not by a separate TUF timestamp/snapshot key. ValkyrieSSH intentionally avoids inventing a bespoke cryptographic metadata protocol; instead, it combines mandatory artifact checksum/signature verification, strict monotonic semver enforcement, and GitHub SLSA provenance attestations ([supply-chain.md](supply-chain.md)).
