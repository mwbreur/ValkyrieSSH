# Release checklist (#330)

Repeatable gate for cutting a release. Every step names the artifact that proves it;
a release may not claim more than its evidence shows. Verified basis: `main` at
`ca3d03d` (2026-12-25), release tag `v2.9.7` (previous published tag `v2.9.6` at `7a62623`).

## 1. Version coherence (catches drift)

| Check | How |
|---|---|
| `Cargo.toml` workspace version == CHANGELOG top entry == `tauri.conf.json` == `doc/valkyriessh.1` | `bash scripts/check-release-coherence.sh` (#340, #344) |
| Man page / winget manifest versions match | `doc/valkyriessh.1`, `packaging/winget/mwbreur.ValkyrieSSH.yaml` (refreshed to 2.9.6 in `e4ea8c0`) |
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

- Verify the release workflow attached the signed APK (asset list on the release page).
- Update the matrix verification SHA/date to the tagged commit in a follow-up docs commit.
- gh-pages site: version numbers are JS-driven from `releases/latest`; cards need manual
  refresh only when a feature wave changes the card text.
