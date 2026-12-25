#!/usr/bin/env python3
"""Check settings 7-locale parity and forbid hardcoded CJK strings in WBF.2 UI pages."""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

EXPECTED_LOCALES = ("de", "en", "es", "ja", "vi", "zh-Hans", "zh-Hant")
CJK_RE = re.compile(r"[\u4e00-\u9fff]")
STRING_LITERAL_RE = re.compile(r'"(?:\\.|[^"\\])*"')

CHECKED_UI_GLOBS = (
    "apps/settings/src/view/pages/dictionaries.rs",
    "apps/settings/src/view/pages/dictionaries/**/*.rs",
    "apps/settings/src/view/pages/model.rs",
    "apps/settings/src/view/pages/model/**/*.rs",
    "apps/settings/src/view/pages/candidates.rs",
    "apps/settings/src/view/pages/candidates/**/*.rs",
    "apps/settings/src/view/pages/input/aux_code.rs",
    "apps/settings/src/view/pages/phrases/symbols_shortcodes.rs",
)


def _flatten_keys(data: dict, prefix: str = "") -> set[str]:
    keys: set[str] = set()
    for key, value in data.items():
        full = f"{prefix}.{key}" if prefix else key
        if isinstance(value, dict):
            keys |= _flatten_keys(value, full)
        else:
            keys.add(full)
    return keys


def check_locale_parity(locales_dir: Path) -> list[str]:
    errors: list[str] = []
    parsed: dict[str, set[str]] = {}
    for lang in EXPECTED_LOCALES:
        path = locales_dir / f"{lang}.toml"
        if not path.is_file():
            errors.append(f"missing locale file: {path.name}")
            continue
        try:
            parsed[lang] = _flatten_keys(tomllib.loads(path.read_text(encoding="utf-8")))
        except tomllib.TOMLDecodeError as exc:
            errors.append(f"invalid TOML in {path.name}: {exc}")
    if "zh-Hans" not in parsed:
        return errors or ["missing reference locale zh-Hans.toml"]
    ref = parsed["zh-Hans"]
    for lang, keys in sorted(parsed.items()):
        if lang == "zh-Hans":
            continue
        missing = sorted(ref - keys)
        extra = sorted(keys - ref)
        if missing:
            errors.append(f"{lang}.toml missing {len(missing)} key(s): {missing[:5]}")
        if extra:
            errors.append(f"{lang}.toml extra {len(extra)} key(s): {extra[:5]}")
    return errors


def find_cjk_literals(source: str, rel_path: str) -> list[str]:
    hits: list[str] = []
    in_test = False
    for lineno, line in enumerate(source.splitlines(), 1):
        stripped = line.strip()
        if stripped.startswith("#[cfg(test)]"):
            in_test = True
        if in_test or stripped.startswith("//"):
            continue
        code = line.split("//", 1)[0]
        for match in STRING_LITERAL_RE.finditer(code):
            if CJK_RE.search(match.group(0)):
                hits.append(f"{rel_path}:{lineno}: hardcoded CJK literal {match.group(0)[:60]}")
                break
    return hits


def check_repo(root: Path) -> list[str]:
    errors = check_locale_parity(root / "apps/settings/locales")
    seen: set[Path] = set()
    for pattern in CHECKED_UI_GLOBS:
        for path in sorted(root.glob(pattern)):
            if not path.is_file() or path in seen:
                continue
            seen.add(path)
            rel = path.relative_to(root).as_posix()
            errors.extend(find_cjk_literals(path.read_text(encoding="utf-8"), rel))
    return errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    errors = check_repo(root)
    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print(f"OK: settings 7-locale parity and WBF.2 CJK literal check passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
