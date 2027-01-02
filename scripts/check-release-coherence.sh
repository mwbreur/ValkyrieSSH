#!/usr/bin/env bash
# Lightweight release-coherence & audit-basis verification (#340, #344, #346, #404).
# Checks:
#   1. Cargo.toml workspace version == tauri.conf.json == CHANGELOG.md top entry
#      == doc/valkyriessh.1 == packaging/fedora/valkyriessh.spec (Version & top
#      %changelog entry) == crates/valkyriessh/Cargo.toml valkyriessh-core version.
#   2. packaging/winget/mwbreur.ValkyrieSSH.yaml:
#      - Pre-publish (git tag v<ver> does not exist yet): warns if PackageVersion lags.
#      - Post-publish (git tag v<ver> exists): fails if PackageVersion != workspace version.
#      (Post-publish SHA256SUMS integrity is additionally checked by .github/workflows/winget-manifest.yml.)
#   3. crates/valkyriessh-gui/ui/package.json carries `"license": "Apache-2.0"`.
#   4. Every audit doc (capability-matrix, release-checklist, security-review, workload-matrix)
#      cites a valid commit SHA (matching across line breaks) AND all 4 docs agree on the same
#      basis SHA (or match `--expected-basis <sha>` when supplied).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
expected_basis=""
git_dir=""
while [ $# -gt 0 ]; do
  case "$1" in
    --expected-basis)
      expected_basis="${2:-}"
      shift 2
      ;;
    --root)
      ROOT="${2:-}"
      shift 2
      ;;
    --git-dir)
      git_dir="${2:-}"
      shift 2
      ;;
    *)
      echo "usage: $0 [--expected-basis <sha>] [--root <dir>] [--git-dir <dir>]" >&2
      exit 2
      ;;
  esac
done

cd "$ROOT"
git_cmd=(git)
if [ -n "$git_dir" ]; then
  git_cmd=(git --git-dir="$git_dir")
fi

cargo_ver=$(tr -d '\r' < Cargo.toml | sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' | head -1)
tauri_ver=$(tr -d '\r' < crates/valkyriessh-gui/tauri.conf.json | sed -n 's/^[[:space:]]*"version":[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
changelog_ver=$(tr -d '\r' < CHANGELOG.md | sed -n 's/^## \([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' | head -1)
man_ver=$(tr -d '\r' < doc/valkyriessh.1 | sed -n 's/^\.TH valkyriessh 1 .*"valkyriessh \([^"]*\)".*/\1/p' | head -1)
fedora_ver=$(tr -d '\r' < packaging/fedora/valkyriessh.spec | sed -n 's/^Version:[[:space:]]*\([^[:space:]]*\).*/\1/p' | head -1)
fedora_cl_ver=$(tr -d '\r' < packaging/fedora/valkyriessh.spec | sed -n '/^%changelog/,$s/^\*.* - \([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)-.*/\1/p' | head -1)
core_dep_ver=$(tr -d '\r' < crates/valkyriessh/Cargo.toml | sed -n 's/^valkyriessh-core = {.*version = "\([^"]*\)".*/\1/p' | head -1)
winget_ver=$(tr -d '\r' < packaging/winget/mwbreur.ValkyrieSSH.yaml | sed -n 's/^PackageVersion:[[:space:]]*\([^[:space:]]*\).*/\1/p' | head -1)
ui_license=$(tr -d '\r' < crates/valkyriessh-gui/ui/package.json | sed -n 's/^[[:space:]]*"license":[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)

fail=0
for pair in \
  "tauri.conf.json:$tauri_ver" \
  "CHANGELOG.md:$changelog_ver" \
  "doc/valkyriessh.1:$man_ver" \
  "packaging/fedora/valkyriessh.spec (Version):$fedora_ver" \
  "packaging/fedora/valkyriessh.spec (%changelog):$fedora_cl_ver" \
  "crates/valkyriessh/Cargo.toml (valkyriessh-core):$core_dep_ver"; do
  label="${pair%%:*}"
  val="${pair#*:}"
  if [ "$val" != "$cargo_ver" ]; then
    echo "ERROR: $label version ($val) != Cargo.toml workspace version ($cargo_ver)" >&2
    fail=1
  fi
done

if [ "$ui_license" != "Apache-2.0" ]; then
  echo "ERROR: crates/valkyriessh-gui/ui/package.json license ($ui_license) != Apache-2.0" >&2
  fail=1
fi

# Winget manifest is refreshed post-publish once SHA256SUMS exists on the GitHub Release.
# Warn pre-tag and on the release tag commit itself (while the release is being published);
# fail on subsequent commits after v<cargo_ver> has already been tagged.
if [ "$winget_ver" != "$cargo_ver" ]; then
  tag_commit=$("${git_cmd[@]}" rev-parse --verify "refs/tags/v${cargo_ver}^{commit}" 2>/dev/null || true)
  head_commit=$("${git_cmd[@]}" rev-parse --verify HEAD 2>/dev/null || true)
  if [ -n "$tag_commit" ] && [ "$tag_commit" != "$head_commit" ]; then
    echo "ERROR: packaging/winget/mwbreur.ValkyrieSSH.yaml PackageVersion ($winget_ver) != published tag v$cargo_ver" >&2
    fail=1
  else
    echo "WARN: packaging/winget/mwbreur.ValkyrieSSH.yaml PackageVersion ($winget_ver) lags v$cargo_ver (refresh post-publish via scripts/winget-manifest.sh)" >&2
  fi
fi

common_basis="$expected_basis"
for doc in docs/capability-matrix.md docs/release-checklist.md docs/security-review.md docs/workload-matrix.md; do
  [ -f "$doc" ] || { echo "ERROR: missing audit doc $doc" >&2; fail=1; continue; }
  # Flatten line breaks so "at\n`<sha>`" is detected just like "at `<sha>`" (#346).
  sha=$(tr '\r\n' '  ' < "$doc" | grep -oE 'at[[:space:]]+`[0-9a-f]{7,40}`' | head -1 | tr -d '`' | awk '{print $2}' || true)
  if [ -z "$sha" ]; then
    echo "ERROR: $doc has no 'at \`<sha>\`' verification basis" >&2
    fail=1
    continue
  fi
  full=$("${git_cmd[@]}" rev-parse --verify "${sha}^{commit}" 2>/dev/null || true)
  if [ -z "$full" ]; then
    echo "ERROR: $doc cites unknown commit SHA: $sha" >&2
    fail=1
    continue
  fi
  if [ -z "$common_basis" ]; then
    common_basis="$full"
  else
    exp_full=$("${git_cmd[@]}" rev-parse --verify "${common_basis}^{commit}" 2>/dev/null || echo "$common_basis")
    if [ "$full" != "$exp_full" ]; then
      echo "ERROR: $doc basis SHA ($sha) is stale/mismatched (expected ${exp_full:0:7})" >&2
      fail=1
    fi
  fi
done

if [ "$fail" -ne 0 ]; then
  exit 1
fi
echo "release coherence OK: v$cargo_ver (basis ${common_basis:0:7}, Cargo.toml/tauri.conf.json/CHANGELOG.md/valkyriessh.1/fedora.spec/core-dep/ui-license/audit docs aligned)"
