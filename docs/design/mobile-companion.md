# Mobile companion & cloud sync — roadmap (issue #67)

Upstream request from timhartmann7/omnyssh #116: Android/iOS apps, cross-device
sync, and (bonus) self-hosted sync storage. This issue is an umbrella; this
document splits it into a **finished track** and a **tracked remainder**, so the
vision becomes workable without committing to app stores yet.

## 1. What already exists (do not rebuild)

- **Cloud sync engine, phases 1–3 shipped** (`docs/design/cloud-sync.md`, issue
  #66 — closed): `sync.rs` / `user_sync.rs` in `valkyriessh-core`, `VSC1`
  AES-256-GCM envelopes reusing the vault crypto helpers, manifest with plaintext
  digests, tombstones, newest-wins merge, WebDAV backend behind the `SyncBackend`
  trait, HTTPS-only remote guard (#84), atomic concurrency-safe updates (#90),
  preview→confirm import UI in GUI and TUI status (#91). Self-hosted storage is
  already the design: any WebDAV endpoint (Nextcloud, own server) *is* the "own
  cloud controller".
- **Portable core**: SSH via `russh 0.65` with the `ring` backend, TLS via
  `rustls`, KDF/GCM via `argon2`/`ring` — all pure Rust with no cmake/NASM
  dependency (deliberate, see core Cargo.toml). This stack compiles for Android
  and iOS targets in principle; that is exactly what the Phase-A spike must prove.
- **GUI**: Tauri 2 (`tauri` 2.12.7 in the lockfile) + Svelte + tauri-specta DTOs.

## 2. Scope ladder (what "mobile app" means, cheapest first)

| Step | Capability | Data source | New risk |
|---|---|---|---|
| v0 — host browser | read-only list of synced hosts on a phone | existing `hosts` sync blob via WebDAV + sync passphrase | none new; blobs are already secret-free by allowlist |
| v1 — connect | interactive SSH sessions from the device | core `russh` compiled for mobile targets; device keys in platform secure storage (Keychain / Keystore) | session handling on mobile OS lifecycle, key import UX |
| v2 — convenience | background reachability checks, reconnect, notifications | sync blobs + metrics allowlist | battery/OS backgrounding limits |

v0 ships with no app-store dependency at all if it is built as a Tauri-2-mobile
sideload build or even reused from the existing GUI on Android via Termux-era
tooling — Phase A decides.

## 3. Phase A — framework decision spike (gate for everything below)

Options, in repo-fit order:

| Option | Pros | Cons / unknowns |
|---|---|---|
| **A1. Tauri 2 mobile** (recommended to try first, Android-first) | GUI Svelte + specta DTOs port directly; one Rust core for SSH+sync+vault; workspace stays single-language | mobile build chain (Android SDK/NDK, later Xcode); app distribution requirements; Tauri mobile targets still require per-platform setup |
| A2. Native shells (Kotlin/Swift) over `valkyriessh-core` via FFI/UniFFI | native lifecycle handling, smaller binaries | second UI codebase; FFI surface to design and keep in sync; loses Svelte reuse |
| A3. Companion web app served by the desktop app | zero store friction | couples phone to a running desktop; not "mobile apps" as asked |

**Spike scope (tracked sub-issue):** prove `valkyriessh-core` builds for
`aarch64-linux-android`, list hosts from a decrypted sync blob, open one session
with a keystore-held key. Outcome decides A1 vs A2; if both fail on iOS build
constraints, the umbrella stays parked with v0-only documented — no half-built
app ships.

### 3.1 Prior art: Voltius (VoltiusApp/voltius) — studied 2026-12-16

[Voltius](https://github.com/VoltiusApp/voltius) is an AGPL-3.0 Rust/Tauri-2 SSH/SFTP/RDP/VNC
client (Termius alternative, ~900 stars) that **already ships a working Android app** — the same
framework option A1 we are gating on. It is not code we can take (license differs, architecture
differs), but its published Android findings de-risk our spike directly:

- **Same core stack compiles for Android**: they run `russh 0.66` with the `ring` backend under
  Tauri 2 on `aarch64-linux-android` — independent confirmation that our russh/ring/rustls/argon2
  choice is mobile-viable (our own spike proved it too, PR against #96).
- **Keystore pattern to copy (Phase C)**: hardware-backed Android Keystore via AndroidX
  `EncryptedSharedPreferences` (`MasterKey`), exposed to Rust as a `keyring-core` store over JNI
  (`VoltiusKeychain.kt` + `keychain_android.rs`). That is exactly our "device keys in platform
  secure storage" invariant, already proven on-device.
- **Landmine to avoid**: tao 0.35 no longer populates `ndk_context`, so `ndk_context::android_context()`
  panics — and a panic across the JNI boundary SIGABRTs the app. Their fix: capture VM + Context once
  at startup via an explicit `nativeInit(context)` JNI call from `MainActivity.onCreate` and route all
  JNI consumers through it (`android_ctx.rs`). Any Tauri-mobile work here must do the same.
- **Android runtime gaps are a known checklist, not surprises**: their `docs/android-feature-gaps.md`
  triages what compiles-but-breaks-at-runtime under the sandbox — unwritable `dirs::config_dir()`
  (pin config to `app_data_dir()`), no PTY/shell spawn (local terminal must be gated off), restricted
  `/proc`, no serial ports. Our v0/v1 only needs remote SSH + sync blobs, so most gaps are moot — but
  the config-dir and keychain items apply to us directly.
- **Build-chain reality**: their NDK builds run in Docker (`Dockerfile.android`); note the Android NDK
  has no Linux-arm64 toolchain (aarch64 hosts build under QEMU, ~1 h clean) — our spike built natively
  on x86_64 with NDK r27, which is the fast path.

**Effect on the gate:** A1 (Tauri 2 mobile) is now proven to cross-compile and produce a signed
arm64-v8a release APK in CI, and the phone-first UI adaptations are in the app. That is a build and
packaging milestone, not proof of correct runtime behaviour on a physical phone. The remaining gates
are app-shell JNI initialization, Keystore error propagation, physical-device validation and the
end-to-end mobile UX. Voltius remains useful prior art for the Android Keystore/JNI pattern.

### 3.2 Phase-1 gate: Android cross-compile CI (shipped)

Issue #96 (now closed) was a **staged feasibility gate**; phase 1 shipped as `.github/workflows/android.yml`
(job `android-cross-compile`, runs on every push/PR to main). The companion example
`crates/valkyriessh-core/examples/mobile_spike.rs` was ported from the spike branch so the CI job
compiles and links it too.

**What the cross-compile job proves (and only this):** `valkyriessh-core` — including russh+ring, rustls and
argon2 C parts — compiles **and links** for `aarch64-linux-android` (arm64-v8a) on a pinned NDK,
with the spike example building against public API. It is a compile/link proof, not device proof.

**Release APK pipeline:** a separate `android-apk` job runs only on trusted pushes (never on
pull-request events), builds the arm64-v8a RELEASE APK, signs it with the repository's stable
sideload key and attaches `Valkyriessh(<version>).apk` to tag-triggered GitHub Releases. This
proves that CI can package and sign the app; it does not replace physical-device acceptance.
Signing and backup procedures are documented in [android-signing.md](../android-signing.md).

**Reproducible setup (exact steps, mirrored by the workflow):**

```sh
rustup target add aarch64-linux-android
# NDK r26 via Google's own sdkmanager (no third-party actions):
yes | sudo "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --install "ndk;26.1.10909125"
export ANDROID_NDK="$ANDROID_HOME/ndk/26.1.10909125"
BIN="$ANDROID_NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android24-clang"
export CXX_aarch64_linux_android="$BIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
cargo build -p valkyriessh-core --target aarch64-linux-android
cargo build -p valkyriessh-core --target aarch64-linux-android --example mobile_spike
```

(If the runner/cached SDK already has NDK 26.1.10909125, the `sdkmanager` call is an idempotent
no-op.)

**Local verification (2026-12-16, gate host):** both commands above
completed with zero errors against NDK r26 at a cached SDK path (`~/.cache/android-sdk/ndk/26.1.10909125`),
and `cargo check -p valkyriessh-core --example mobile_spike` passed on the host target as well
(the example is plain portable Rust; CI's `--all-targets` clippy builds it on every platform).

**REMAINING phases per owner acceptance — the gate stays PARTIAL:**

| Phase | Scope | Status |
|---|---|---|
| 1 | Android cross-compile CI + reproducible setup | **shipped (this PR)** |
| 2 | Secure keystore adapter and device-bound vault layer | **core implementation shipped** — `SecretStore` plus `DeviceVaultLayer` compose an Android Keystore-backed device key as an additional wrap/unwrap layer over the password-based `FileVault`; host tests cover the core path. App-shell JNI initialization and production runtime injection have since landed in-repo (#181); device proof remains phase 4 (tracked in #182) |
| 3 | JNI / runtime boundary design | open |
| 4 | Physical-device proof (real Keystore key, on-device run) | open |
| 5 | Scope decision (A1 vs A2, or park umbrella) | open |

The core `DeviceVaultLayer` is implemented, but this is not yet end-to-end Android Keystore proof. These in-repo requirements are now met: the CI build injects `nativeInit(context)` into the generated scaffold MainActivity at startup (#181), the Kotlin bridge preserves the permanent-invalidation exception type, and the production app-shell injects the layer into the vault path. Physical-device testing of enrollment, unlock, invalidation and recovery remains required (tracked in #182). Issue #96 and issue #172 are CLOSED; their device-proof remainders live in #182.

## 4. Security invariants (inherited from cloud-sync.md §2, non-negotiable)

- Vault **master password never syncs**; vault **secrets never sync** — only
  reference *names* ride the allowlist, already enforced and test-proven at the
  only exit to a backend. A phone gets hosts and settings, nothing more.
- Sync payloads stay sealed client-side (`VSC1`); remote endpoints (including a
  phone) see opaque blobs only; HTTPS-only guard applies to every backend (#84).
- Device SSH keys live in the platform secure storage — never in synced blobs,
  never in config files, never logged.
- Same discipline as the vault: wrong sync key is indistinguishable from
  corruption at the GCM layer; no "corrupted but usable" fallback.

## 5. Phase plan

| Phase | Scope | Status |
|---|---|---|
| A — framework spike | Android-first Tauri build, signed APK pipeline and runtime feasibility | **partial** — cross-compile/APK packaging shipped; in-repo JNI wiring + Keystore invalidation propagation landed (#181); physical-device runtime proof remains open (#182) |
| B — v0 host browser | phone lists synced hosts read-only, decrypt locally with sync passphrase | gated on A |
| C — v1 connect | interactive sessions via core russh; keystore keys; orientation/keyboard UX | gated on A+B |
| D — v2 convenience | background checks, reconnect, notifications | gated on C; explicitly speculative |

## 6. Cloud-sync status (updated 2026-12-18)

The earlier deferred cloud-sync work is now delivered: WebDAV remote-manifest
mirroring uses conditional writes and bounded re-merge (#102); vault-reference
enumeration and selective categories are enforced across push, pull, preview and
apply (#151); outgoing push preview is fingerprint-bound (#170); and encrypted
restore history is available after successful pushes. See
[cloud-sync.md](cloud-sync.md) for the current implementation.

The remaining mobile-specific gap is durable Android background scheduling.
The current periodic push is an in-process timer and can stop when Android
backgrounds or kills the process. WorkManager integration, secure persistence
of the session key (only with explicit opt-in), and physical-device validation
remain open work: the assessment is recorded in [#169](https://github.com/mwbreur/ValkyrieSSH/issues/169)
(closed) and device verification is tracked in [#182](https://github.com/mwbreur/ValkyrieSSH/issues/182).

## 7. Issue lifecycle

Issue #67 stays **open** as the umbrella until a mobile app ships (or the owner
decides to park it); the cloud-sync half is already delivered under #66. Progress
on each phase is tracked by the sub-issues listed above, which reference this doc.

## 8. Repository topology decision (recorded with issue #96 phase 2)

**Decision:** the Android companion stays a **module of this monorepo** — it is NOT split into a
separate repository.

**Rationale:** the companion reuses `valkyriessh-core` (SSH engine, sync, vault crypto), the GUI's
Svelte + tauri-specta DTOs, and this repo's CI matrix directly. A separate repo would force core to
be published and versioned externally, guaranteeing version drift between the engine the desktop app
runs and the engine the phone runs — exactly the class of bug the single-source design avoids today.
One repo also keeps the security invariants (§4) enforced by shared code rather than by review
discipline across two codebases.

**Exit clause:** if an independent product later needs standalone distribution (separate release
cadence, store presence, or external contributors), split *then* — publish `valkyriessh-core` as a
crate and let the app repo depend on released versions. The decision is reversible; the drift cost
today is not.