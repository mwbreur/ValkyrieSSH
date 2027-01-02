# Release checklist (#330)

Repeatable gate for cutting a release. Every step names the artifact that proves it;
a release may not claim more than its evidence shows. Verified basis: `main` at `6de0db3`
(2027-01-02). Latest published release tag: `v2.9.12` (`017d0ec`, 10 assets published including
`ValkyrieSSH-x86_64-setup.exe`, Linux AppImage/deb/rpm, TUI tarballs, `SHA256SUMS`, and
`Valkyriessh.2.9.10.apk`; earlier tags `v2.9.9`, `v2.9.8`, `v2.9.7` at `4f7c504`, `v2.9.6` at `7a62623`).
Post-tag commits on `main` (`068deb4`..`d34cad4`: `#350`, `#352`, `#354`, `#357`, `#359`, `#360`,
`#362`, `#363`, `#365`) live ahead of `v2.9.10` and are not retroactively attributed to earlier tags.
The macOS release lane (`release-macos.yml`) remains intentionally independent and non-gating.

## 1. Version coherence (catches drift)

| Check | How |
|---|---|
| `Cargo.toml` workspace version == CHANGELOG top entry == `tauri.conf.json` == `doc/valkyriessh.1` == `packaging/fedora/valkyriessh.spec` (`Version:` + top `%changelog`) == `crates/valkyriessh/Cargo.toml` (`valkyriessh-core` version) | `bash scripts/check-release-coherence.sh` + `bash scripts/check-release-coherence.test.sh` (#340, #344, #404). `valkyriessh-core` follows an **exact release-pairing policy** (bumped with workspace version) and `crates/valkyriessh-gui/ui/package.json` carries `"license": "Apache-2.0"` for tooling visibility. |
| Winget manifest version matches | `packaging/winget/mwbreur.ValkyrieSSH.yaml` is refreshed **post-publish** via `scripts/winget-manifest.sh` once the GitHub Release publishes `SHA256SUMS` (#346). `check-release-coherence.sh` warns pre-tag and fails post-tag; `.github/workflows/winget-manifest.yml` (`scripts/winget-manifest.sh --check`) verifies published `SHA256SUMS` alignment on release + weekly schedule. |
| Capability matrix verification SHA points at a real commit on `main` | [capability-matrix.md](capability-matrix.md) header line vs `git rev-parse origin/main` |
| README feature claims match CHANGELOG entries | spot-check each bullet against the changelog section for that version |

## 2. CI gate

- Full matrix green on the tagged commit: ubuntu/windows Build & Test, TUI, GUI checks,
  Frontend e2e, hygiene guard, dependency audit, Android cross-compile (`ci.yml` + `android.yml`).
- Android APK job runs **on tags** and attaches `Valkyriessh.<version>.apk` to the release;
  off-tag it is skipped — a green main run does not prove the APK build.

## 3. Claim separation (release notes)

Release notes must distinguish:

1. **Tagged source** — what the tag contains (always true once tagged).
2. **Published release assets** — APK/winget manifests actually attached/published.
3. **CI-proven behaviour** — covered by tests that ran green on that commit.
4. **Device-verified behaviour** — recorded in [android-device-qualification.md](android-device-qualification.md)
   (on POCO F9 Ultra, Android 17, `v2.9.6`: Row 10 **PASS**, Rows 1–5 **PARTIAL** with sync off, Rows 6–9 **NOT RUN**; #341).

Never let a note upgrade category 3/4 wording beyond its evidence (e.g. no "hardware-backed
vault" claim while rows 6–9 are unrun; no "durable sync everywhere" beyond the recorded device).

## 4. Pre-tag sanity

- `cargo fmt --check`, `cargo clippy` clean on the release commit.
- Resume/ledger correctness claims match implementation state (matrix row "Resumable transfers").
- No secrets, tokens or host data in CI logs, support bundles or release artifacts
  (redaction covered by `core/src/diagnostics`, see [security-review.md](security-review.md)).

## 5. After tagging

- Verify the release workflow attached the signed APK and `SHA256SUMS` (asset list on the release page).
- Run `bash scripts/winget-manifest.sh && bash scripts/winget-manifest.sh --check`, commit the refreshed manifest, and verify the `Winget manifest` workflow passes green (#346).
- Refresh all 4 audit-doc basis SHAs together and verify `bash scripts/check-release-coherence.sh --expected-basis <sha>` passes green (#344, #346).
- gh-pages site: version numbers are JS-driven from `releases/latest`; cards need manual
  refresh only when a feature wave changes the card text.
