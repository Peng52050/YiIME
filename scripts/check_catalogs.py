"""同步提交与 PR 共用的离线校验。"""
import json
from pathlib import Path

from sync_models import check_contract
from upstream_assets import sha256_file


def main():
    if check_contract():
        raise SystemExit(1)
    root = Path("assets/catalog")
    for domain in ("models", "dicts", "schemes", "themes"):
        catalog = json.loads((root / domain / "index.json").read_bytes())
        entries = catalog[domain]
        if catalog["format"] != 1 or len(entries) != len({e["id"] for e in entries}):
            raise ValueError(f"{domain}: invalid format or duplicate ID")
        if domain == "dicts":
            builtin = json.loads(Path("crates/yiime-download/src/dicts/builtin.json").read_bytes())
            if entries != builtin["dicts"]:
                raise ValueError("outdated built-in dictionary catalog")
        for entry in entries:
            if not entry.get("license"):
                raise ValueError(f"missing license: {entry['id']}")
            if raw := entry.get("raw_path"):
                path = Path(raw)
                if (path.parent not in (Path("assets/dicts"), Path("assets/glossaries"))
                        or path.is_symlink() or path.name != entry["file"]
                        or path.stat().st_size != entry["bytes"] or sha256_file(path) != entry["sha256"]):
                    raise ValueError(f"invalid raw_path: {raw}")
    if json.loads((root / "releases.json").read_bytes())["schema_version"] != 1:
        raise ValueError("invalid releases.json")


if __name__ == "__main__":
    main()
