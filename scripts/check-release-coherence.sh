#!/usr/bin/env bash
# Lightweight release-coherence & audit-basis verification (#340, #344).
# Checks:
#   1. Cargo.toml workspace version == tauri.conf.json == CHANGELOG.md top entry == doc/valkyriessh.1.
#   2. Every 7-char commit SHA cited as an audit basis in docs/*.md resolves to a real commit.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo_ver=$(tr -d '\r' < Cargo.toml | sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' | head -1)
tauri_ver=$(tr -d '\r' < crates/valkyriessh-gui/tauri.conf.json | sed -n 's/^[[:space:]]*"version":[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
changelog_ver=$(tr -d '\r' < CHANGELOG.md | sed -n 's/^## \([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' | head -1)
man_ver=$(tr -d '\r' < doc/valkyriessh.1 | sed -n 's/^\.TH valkyriessh 1 .*"valkyriessh \([^"]*\)".*/\1/p' | head -1)

fail=0
for pair in "tauri.conf.json:$tauri_ver" "CHANGELOG.md:$changelog_ver" "doc/valkyriessh.1:$man_ver"; do
  label="${pair%%:*}"
  val="${pair#*:}"
  if [ "$val" != "$cargo_ver" ]; then
    echo "ERROR: $label version ($val) != Cargo.toml workspace version ($cargo_ver)" >&2
    fail=1
  fi
done

for doc in docs/capability-matrix.md docs/release-checklist.md docs/security-review.md docs/workload-matrix.md; do
  [ -f "$doc" ] || continue
  while IFS= read -r sha; do
    if ! git rev-parse --verify "${sha}^{commit}" >/dev/null 2>&1; then
      echo "ERROR: $doc cites unknown commit SHA: $sha" >&2
      fail=1
    fi
  done < <(grep -oE 'at `[0-9a-f]{7,40}`' "$doc" | tr -d '`' | awk '{print $2}' || true)
done

if [ "$fail" -ne 0 ]; then
  exit 1
fi
echo "release coherence OK: v$cargo_ver (Cargo.toml, tauri.conf.json, CHANGELOG.md, valkyriessh.1, audit SHAs)"
