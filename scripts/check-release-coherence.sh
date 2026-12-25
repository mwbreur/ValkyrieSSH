#!/usr/bin/env bash
# Lightweight release-coherence & audit-basis verification (#340, #344, #346).
# Checks:
#   1. Cargo.toml workspace version == tauri.conf.json == CHANGELOG.md top entry == doc/valkyriessh.1.
#   2. Every audit doc (capability-matrix, release-checklist, security-review, workload-matrix)
#      cites a valid commit SHA (matching across line breaks) AND all 4 docs agree on the same
#      basis SHA (or match `--expected-basis <sha>` when supplied).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

expected_basis=""
while [ $# -gt 0 ]; do
  case "$1" in
    --expected-basis)
      expected_basis="${2:-}"
      shift 2
      ;;
    *)
      echo "usage: $0 [--expected-basis <sha>]" >&2
      exit 2
      ;;
  esac
done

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
  full=$(git rev-parse --verify "${sha}^{commit}" 2>/dev/null || true)
  if [ -z "$full" ]; then
    echo "ERROR: $doc cites unknown commit SHA: $sha" >&2
    fail=1
    continue
  fi
  if [ -z "$common_basis" ]; then
    common_basis="$full"
  else
    exp_full=$(git rev-parse --verify "${common_basis}^{commit}" 2>/dev/null || echo "$common_basis")
    if [ "$full" != "$exp_full" ]; then
      echo "ERROR: $doc basis SHA ($sha) is stale/mismatched (expected ${exp_full:0:7})" >&2
      fail=1
    fi
  fi
done

if [ "$fail" -ne 0 ]; then
  exit 1
fi
echo "release coherence OK: v$cargo_ver (basis ${common_basis:0:7}, Cargo.toml/tauri.conf.json/CHANGELOG.md/valkyriessh.1/audit docs aligned)"
