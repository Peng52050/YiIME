#!/usr/bin/env python3
"""Ratchet check for duplicate crate versions in Cargo.lock (WCF.11 / 261230 report).

Fails if the number of crates with multiple versions in Cargo.lock grows above
the recorded baseline in scripts/duplicate_deps_baseline.json.
"""

from __future__ import annotations

import json
import pathlib
import sys
import tomllib
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOCK = ROOT / "Cargo.lock"
BASELINE = ROOT / "scripts" / "duplicate_deps_baseline.json"


def collect_duplicates() -> dict[str, list[str]]:
    data = tomllib.loads(LOCK.read_text(encoding="utf-8"))
    versions: dict[str, set[str]] = defaultdict(set)
    for pkg in data.get("package", []):
        name = pkg.get("name")
        ver = pkg.get("version")
        if name and ver:
            versions[name].add(ver)
    return {k: sorted(v) for k, v in sorted(versions.items()) if len(v) > 1}


def main() -> int:
    dups = collect_duplicates()
    count = len(dups)
    total_versions = sum(len(v) for v in dups.values())
    if "--update" in sys.argv:
        BASELINE.write_text(
            json.dumps(
                {
                    "max_duplicate_crates": count,
                    "max_total_duplicate_versions": total_versions,
                    "crates": dups,
                },
                indent=2,
                ensure_ascii=False,
            )
            + "\n",
            encoding="utf-8",
        )
        print(f"Updated {BASELINE.name}: {count} duplicate crate(s), {total_versions} version(s).")
        return 0
    if not BASELINE.exists():
        print(f"INFO: no baseline at {BASELINE.name}; current duplicate crates = {count}")
        return 0
    base = json.loads(BASELINE.read_text(encoding="utf-8"))
    base_map: dict[str, list[str]] = base.get("crates", {})
    limit = int(base.get("max_duplicate_crates", 0))
    new_pairs = [
        f"{name}@{ver}"
        for name, vers in dups.items()
        for ver in vers
        if ver not in set(base_map.get(name, []))
    ]
    if new_pairs:
        print(f"ERROR: new duplicate (crate, version) pair(s) introduced: {new_pairs}")
        return 1
    if count > limit:
        print(f"ERROR: duplicate crates regressed ({count} > baseline {limit}).")
        return 1
    print(f"OK: duplicate-dep ratchet passed ({count} crates / {total_versions} versions <= baseline).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
