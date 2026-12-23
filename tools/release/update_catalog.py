"""从已校验草稿摘取本次稳定版，保留主分支历史版本与原有下载字段。"""
import json
from pathlib import Path
import re
import sys

from releases_json import semver_key


def merge(catalog, draft, tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError("only stable software tags can update this catalog")
    if catalog["schema_version"] != 1 or draft["schema_version"] != 1:
        raise ValueError("unexpected release schema")
    version = tag[1:]
    if any(semver_key(row["version"]) >= semver_key(version) for row in catalog["releases"]):
        raise ValueError("refusing to replace an existing or newer release")
    matches = [row for row in draft["releases"] if row["version"] == version
               and row["channel"] == "stable" and row["assets"]
               and all(f"/releases/download/{tag}/" in a["url"] for a in row["assets"])]
    if len(matches) != 1:
        raise ValueError("expected one stable draft matching the tag")
    release = matches[0]
    windows = set()
    for asset in release["assets"]:
        filename = asset["file"]
        if not re.fullmatch("[0-9a-f]{64}", asset["sha256"]) or asset["size"] <= 0:
            raise ValueError(f"missing integrity metadata: {filename}")
        asset.update(name=filename, bytes=asset["size"], tag=tag)
        if asset["platform"] == "windows":
            if "UNSIGNED" in filename:
                raise ValueError("QA files cannot enter a stable catalog")
            if filename.endswith("-portable-lite.zip"):
                asset["variant"] = "portable-lite"
            elif filename.endswith("-portable.zip"):
                asset["variant"] = "portable"
            else:
                asset["variant"] = "setup"
            windows.add(asset["variant"])
    if not {"portable", "portable-lite"} <= windows:
        raise ValueError("both Windows portable variants are required")
    return {**catalog, "releases": [release, *catalog["releases"]]}


if __name__ == "__main__":
    catalog, draft = map(Path, sys.argv[1:3])
    result = merge(json.loads(catalog.read_bytes()), json.loads(draft.read_bytes()), sys.argv[3])
    catalog.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
