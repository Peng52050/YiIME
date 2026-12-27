#!/usr/bin/env python3
"""Clean-room single-source catalog validator, builder, and dicts.lock cross-checker.

Unifies the single-source YAML specification under `assets/catalog/src/<domain>/<id>.yaml`
with legacy `assets/catalog/dicts/index.json` (`.yiz`) and `tools/release/dicts.lock` (`.qjz`).

Usage:
  python scripts/catalog_market.py validate [--src assets/catalog/src]
  python scripts/catalog_market.py build [--src assets/catalog/src] [--platform windows] [--out -]
  python scripts/catalog_market.py verify-file <entry.yaml> <artifact-path> [--fill]
  python scripts/catalog_market.py check-dicts-lock [--lock tools/release/dicts.lock] [--index assets/catalog/dicts/index.json]
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any

import yaml

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_SRC = REPO_ROOT / "assets" / "catalog" / "src"
DEFAULT_LOCK = REPO_ROOT / "tools" / "release" / "dicts.lock"
DEFAULT_DICTS_INDEX = REPO_ROOT / "assets" / "catalog" / "dicts" / "index.json"

ALLOWED_DOMAINS = {"dicts", "models", "schemes", "themes"}
ALLOWED_PLATFORMS = {"windows", "macos", "linux", "android"}
ALLOWED_FORMATS = {"yiz", "qjz", "yirev", "ymm", "zip", "json"}
ALLOWED_MIRROR_KEYS = {"github", "cdn", "gitcode", "modelscope"}
ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")
SAFE_NAME_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,159}$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def load_yaml_entry(path: Path) -> dict[str, Any]:
    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"{path}: entry must be a YAML mapping")
    return data


def validate_entry(entry: dict[str, Any], source: Path | None = None) -> list[str]:
    label = str(source) if source else str(entry.get("id", "<unknown>"))
    errors: list[str] = []

    if entry.get("schemaVersion") != 1:
        errors.append(f"{label}: schemaVersion must be 1")

    entry_id = str(entry.get("id", ""))
    if not ID_RE.fullmatch(entry_id):
        errors.append(f"{label}: invalid id {entry_id!r}")
    elif source is not None and source.stem != entry_id:
        errors.append(f"{label}: filename stem {source.stem!r} != id {entry_id!r}")

    domain = str(entry.get("domain", ""))
    if domain not in ALLOWED_DOMAINS:
        errors.append(f"{label}: invalid domain {domain!r}")
    elif source is not None and source.parent.name != domain:
        errors.append(f"{label}: parent dir {source.parent.name!r} != domain {domain!r}")

    for req in ("name", "version", "license", "author", "platforms", "artifact", "mirrors"):
        if req not in entry or not entry[req]:
            errors.append(f"{label}: missing required field {req!r}")

    ver = str(entry.get("version", ""))
    if ver and not SEMVER_RE.fullmatch(ver):
        errors.append(f"{label}: invalid semver {ver!r}")

    author = entry.get("author")
    if isinstance(author, dict):
        if not str(author.get("name", "")).strip():
            errors.append(f"{label}: author.name is required")
        if url := author.get("url"):
            if not str(url).startswith("https://"):
                errors.append(f"{label}: author.url must use https://")
    elif author is not None:
        errors.append(f"{label}: author must be a mapping")

    platforms = entry.get("platforms")
    if isinstance(platforms, list):
        bad_p = [p for p in platforms if p not in ALLOWED_PLATFORMS]
        if bad_p or len(platforms) != len(set(platforms)):
            errors.append(f"{label}: invalid or duplicate platforms {platforms!r}")
    elif platforms is not None:
        errors.append(f"{label}: platforms must be a list")

    artifact = entry.get("artifact")
    if isinstance(artifact, dict):
        for req in ("tag", "file", "format", "sizeBytes", "sha256"):
            if req not in artifact:
                errors.append(f"{label}: artifact missing {req!r}")
        if (tag := str(artifact.get("tag", ""))) and not SAFE_NAME_RE.fullmatch(tag):
            errors.append(f"{label}: unsafe artifact.tag {tag!r}")
        if (fname := str(artifact.get("file", ""))) and not SAFE_NAME_RE.fullmatch(fname):
            errors.append(f"{label}: unsafe artifact.file {fname!r}")
        if (fmt := str(artifact.get("format", ""))) and fmt not in ALLOWED_FORMATS:
            errors.append(f"{label}: unsupported artifact.format {fmt!r}")
        size = artifact.get("sizeBytes")
        if not isinstance(size, int) or isinstance(size, bool) or size <= 0:
            errors.append(f"{label}: artifact.sizeBytes must be a positive integer")
        digest = str(artifact.get("sha256", ""))
        if not SHA256_RE.fullmatch(digest):
            errors.append(f"{label}: artifact.sha256 must be 64 lowercase hex chars")
    elif artifact is not None:
        errors.append(f"{label}: artifact must be a mapping")

    bundled = entry.get("bundled")
    if bundled is not None:
        if not isinstance(bundled, dict):
            errors.append(f"{label}: bundled must be a mapping")
        else:
            if not SAFE_NAME_RE.fullmatch(str(bundled.get("lockTag", ""))):
                errors.append(f"{label}: unsafe bundled.lockTag")
            if not SHA256_RE.fullmatch(str(bundled.get("qjzSha256", ""))):
                errors.append(f"{label}: bundled.qjzSha256 must be 64 lowercase hex chars")
            inst = str(bundled.get("installedPath", ""))
            if not inst.endswith(".qj") or ".." in inst or inst.startswith("/"):
                errors.append(f"{label}: invalid bundled.installedPath {inst!r}")

    mirrors = entry.get("mirrors")
    if isinstance(mirrors, dict):
        if "github" not in mirrors:
            errors.append(f"{label}: mirrors.github is required")
        for key, url in mirrors.items():
            if key not in ALLOWED_MIRROR_KEYS:
                errors.append(f"{label}: unknown mirror key {key!r}")
            if not str(url).startswith("https://"):
                errors.append(f"{label}: mirror {key!r} must use https://")
    elif mirrors is not None:
        errors.append(f"{label}: mirrors must be a mapping")

    return errors


def load_all_entries(src_root: Path) -> list[tuple[Path, dict[str, Any]]]:
    items: list[tuple[Path, dict[str, Any]]] = []
    if not src_root.is_dir():
        return items
    for path in sorted(src_root.rglob("*.yaml")):
        items.append((path, load_yaml_entry(path)))
    return items


def validate_src_tree(src_root: Path) -> list[str]:
    errors: list[str] = []
    seen: set[tuple[str, str]] = set()
    entries = load_all_entries(src_root)
    if not entries:
        return [f"no YAML entries found under {src_root}"]
    for path, entry in entries:
        errors.extend(validate_entry(entry, path))
        key = (str(entry.get("domain", "")), str(entry.get("id", "")))
        if key in seen:
            errors.append(f"{path}: duplicate (domain, id) {key}")
        seen.add(key)
    return errors


def build_index(src_root: Path, platform: str | None = None) -> dict[str, Any]:
    if platform is not None and platform not in ALLOWED_PLATFORMS:
        raise ValueError(f"unsupported platform {platform!r}")
    errors = validate_src_tree(src_root)
    if errors:
        raise ValueError("catalog validation failed:\n" + "\n".join(errors))
    domains: dict[str, list[dict[str, Any]]] = {d: [] for d in sorted(ALLOWED_DOMAINS)}
    for _, entry in load_all_entries(src_root):
        if platform is not None and platform not in entry["platforms"]:
            continue
        domains[entry["domain"]].append(entry)
    return {
        "schemaVersion": 1,
        "platform": platform or "all",
        "domains": {k: v for k, v in domains.items() if v},
    }


def verify_artifact_file(entry_path: Path, artifact_path: Path, fill: bool = False) -> dict[str, Any]:
    entry = load_yaml_entry(entry_path)
    actual_size = artifact_path.stat().st_size
    actual_sha = sha256_file(artifact_path)
    artifact = entry.setdefault("artifact", {})
    if fill:
        artifact["sizeBytes"] = actual_size
        artifact["sha256"] = actual_sha
        entry_path.write_text(
            yaml.safe_dump(entry, allow_unicode=True, sort_keys=False),
            encoding="utf-8",
        )
        return {"id": entry["id"], "sizeBytes": actual_size, "sha256": actual_sha, "updated": True}
    if artifact.get("sizeBytes") != actual_size:
        raise ValueError(
            f"{entry['id']}: sizeBytes mismatch (expected {artifact.get('sizeBytes')}, got {actual_size})"
        )
    if artifact.get("sha256") != actual_sha:
        raise ValueError(
            f"{entry['id']}: sha256 mismatch (expected {artifact.get('sha256')}, got {actual_sha})"
        )
    return {"id": entry["id"], "sizeBytes": actual_size, "sha256": actual_sha, "verified": True}


def parse_dicts_lock(lock_path: Path) -> list[dict[str, str]]:
    rows: list[dict[str, str]] = []
    for raw in lock_path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        tag, sep, rest = line.partition("=")
        if not sep or "-v" not in tag:
            raise ValueError(f"invalid dicts.lock line: {raw!r}")
        tag = tag.strip()
        parts = rest.split()
        if len(parts) != 2 or not SHA256_RE.fullmatch(parts[0]):
            raise ValueError(f"invalid dicts.lock integrity fields: {raw!r}")
        dict_id, version = tag.rsplit("-v", 1)
        rows.append(
            {
                "id": dict_id,
                "version": version,
                "tag": tag,
                "qjzSha256": parts[0],
                "installedPath": parts[1],
            }
        )
    return rows


def check_dicts_lock_parity(
    lock_path: Path = DEFAULT_LOCK,
    index_path: Path = DEFAULT_DICTS_INDEX,
    src_root: Path | None = DEFAULT_SRC,
) -> dict[str, Any]:
    """Cross-check bundled dicts.lock (.qjz) against catalog index.json (.yiz) and src YAML."""
    lock_rows = parse_dicts_lock(lock_path)
    index_data = json.loads(index_path.read_text(encoding="utf-8"))
    index_map = {e["id"]: e for e in index_data.get("dicts", [])}

    errors: list[str] = []
    matched: list[str] = []
    bundled_only: list[str] = []
    for row in lock_rows:
        did = row["id"]
        if did in index_map:
            idx_entry = index_map[did]
            if idx_entry.get("version") != row["version"]:
                errors.append(
                    f"{did}: version mismatch (dicts.lock={row['version']}, index.json={idx_entry.get('version')})"
                )
            else:
                matched.append(did)
        else:
            bundled_only.append(did)

    src_checked: list[str] = []
    if src_root is not None and src_root.is_dir():
        lock_map = {r["id"]: r for r in lock_rows}
        for path, entry in load_all_entries(src_root):
            if entry.get("domain") != "dicts":
                continue
            did = entry["id"]
            if did in index_map:
                idx = index_map[did]
                art = entry["artifact"]
                if (
                    entry["version"] != idx["version"]
                    or art["file"] != idx["file"]
                    or art["sizeBytes"] != idx["bytes"]
                    or art["sha256"] != idx["sha256"]
                ):
                    errors.append(f"{path}: out of sync with index.json for {did}")
            if "bundled" in entry:
                if did not in lock_map:
                    errors.append(f"{path}: bundled entry {did} missing from dicts.lock")
                else:
                    b = entry["bundled"]
                    lr = lock_map[did]
                    if (
                        b["lockTag"] != lr["tag"]
                        or b["qjzSha256"] != lr["qjzSha256"]
                        or b["installedPath"] != lr["installedPath"]
                    ):
                        errors.append(f"{path}: bundled metadata out of sync with dicts.lock for {did}")
            src_checked.append(did)

    return {
        "ok": not errors,
        "errors": errors,
        "lockCount": len(lock_rows),
        "indexCount": len(index_map),
        "matched": matched,
        "bundledOnly": bundled_only,
        "srcChecked": src_checked,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_val = sub.add_parser("validate")
    p_val.add_argument("--src", type=Path, default=DEFAULT_SRC)

    p_build = sub.add_parser("build")
    p_build.add_argument("--src", type=Path, default=DEFAULT_SRC)
    p_build.add_argument("--platform", default=None)
    p_build.add_argument("--out", default="-")

    p_ver = sub.add_parser("verify-file")
    p_ver.add_argument("entry", type=Path)
    p_ver.add_argument("artifact", type=Path)
    p_ver.add_argument("--fill", action="store_true")

    p_lock = sub.add_parser("check-dicts-lock")
    p_lock.add_argument("--lock", type=Path, default=DEFAULT_LOCK)
    p_lock.add_argument("--index", type=Path, default=DEFAULT_DICTS_INDEX)
    p_lock.add_argument("--src", type=Path, default=DEFAULT_SRC)

    args = parser.parse_args(argv)
    if args.cmd == "validate":
        errs = validate_src_tree(args.src)
        if errs:
            for e in errs:
                print(f"ERROR: {e}", file=sys.stderr)
            return 1
        print(f"OK: validated {len(load_all_entries(args.src))} catalog YAML entries under {args.src}")
        return 0
    if args.cmd == "build":
        payload = json.dumps(build_index(args.src, args.platform), ensure_ascii=False, indent=2) + "\n"
        if args.out == "-":
            sys.stdout.write(payload)
        else:
            out_path = Path(args.out)
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(payload, encoding="utf-8")
        return 0
    if args.cmd == "verify-file":
        result = verify_artifact_file(args.entry, args.artifact, fill=args.fill)
        print(json.dumps(result, ensure_ascii=False))
        return 0
    if args.cmd == "check-dicts-lock":
        report = check_dicts_lock_parity(args.lock, args.index, args.src)
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0 if report["ok"] else 1
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
