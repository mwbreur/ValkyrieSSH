# Winget packaging (issue #64)

`mwbreur.ValkyrieSSH.yaml` is a winget *installer* manifest for the NSIS
setup exe that `release.yml` publishes (`ValkyrieSSH-x86_64-setup.exe`).
It is the source of truth for submissions to
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), where
`mwbreur.ValkyrieSSH` was first accepted at v2.9.10
([microsoft/winget-pkgs#507304](https://github.com/microsoft/winget-pkgs/pull/507304),
merged 2027-01-01), so `winget install mwbreur.ValkyrieSSH` works once the
merged manifest has propagated to the winget source.

## Keeping it current

After every release publishes, refresh the manifest from the release assets:

```sh
bash scripts/winget-manifest.sh          # rewrites version, URLs and sha256
bash scripts/winget-manifest.sh --check  # CI gate: exit 1 when stale
```

`.github/workflows/winget-manifest.yml` runs the check on `release: published`
(and on manual dispatch). It only checks — refreshing stays a deliberate,
committed step.

## Submitting a new version to winget-pkgs

winget requires one PR per version under this layout (the accepted v2.9.10
submission is the reference example):

```
manifests/m/mwbreur/ValkyrieSSH/2.9.10/
  mwbreur.ValkyrieSSH.yaml                # version manifest
  mwbreur.ValkyrieSSH.installer.yaml      # Installers block (nullsoft/NSIS x64, user scope, silent /S)
  mwbreur.ValkyrieSSH.locale.en-US.yaml   # default-locale fields
```

Per release:

1. Tag → release publishes → run `bash scripts/winget-manifest.sh` here and
   commit the refreshed in-repo manifest (version, URLs, SHA-256 from the
   release `SHA256SUMS`). Never hand-edit the hash or submit a placeholder.
2. In a fork of `microsoft/winget-pkgs`, add the new version folder above
   from the refreshed manifest (`wingetcreate new https://github.com/mwbreur/ValkyrieSSH/releases/download/v<version>/ValkyrieSSH-x86_64-setup.exe`
   splits/validates it automatically if you prefer that route). Keep
   `InstallerType: nullsoft`, `Scope: user`, silent switches `/S`, and the
   `ReleaseDate` of the GitHub release.
3. Run `winget validate --manifest <folder>` (or let the CI bots do it).
4. Open the PR; the winget-pkgs validation pipeline runs automated checks, a
   moderator approves, then it merges. Only claim the new version is on
   winget after that merge **and** propagation — verify on a Windows machine
   with `winget show mwbreur.ValkyrieSSH` (check the version) and, ideally, a
   clean `winget install mwbreur.ValkyrieSSH` / `winget upgrade` run.

The PackageIdentifier `mwbreur.ValkyrieSSH` must stay stable across versions;
only the version folder and manifest contents change. Note the upstream
manifests use schema `ManifestVersion: 1.28.0` (three-file layout) while the
in-repo source manifest is a single installer manifest — that split is
expected; do not copy the in-repo file into winget-pkgs verbatim.
