#!/usr/bin/env bash
# Positive + negative drift tests for scripts/check-release-coherence.sh (#404).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT="$ROOT/scripts/check-release-coherence.sh"
GIT_DIR="$(git -C "$ROOT" rev-parse --absolute-git-dir)"

# 1. Real repository must pass.
bash "$SCRIPT"

make_fixture() {
  local dst="$1"
  mkdir -p "$dst/crates/valkyriessh-gui/ui" "$dst/crates/valkyriessh" "$dst/doc" \
    "$dst/packaging/fedora" "$dst/packaging/winget" "$dst/docs"
  cp "$ROOT/Cargo.toml" "$dst/Cargo.toml"
  cp "$ROOT/CHANGELOG.md" "$dst/CHANGELOG.md"
  cp "$ROOT/crates/valkyriessh-gui/tauri.conf.json" "$dst/crates/valkyriessh-gui/tauri.conf.json"
  cp "$ROOT/crates/valkyriessh-gui/ui/package.json" "$dst/crates/valkyriessh-gui/ui/package.json"
  cp "$ROOT/crates/valkyriessh/Cargo.toml" "$dst/crates/valkyriessh/Cargo.toml"
  cp "$ROOT/doc/valkyriessh.1" "$dst/doc/valkyriessh.1"
  cp "$ROOT/packaging/fedora/valkyriessh.spec" "$dst/packaging/fedora/valkyriessh.spec"
  cp "$ROOT/packaging/winget/mwbreur.ValkyrieSSH.yaml" "$dst/packaging/winget/mwbreur.ValkyrieSSH.yaml"
  cp "$ROOT/docs/capability-matrix.md" "$dst/docs/capability-matrix.md"
  cp "$ROOT/docs/release-checklist.md" "$dst/docs/release-checklist.md"
  cp "$ROOT/docs/security-review.md" "$dst/docs/security-review.md"
  cp "$ROOT/docs/workload-matrix.md" "$dst/docs/workload-matrix.md"
}

assert_drift_fails() {
  local label="$1"
  local fixture="$2"
  if bash "$SCRIPT" --root "$fixture" --git-dir "$GIT_DIR" >/dev/null 2>&1; then
    echo "FAIL: expected drift to fail for: $label" >&2
    exit 1
  fi
  echo "PASS (detected drift): $label"
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# 2. Fedora spec Version drift must fail.
f="$TMP/fedora-ver"; make_fixture "$f"
sed -i.bak 's/^Version:.*/Version:        0.0.1/' "$f/packaging/fedora/valkyriessh.spec"
assert_drift_fails "fedora spec Version" "$f"

# 3. Fedora spec %changelog drift must fail.
f="$TMP/fedora-cl"; make_fixture "$f"
sed -i.bak '/^%changelog/,$s/ - [0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*-1/ - 0.0.1-1/' "$f/packaging/fedora/valkyriessh.spec"
assert_drift_fails "fedora spec %changelog" "$f"

# 4. crates/valkyriessh/Cargo.toml valkyriessh-core version drift must fail.
f="$TMP/core-dep"; make_fixture "$f"
sed -i.bak 's/valkyriessh-core = { path = "\.\.\/valkyriessh-core", version = "[^"]*" }/valkyriessh-core = { path = "..\/valkyriessh-core", version = "0.0.1" }/' "$f/crates/valkyriessh/Cargo.toml"
assert_drift_fails "valkyriessh-core dep version" "$f"

# 5. ui/package.json missing license must fail.
f="$TMP/ui-license"; make_fixture "$f"
sed -i.bak '/"license":/d' "$f/crates/valkyriessh-gui/ui/package.json"
assert_drift_fails "ui/package.json license" "$f"

# 6. Winget manifest drift must fail when an already-published tag exists (tag commit != HEAD).
f="$TMP/winget-tagged"; make_fixture "$f"
cur_ver=$(tr -d '\r' < "$f/Cargo.toml" | sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' | head -1)
published_ver="2.9.11"
sed -i.bak "s/$cur_ver/$published_ver/g" \
  "$f/Cargo.toml" \
  "$f/CHANGELOG.md" \
  "$f/crates/valkyriessh-gui/tauri.conf.json" \
  "$f/crates/valkyriessh/Cargo.toml" \
  "$f/doc/valkyriessh.1" \
  "$f/packaging/fedora/valkyriessh.spec"
sed -i.bak 's/^PackageVersion:.*/PackageVersion: 0.0.1/' "$f/packaging/winget/mwbreur.ValkyrieSSH.yaml"
assert_drift_fails "winget manifest post-publish drift" "$f"

# 7. Winget manifest lag must only WARN (exit 0) for a pre-release version whose tag does not exist yet.
f="$TMP/winget-prerelease"; make_fixture "$f"
cur_ver=$(tr -d '\r' < "$f/Cargo.toml" | sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' | head -1)
next_ver="99.99.99"
sed -i.bak "s/$cur_ver/$next_ver/g" \
  "$f/Cargo.toml" \
  "$f/CHANGELOG.md" \
  "$f/crates/valkyriessh-gui/tauri.conf.json" \
  "$f/crates/valkyriessh/Cargo.toml" \
  "$f/doc/valkyriessh.1" \
  "$f/packaging/fedora/valkyriessh.spec"
bash "$SCRIPT" --root "$f" --git-dir "$GIT_DIR" >/dev/null 2>&1
echo "PASS (warn-only pre-release): winget manifest before tag exists"

echo "check-release-coherence tests OK"
