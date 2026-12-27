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
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", release.get("date", "")):
        raise ValueError(f"missing or invalid release date for {version}")
    repo = draft.get("repository") or catalog.get("repository")
    windows = set()
    for asset in release["assets"]:
        filename = asset["file"]
        expected_url = (
            f"https://github.com/{repo}/releases/download/{tag}/{filename}"
            if repo
            else None
        )
        url = asset.get("url", "")
        if not url.startswith("https://github.com/") or not url.endswith(f"/releases/download/{tag}/{filename}"):
            raise ValueError(f"invalid asset download url: {filename} -> {url}")
        if expected_url and url != expected_url:
            raise ValueError(f"asset url does not match repository {repo}: {url}")
        if not asset.get("cpu"):
            raise ValueError(f"missing asset cpu field (required by yiime-update): {filename}")
        if not re.fullmatch("[0-9a-f]{64}", asset["sha256"]) or asset["size"] <= 0:
            raise ValueError(f"missing integrity metadata: {filename}")
        asset.update(name=filename, bytes=asset["size"], tag=tag)
        if "UNSIGNED" in filename:
            raise ValueError("QA files cannot enter a stable catalog")
        if asset["platform"] == "windows":
            if asset["cpu"] != "x86_64":
                raise ValueError(f"unexpected Windows asset cpu: {asset['cpu']}")
            if filename.endswith("-portable-lite.zip"):
                asset["variant"] = "portable-lite"
            elif filename.endswith("-portable.zip"):
                asset["variant"] = "portable"
            else:
                asset["variant"] = "setup"
            windows.add(asset["variant"])
        elif asset["platform"] == "macos":
            asset["variant"] = "pkg-lite" if filename.endswith("-lite.pkg") else "pkg"
        elif asset["platform"] == "android":
            asset["variant"] = "aab" if filename.endswith(".aab") else "apk"
    if not {"portable", "portable-lite"} <= windows:
        raise ValueError("both Windows portable variants are required")
    from datetime import datetime, timezone
    return {
        **catalog,
        "latest": tag.lstrip("v"),
        "generated": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "releases": [release, *catalog["releases"]],
    }


if __name__ == "__main__":
    catalog, draft = map(Path, sys.argv[1:3])
    result = merge(json.loads(catalog.read_bytes()), json.loads(draft.read_bytes()), sys.argv[3])
    catalog.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
