"""同步提交与 PR 共用的离线校验。--github 同时核对 Release 附件元数据。"""
import argparse
import json
from pathlib import Path
import re
import subprocess

from sync_models import check_contract
from upstream_assets import safe_name, sha256_file


def release(tag):
    endpoint = "repos/{owner}/{repo}/releases/" + ("latest" if tag == "latest" else f"tags/{safe_name(tag)}")
    return json.loads(subprocess.check_output(["gh", "api", endpoint]))


def verify_github(assets, software):
    latest = release("latest")["tag_name"]
    if not re.fullmatch(r"v\d+\.\d+\.\d+", latest) or latest != "v" + software["version"]:
        raise ValueError(f"latest release and software index differ: {latest}")
    files = {}
    for entry in [*assets, *software["assets"]]:
        tag = entry["tag"]
        filename = entry.get("file") or entry["name"]
        if tag not in files:
            data = release(tag)
            if data["draft"] or data["tag_name"] != tag:
                raise ValueError(f"unexpected release for {tag}")
            files[tag] = {a["name"]: a for a in data["assets"]}
        remote = files[tag][filename]
        if remote["size"] != entry["bytes"] or remote["digest"] != "sha256:" + entry["sha256"]:
            raise ValueError(f"GitHub size/digest mismatch: {tag}/{filename}")
        print(f"[OK] {tag}/{filename}")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--github", action="store_true")
    args = cli.parse_args()
    if check_contract():
        raise SystemExit(1)
    root = Path("assets/catalog")
    assets = []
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
            if not entry.get("license") or not entry.get("author"):
                raise ValueError(f"missing license or attribution: {entry['id']}")
            if domain in {"models", "dicts"}:
                assets.extend(entry.get("variants", [entry]))
            if raw := entry.get("raw_path"):
                path = Path(raw)
                if (path.parent not in (Path("assets/dicts"), Path("assets/glossaries"))
                        or path.is_symlink() or path.name != entry["file"]
                        or path.stat().st_size != entry["bytes"] or sha256_file(path) != entry["sha256"]):
                    raise ValueError(f"invalid raw_path: {raw}")
    software = json.loads((root / "releases.json").read_bytes())
    if software["schema_version"] != 1:
        raise ValueError("invalid releases.json")
    if args.github:
        verify_github(assets, software["releases"][0])


if __name__ == "__main__":
    main()
