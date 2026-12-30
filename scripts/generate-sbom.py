#!/usr/bin/env python3
"""Deterministic CycloneDX 1.5 JSON SBOM generator for ValkyrieSSH (#371).

Reads Cargo.lock (Rust workspace crates) and crates/valkyriessh-gui/ui/package-lock.json
(Svelte/TypeScript frontend packages) using only the Python standard library.
Never emits local filesystem paths, usernames, hostnames, or secrets.
"""

import argparse
import json
import pathlib
import re
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO_LOCK = ROOT / "Cargo.lock"
NPM_LOCK = ROOT / "crates" / "valkyriessh-gui" / "ui" / "package-lock.json"


def parse_cargo_lock(path: pathlib.Path) -> list[dict]:
    if not path.is_file():
        raise FileNotFoundError(f"missing {path}")
    text = path.read_text(encoding="utf-8")
    blocks = re.split(r"(?m)^\[\[package\]\]\s*$", text)[1:]
    seen: dict[tuple[str, str], dict] = {}
    for block in blocks:
        name_m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', block)
        ver_m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', block)
        if not name_m or not ver_m:
            continue
        name, ver = name_m.group(1), ver_m.group(1)
        # Skip workspace crates themselves (root component represents ValkyrieSSH).
        if name in {"valkyriessh", "valkyriessh-core", "valkyriessh-gui"}:
            continue
        key = (name, ver)
        if key not in seen:
            purl = f"pkg:cargo/{urllib.parse.quote(name, safe='')}@{urllib.parse.quote(ver, safe='')}"
            seen[key] = {
                "type": "library",
                "name": name,
                "version": ver,
                "purl": purl,
                "bom-ref": purl,
            }
    return [seen[k] for k in sorted(seen.keys())]


def parse_npm_lock(path: pathlib.Path) -> list[dict]:
    if not path.is_file():
        raise FileNotFoundError(f"missing {path}")
    data = json.loads(path.read_text(encoding="utf-8"))
    packages = data.get("packages", {})
    seen: dict[tuple[str, str], dict] = {}
    for pkg_path, meta in packages.items():
        if not pkg_path or not isinstance(meta, dict):
            continue
        ver = meta.get("version")
        if not ver:
            continue
        # Extract canonical package name from the last node_modules/ segment.
        parts = pkg_path.split("node_modules/")
        name = parts[-1]
        if not name:
            continue
        key = (name, str(ver))
        if key not in seen:
            if name.startswith("@") and "/" in name:
                scope, pkg = name.split("/", 1)
                purl = f"pkg:npm/{urllib.parse.quote(scope, safe='')}/{urllib.parse.quote(pkg, safe='')}@{urllib.parse.quote(str(ver), safe='')}"
            else:
                purl = f"pkg:npm/{urllib.parse.quote(name, safe='')}@{urllib.parse.quote(str(ver), safe='')}"
            entry = {
                "type": "library",
                "name": name,
                "version": str(ver),
                "purl": purl,
                "bom-ref": purl,
            }
            if meta.get("dev"):
                entry["scope"] = "optional"
            seen[key] = entry
    return [seen[k] for k in sorted(seen.keys())]


def build_sbom(version: str, commit: str) -> dict:
    cargo_components = parse_cargo_lock(CARGO_LOCK)
    npm_components = parse_npm_lock(NPM_LOCK)
    if not cargo_components:
        raise RuntimeError("Cargo.lock yielded zero components")
    if not npm_components:
        raise RuntimeError("package-lock.json yielded zero components")

    components = sorted(
        cargo_components + npm_components,
        key=lambda c: (c["purl"], c["name"], c["version"]),
    )

    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "ValkyrieSSH",
                "version": version,
                "licenses": [{"license": {"id": "Apache-2.0"}}],
                "purl": f"pkg:github/mwbreur/ValkyrieSSH@v{version}",
            },
            "properties": [
                {"name": "valkyriessh:git_commit", "value": commit},
                {"name": "valkyriessh:cargo_components", "value": str(len(cargo_components))},
                {"name": "valkyriessh:npm_components", "value": str(len(npm_components))},
                {
                    "name": "valkyriessh:coverage_note",
                    "value": "Covers Cargo.lock (Rust) and ui/package-lock.json (frontend). Excludes OS dynamic libraries and Android Gradle transitive packages.",
                },
            ],
        },
        "components": components,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate CycloneDX 1.5 SBOM for ValkyrieSSH")
    parser.add_argument("--version", default="0.0.0-dev", help="Release version without leading v")
    parser.add_argument("--commit", default="unknown", help="Source git commit SHA")
    parser.add_argument("--out", type=pathlib.Path, help="Output JSON file path")
    parser.add_argument(
        "--validate-only",
        action="store_true",
        help="Validate SBOM generation and determinism without writing a file",
    )
    args = parser.parse_args()

    sbom1 = build_sbom(args.version, args.commit)
    rendered1 = json.dumps(sbom1, indent=2, sort_keys=False) + "\n"

    if args.validate_only:
        sbom2 = build_sbom(args.version, args.commit)
        rendered2 = json.dumps(sbom2, indent=2, sort_keys=False) + "\n"
        if rendered1 != rendered2:
            print("ERROR: SBOM generation is non-deterministic", file=sys.stderr)
            return 1
        # Guard against leaking local paths into the SBOM.
        for forbidden in ("/home/", "/Users/", "C:\\", "E:\\"):
            if forbidden in rendered1:
                print(f"ERROR: SBOM contains local path fragment {forbidden!r}", file=sys.stderr)
                return 1
        print(
            f"SBOM OK: CycloneDX {sbom1['specVersion']}, "
            f"{len(sbom1['components'])} components (deterministic, no local paths)"
        )
        return 0

    if not args.out:
        print("ERROR: --out is required unless --validate-only is set", file=sys.stderr)
        return 2
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(rendered1, encoding="utf-8")
    print(f"Wrote {args.out} ({len(sbom1['components'])} components)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
