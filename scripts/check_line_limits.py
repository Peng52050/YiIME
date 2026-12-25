#!/usr/bin/env python3
"""Enforce <= 800 lines for new Rust files and a non-increasing ratchet on legacy files."""

from __future__ import annotations

import json
import sys
from pathlib import Path

LIMIT = 800
BASELINE_FILE = Path("scripts/line_limit_baseline.json")
SKIP_DIRS = {"target", "vendor", ".git"}


def scan_over_limit(root: Path, limit: int = LIMIT) -> dict[str, int]:
    result: dict[str, int] = {}
    for path in sorted(root.rglob("*.rs")):
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        lines = len(path.read_text(encoding="utf-8", errors="replace").splitlines())
        if lines > limit:
            result[path.relative_to(root).as_posix()] = lines
    return result


def evaluate(current: dict[str, int], baseline: dict[str, int], limit: int = LIMIT) -> list[str]:
    errors: list[str] = []
    for rel, lines in sorted(current.items()):
        if rel not in baseline:
            errors.append(f"NEW oversized file ({lines} > {limit}): {rel}")
        elif lines > baseline[rel]:
            errors.append(f"REGRESSED oversized file ({lines} > baseline {baseline[rel]}): {rel}")
    for rel, old_lines in sorted(baseline.items()):
        if rel not in current:
            errors.append(
                f"STALE baseline entry ({rel} was {old_lines}, now <= {limit} or removed); remove it from {BASELINE_FILE.as_posix()}"
            )
    return errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    baseline_path = root / BASELINE_FILE
    current = scan_over_limit(root, LIMIT)
    if "--update-baseline" in sys.argv[1:]:
        baseline_path.write_text(
            json.dumps(dict(sorted(current.items())), indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        print(f"Updated {BASELINE_FILE.as_posix()} with {len(current)} legacy file(s).")
        return 0
    baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    errors = evaluate(current, baseline, LIMIT)
    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print(f"OK: line-count ratchet passed ({len(current)} legacy file(s) <= baseline, all others <= {LIMIT}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
