#!/usr/bin/env python3
"""核对七个模型。默认只检查，--publish 发布变更并刷新内置索引和锁文件。"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import zipfile
from datetime import datetime, timezone
from pathlib import Path

from sync_zhiyi_assets import ngram
from upstream_assets import (
    download_archive, fetch_json, safe_name, sha256_file, upload_once, verify_manifest,
)

REPO_ROOT = Path(__file__).resolve().parent.parent
INDEX_PATH = REPO_ROOT / "assets" / "catalog" / "models" / "index.json"
BUILTIN_PATH = REPO_ROOT / "apps" / "settings" / "src" / "jobs" / "model_index" / "builtin.json"
LOCK_PATH = REPO_ROOT / "assets" / "catalog" / "models" / "upstream-lock.json"

QINGJIAN_INDEX_URL = "https://raw.githubusercontent.com/qingjian-team/qingjian-models/main/index.json"
QJ_BASE = "https://github.com/qingjian-team/qingjian-models/releases/download"
HEX64_RE = re.compile(r"^[0-9a-f]{64}$")

def download_stream(url: str, dest: Path, size: int) -> None:
    req = urllib.request.Request(url, headers={"User-Agent": "YiIME-ModelSync/1.0"})
    with urllib.request.urlopen(req, timeout=120) as resp, dest.open("wb") as out:
        while chunk := resp.read(1024 * 1024):
            if out.tell() + len(chunk) > size:
                raise ValueError("oversized Hugging Face download")
            out.write(chunk)


def safe_extract_tar(archive: Path, out_dir: Path) -> None:
    total = 0
    with tarfile.open(archive, "r:*") as tf:
        for index, member in enumerate(tf):
            total += member.size
            if index >= 4096 or total > 2**31:
                raise ValueError("archive exceeds model limits")
            if not (member.isfile() or member.isdir()):
                raise ValueError(f"unsupported entry in tar: {member.name}")
            if not (out_dir / member.name).resolve().is_relative_to(out_dir.resolve()):
                raise ValueError(f"path traversal detected in tar: {member.name}")
        tf.extractall(out_dir, filter="data")


def validate_safetensors(path: Path) -> None:
    with path.open("rb") as stream:
        size = int.from_bytes(stream.read(8), "little")
        if not 2 <= size <= min(16 * 1024**2, path.stat().st_size - 9):
            raise ValueError(f"invalid safetensors header length: {path}")
        header = json.loads(stream.read(size))
    if not isinstance(header, dict) or not header.keys() - {"__metadata__"}:
        raise ValueError(f"missing tensors in {path}")
    for key, value in header.items():
        if key != "__metadata__":
            start, end = value["data_offsets"]
            if not 0 <= start <= end <= path.stat().st_size - 8 - size:
                raise ValueError(f"invalid tensor offsets in {path}")


def validate_model_tree(model_dir: Path, engine: str) -> None:
    if engine == "zhiyi":
        validate_safetensors(model_dir / "model.safetensors")
        for name in ("config.json", "tokenizer.json", "unified_vocab.json"):
            if not json.loads((model_dir / name).read_bytes()):
                raise ValueError(f"empty zhiyi file: {name}")
    elif engine == "hanzhang":
        qjm, = model_dir.glob("*.qjm")
        with qjm.open("rb") as stream:
            if qjm.stat().st_size < 1024 or stream.read(10) != b"QINGJIAN\x01\x00":
                raise ValueError("invalid hanzhang .qjm header")
    else:
        raise ValueError(f"unexpected archive engine: {engine}")


def pack_stored_zip(src_dir: Path, zip_path: Path, model_id: str) -> None:
    """Create a deterministic Stored-Zip (ZIP_STORED) for fast zero-CPU unpack."""
    files = sorted(p for p in src_dir.rglob("*") if p.is_file() and not p.name.startswith("."))
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_STORED) as zf:
        for f in files:
            arcname = f"{safe_name(model_id)}/{f.relative_to(src_dir).as_posix()}"
            info = zipfile.ZipInfo(arcname, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_STORED
            zf.writestr(info, f.read_bytes())


def check_contract() -> int:
    errors: list[str] = []
    if not INDEX_PATH.is_file():
        errors.append(f"missing {INDEX_PATH}")
    if not BUILTIN_PATH.is_file():
        errors.append(f"missing {BUILTIN_PATH}")
    if not LOCK_PATH.is_file():
        errors.append(f"missing {LOCK_PATH}")
    if errors:
        for e in errors:
            print(f"[ERROR] {e}", file=sys.stderr)
        return 1

    raw_index = INDEX_PATH.read_bytes()
    raw_builtin = BUILTIN_PATH.read_bytes()
    if raw_index != raw_builtin:
        errors.append("assets/catalog/models/index.json and apps/settings/src/jobs/model_index/builtin.json are NOT byte-for-byte identical")

    data = json.loads(raw_index.decode("utf-8"))
    lock = json.loads(LOCK_PATH.read_text(encoding="utf-8"))
    if data.get("format") != 1:
        errors.append(f"index.json format must be 1, got {data.get('format')!r}")
    if data.get("repository") != "https://github.com/Peng52050/YiIME":
        errors.append(f"unexpected repository: {data.get('repository')!r}")
    if data.get("release_base_url") != "https://github.com/Peng52050/YiIME/releases/download":
        errors.append(f"unexpected release_base_url: {data.get('release_base_url')!r}")

    models = data.get("models", [])
    if not models:
        errors.append("models list is empty")

    seen_ids: set[str] = set()
    for m in models:
        mid = m.get("id", "")
        if not mid or mid in seen_ids:
            errors.append(f"invalid or duplicate model id: {mid!r}")
        seen_ids.add(mid)
        if not m.get("license"):
            errors.append(f"model {mid} missing license")
        if not m.get("version"):
            errors.append(f"model {mid} missing version")
        variants = m.get("variants", [])
        if not variants:
            errors.append(f"model {mid} has no variants")
        for v in variants:
            tag = v.get("tag", "")
            fname = v.get("file", "")
            sha = v.get("sha256", "")
            b = v.get("bytes", 0)
            if not tag or not fname:
                errors.append(f"model {mid} variant missing tag or file")
            if not HEX64_RE.match(sha):
                errors.append(f"model {mid} variant invalid sha256: {sha!r}")
            if not isinstance(b, int) or b <= 0:
                errors.append(f"model {mid} variant invalid bytes: {b!r}")
            if v.get("runtime") == "onnx":
                errors.append(f"model {mid} contains deprecated onnx variant")
            if mid in lock.get("models", {}):
                lm = lock["models"][mid]
                if (lm.get("sha256"), lm.get("file"), lm.get("version"), lm.get("bytes"), lm.get("release_tag")) != (
                        sha, fname, m.get("version"), b, tag):
                    errors.append(f"upstream-lock.json mismatch for {mid}")
            else:
                errors.append(f"model {mid} missing from upstream-lock.json")

        for ext_url in m.get("external_urls", []):
            if not ext_url.startswith("https://") or ext_url.endswith("/releases"):
                errors.append(f"model {mid} invalid non-direct external_url: {ext_url!r}")

    if seen_ids != set(lock["models"]) or len(seen_ids) != 7:
        errors.append("expected all seven locked model IDs")
    if errors:
        for e in errors:
            print(f"[ERROR] {e}", file=sys.stderr)
        return 1

    print(f"[OK] Contract passed: {len(models)} models synced across index.json, builtin.json, and upstream-lock.json.")
    return 0


def inspect_updates(lock, target, force):
    models = lock["models"]
    if target != "all" and target not in models:
        raise ValueError(f"Unknown model: {target!r}")
    qj = None
    for mid, meta in models.items():
        if target not in ("all", mid):
            continue
        if meta["source"] == "zhiyi-deps":
            _, digest = ngram(fetch_json(meta["deps_url"]))
            if digest != meta["ngram_sha256"]:
                raise ValueError("知意 zh.ngram 已变化，须复核许可、转换及兼容性后更新基线；保留章句 .yim")
            print("[OK] zh.ngram unchanged (watch only)")
        elif meta["source"] == "qingjian-models":
            if qj is None:
                qj = {m["id"]: m for m in fetch_json(QINGJIAN_INDEX_URL)["models"]}
            item = qj[mid]
            catalog = json.loads(INDEX_PATH.read_bytes())["models"]
            if item["license"] != next(m["license"] for m in catalog if m["id"] == mid):
                raise ValueError(f"{mid}: upstream license changed, review required")
            version = safe_name(item["version"])
            candle = next(v for v in item["variants"] if v["runtime"] == "candle")
            base = f"{QJ_BASE}/{safe_name(candle['tag'])}"
            manifest = fetch_json(f"{base}/manifest.json")
            verify_manifest(manifest, "model", mid.replace("-", "/", 1), version, candle["tag"])
            if manifest["archive"]["bytes"] != candle["bytes"]:
                raise ValueError(f"{mid}: archive length differs from index")
            if version == meta["version"] and manifest["archive"]["sha256"] != meta["archive_sha256"]:
                raise ValueError(f"{mid}: upstream changed same-version archive")
            if force or version != meta["version"]:
                yield mid, version, base, manifest
        elif meta["source"] == "huggingface":
            repo = meta["hf_repo"]
            info = fetch_json(f"https://huggingface.co/api/models/{repo}?blobs=true")
            filename = meta["filename"]
            lfs = next(s["lfs"] for s in info["siblings"] if s["rfilename"] == filename)
            if not HEX64_RE.fullmatch(lfs["sha256"]) or not 0 < lfs["size"] <= 2**30:
                raise ValueError(f"{mid}: invalid LFS metadata")
            if force or lfs["sha256"] != meta["sha256"]:
                url = f"https://huggingface.co/{repo}/resolve/{safe_name(info['sha'])}/{filename}"
                version = safe_name(info["lastModified"][:10])
                yield mid, version, url, lfs
        else:
            raise ValueError(f"{mid}: unknown source")


def publish_updates(updates, index, lock):
    if not updates:
        print("[OK] no changes")
        return
    models = {m["id"]: m for m in index["models"]}
    tag = "assets-models-v1"
    with tempfile.TemporaryDirectory(prefix="yiime-sync-") as tmp:
        work = Path(tmp)
        files = []
        for mid, version, url, source in updates:
            entry = lock["models"][mid]
            model = models[mid]
            if entry["release_tag"] != tag:
                raise ValueError(f"{mid}: unexpected channel")
            if entry["source"] == "huggingface":
                asset = work / f"{mid}-{source['sha256'][:12]}-v{version}.safetensors"
                download_stream(url, asset, source["size"])
                if sha256_file(asset) != source["sha256"] or asset.stat().st_size != source["size"]:
                    raise ValueError(f"{mid}: LFS hash or size mismatch")
                validate_safetensors(asset)
                model["external_urls"] = [url]
            else:
                archive = work / f"{mid}.tar.gz"
                download_archive(url, source, archive)
                dest = work / mid
                safe_extract_tar(archive, dest)
                root = dest / source["model"]
                validate_model_tree(root, model["engine"])
                asset = work / f"{mid}-{version}.zip"
                pack_stored_zip(root, asset, mid)
                if version == entry["version"] and sha256_file(asset) != entry["sha256"]:
                    # 早期包保留构建机时间戳；重打包走新文件名，旧链接保持可用。
                    asset = asset.rename(work / f"{mid}-{sha256_file(asset)[:12]}-{version}.zip")
                entry["archive_sha256"] = source["archive"]["sha256"]
            if asset.name != entry["file"]:
                entry["previous_file"] = entry["file"]
            variant = dict(file=asset.name, bytes=asset.stat().st_size, sha256=sha256_file(asset))
            model["version"] = version
            model["variants"][0].update(variant)
            entry.update(variant, version=version)
            files.append(asset)

        lock["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%d")
        encoded = (json.dumps(index, ensure_ascii=False, indent=2) + "\n").encode()
        for path in (INDEX_PATH, BUILTIN_PATH):
            path.write_bytes(encoded)
        LOCK_PATH.write_text(json.dumps(lock, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        if check_contract():
            raise ValueError("refuse to upload invalid catalog")
        upload_once(tag, files)
        sums = work / "SHA256SUMS"
        sums.write_text("".join(sorted(
            f"{m['sha256']}  {m['file']}\n" for m in lock["models"].values() if m["release_tag"] == tag
        )), encoding="utf-8")
        subprocess.run(["gh", "release", "upload", tag, str(sums), "--clobber"], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check-contract", action="store_true")
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--publish", action="store_true")
    parser.add_argument("--model-id", default="all")
    parser.add_argument("--force", action="store_true")
    args = parser.parse_args()
    status = check_contract()
    if status or args.check_contract:
        return status
    lock = json.loads(LOCK_PATH.read_bytes())
    updates = list(inspect_updates(lock, args.model_id, args.force))
    for mid, version, _, _ in updates:
        print(f"[UPDATE] {mid}: {lock['models'][mid]['version']} -> {version}")
    if args.publish:
        publish_updates(updates, json.loads(INDEX_PATH.read_bytes()), lock)
    else:
        print(f"[OK] dry run: {len(updates)} pending")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
