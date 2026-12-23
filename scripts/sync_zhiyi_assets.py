#!/usr/bin/env python3
"""记录知意正式版的来源信息，不用 SQLite/ONNX/zh.ngram 改写 YiIME 运行时目录。"""
import argparse
import json
import os
import subprocess
from pathlib import Path

from upstream_assets import fetch_json, safe_name

LOCK = Path("assets/catalog/upstream-lock.json")
RAW = "https://raw.githubusercontent.com/dd1000001000/zhiyi_ime"


def ngram(deps):
    entry = next(i for i in deps["items"] if i["name"] == "ngram")
    asset = next(i for i in entry["extract"] if i["member"] == "zh.ngram")
    return entry["url"], asset["sha256"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    endpoint = "repos/dd1000001000/zhiyi_ime/releases/latest"
    if os.environ.get("GH_TOKEN"):
        release = json.loads(subprocess.check_output(["gh", "api", endpoint]))
    else:
        release = fetch_json(f"https://api.github.com/{endpoint}")
    tag = safe_name(release["tag_name"])
    url, digest = ngram(fetch_json(f"{RAW}/{tag}/scripts/deps.lock.json"))
    metadata = {
        "zhiyi_repo": "https://github.com/dd1000001000/zhiyi_ime",
        "zhiyi_tag": tag,
        "dict_url": f"{RAW}/{tag}/data/pinyin.dict.db.zip",
        "ngram_url": url,
        "ngram_sha256": digest,
    }
    if metadata != json.loads(LOCK.read_bytes()):
        print(f"::notice::知意来源信息有变化 ({tag})，需独立核对格式和许可")
        if not args.dry_run:
            LOCK.write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    else:
        print(f"[OK] {tag}")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"::error::Zhiyi metadata check failed: {exc!r}")
        raise
