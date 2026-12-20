#!/usr/bin/env python3
"""Check dd1000001000/zhiyi_ime upstream releases & deps.lock.json, compare against
assets/catalog/upstream-lock.json, convert changed dict/ngram sources when converter
tooling is available, upload to Release `assets-core-v1`, and refresh catalog JSONs.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import sqlite3
import subprocess
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "assets" / "catalog"
LOCK_PATH = CATALOG / "upstream-lock.json"
DICTS_INDEX = CATALOG / "dicts" / "index.json"
MODELS_INDEX = CATALOG / "models" / "index.json"

ZHIYI_ATOM = "https://github.com/dd1000001000/zhiyi_ime/releases.atom"
ZHIYI_RAW = "https://raw.githubusercontent.com/dd1000001000/zhiyi_ime"
RELEASE_TAG = "assets-core-v1"
UA = "YiIME-Upstream-Sync/1.0"


def fetch_bytes(url: str, timeout: int = 30) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def latest_zhiyi_tag() -> str:
    xml = fetch_bytes(ZHIYI_ATOM).decode("utf-8", errors="replace")
    tags = re.findall(r"/dd1000001000/zhiyi_ime/releases/tag/([^\"'<>\s?#]+)", xml)
    if not tags:
        raise RuntimeError("No release tag found in zhiyi_ime releases.atom")
    return tags[0]


def fetch_deps_lock(tag: str) -> dict:
    url = f"{ZHIYI_RAW}/{tag}/scripts/deps.lock.json"
    return json.loads(fetch_bytes(url).decode("utf-8"))


def export_sqlite_dict_to_tsv(zip_bytes: bytes, out_tsv: Path) -> int:
    count = 0
    with tempfile.TemporaryDirectory() as td:
        zpath = Path(td) / "pinyin.dict.db.zip"
        zpath.write_bytes(zip_bytes)
        with zipfile.ZipFile(zpath, "r") as zf:
            member = zf.infolist()[0]
            db_path = Path(td) / "pinyin.dict.db"
            db_path.write_bytes(zf.read(member))
        con = sqlite3.connect(db_path)
        try:
            with out_tsv.open("w", encoding="utf-8", newline="\n") as out:
                for text, syllable_ids, freq in con.execute(
                    "SELECT text, syllable_ids, frequency FROM dict WHERE text != '' AND syllable_ids != ''"
                ):
                    syls = syllable_ids.replace(":", " ").strip()
                    if syls:
                        out.write(f"{text}\t{syls}\t{int(freq or 0)}\n")
                        count += 1
        finally:
            con.close()
    return count


def main() -> None:
    force = os.environ.get("FORCE_SYNC", "false").lower() == "true"
    tag = latest_zhiyi_tag()
    lock_data = fetch_deps_lock(tag)
    prev = json.loads(LOCK_PATH.read_text(encoding="utf-8")) if LOCK_PATH.exists() else {}

    ngram_item = next((i for i in lock_data.get("items", []) if i.get("name") == "ngram"), None)
    laya_item = next((i for i in lock_data.get("items", []) if i.get("name") == "laya-model"), None)
    ngram_sha = (
        ngram_item.get("extract", [{}])[0].get("sha256")
        if ngram_item and ngram_item.get("extract")
        else None
    )
    ngram_url = ngram_item.get("url") if ngram_item else None
    laya_base = laya_item.get("url_base") if laya_item else None
    dict_url = f"{ZHIYI_RAW}/{tag}/data/pinyin.dict.db.zip"

    if not force and prev.get("zhiyi_tag") == tag and prev.get("ngram_sha256") == ngram_sha:
        print(f"Already synced with zhiyi_ime {tag} (ngram={ngram_sha}); nothing to do.")
        return

    print(f"Detected upstream zhiyi_ime {tag} (prev={prev.get('zhiyi_tag')})")
    new_lock = {
        "zhiyi_repo": "https://github.com/dd1000001000/zhiyi_ime",
        "zhiyi_tag": tag,
        "dict_url": dict_url,
        "ngram_url": ngram_url,
        "ngram_sha256": ngram_sha,
        "laya_url_base": laya_base,
    }
    LOCK_PATH.parent.mkdir(parents=True, exist_ok=True)
    LOCK_PATH.write_text(json.dumps(new_lock, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    # Update upstream metadata in models/index.json and dicts/index.json (仅在直链可达时更新，防止上游 404 覆盖可用镜像)
    if MODELS_INDEX.exists() and laya_base:
        laya_ok = False
        try:
            req = urllib.request.Request(laya_base + "laya.feather.onnx", headers={"User-Agent": UA, "Range": "bytes=0-0"})
            with urllib.request.urlopen(req, timeout=10) as r:
                laya_ok = r.status in (200, 206)
        except Exception:
            laya_ok = False
        mi = json.loads(MODELS_INDEX.read_text(encoding="utf-8"))
        for m in mi.get("models", []):
            if m.get("id") == "zhen-feather-1212":
                if laya_ok:
                    m["external_urls"] = [laya_base]
                m["version"] = tag.lstrip("vV")
        MODELS_INDEX.write_text(json.dumps(mi, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    # Optional conversion + upload when dict-convert binary is built in CI
    dict_convert = ROOT / "target" / "release" / "dict-convert"
    if os.environ.get("GH_TOKEN") and dict_convert.is_file():
        with tempfile.TemporaryDirectory() as td:
            tsv_path = Path(td) / "general.tsv"
            yi_path = Path(td) / f"general-{tag}.yi"
            n_rows = export_sqlite_dict_to_tsv(fetch_bytes(dict_url, timeout=120), tsv_path)
            print(f"Exported {n_rows} rows from {dict_url}")
            subprocess.run([str(dict_convert), str(tsv_path), str(yi_path)], check=True)
            subprocess.run(
                ["gh", "release", "upload", RELEASE_TAG, str(yi_path), "--clobber"],
                check=True,
            )
            di = json.loads(DICTS_INDEX.read_text(encoding="utf-8"))
            for d in di.get("dicts", []):
                if d.get("id") == "general":
                    d["version"] = tag.lstrip("vV")
                    d["file"] = yi_path.name
                    d["bytes"] = yi_path.stat().st_size
                    d["sha256"] = sha256_file(yi_path)
            DICTS_INDEX.write_text(json.dumps(di, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    else:
        print("Updated upstream-lock.json & catalog URLs (skipped binary upload: dict-convert or GH_TOKEN absent).")


if __name__ == "__main__":
    main()
