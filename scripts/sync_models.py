#!/usr/bin/env python3
"""Full-auto upstream model sync & contract checker for Peng52050/YiIME.

Supports:
  --check-contract  Validate assets/catalog/models/index.json, builtin.json byte-equality,
                    and upstream-lock.json consistency (offline, zero network).
  --dry-run         Check upstream manifests for version/SHA-256 drift without downloading or uploading.
  --model-id ID     Filter to a single model id (default: all).
  --force           Force repack/republish even if upstream version matches upstream-lock.json.
  --publish         Download changed models, verify SHA-256 & required files, repack into single
                    Stored-Zip archives (<id>-<version>.zip), upload to Release (--latest=false),
                    prune N-2 old assets (keeping N-1 rollback window), and atomically update
                    index.json / builtin.json / upstream-lock.json.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request
import zipfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
INDEX_PATH = REPO_ROOT / "assets" / "catalog" / "models" / "index.json"
BUILTIN_PATH = REPO_ROOT / "apps" / "settings" / "src" / "jobs" / "model_index" / "builtin.json"
LOCK_PATH = REPO_ROOT / "assets" / "catalog" / "models" / "upstream-lock.json"

QINGJIAN_INDEX_URL = "https://gitee.com/qingjian-team/qingjian-models/raw/main/index.json"
ZHIYI_DEPS_URL = "https://raw.githubusercontent.com/dd1000001000/zhiyi_ime/main/scripts/deps.lock.json"
ZHIYI_MODELS_RELEASES_API = "https://api.github.com/repos/dd1000001000/zhiyi_models/releases?per_page=20"
HEX64_RE = re.compile(r"^[0-9a-f]{64}$")

REQUIRED_FILES_BY_ENGINE = {
    "zhiyi": ("model.safetensors", "config.json", "tokenizer.json", "unified_vocab.json"),
    "hanzhang": (),  # checked via .qjm extension
    "msime": (),     # single self-describing sentence-model.safetensors
    "static_lm": (),  # checked via .yim header magic
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def fetch_json(url: str, timeout: int = 30) -> Any:
    req = urllib.request.Request(url, headers={"User-Agent": "YiIME-ModelSync/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_stream(url: str, dest: Path, timeout: int = 120) -> None:
    req = urllib.request.Request(url, headers={"User-Agent": "YiIME-ModelSync/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as resp, dest.open("wb") as out:
        shutil.copyfileobj(resp, out, length=1024 * 1024)


def safe_extract_tar(archive: Path, out_dir: Path) -> None:
    out_real = out_dir.resolve()
    with tarfile.open(archive, "r:*") as tf:
        for member in tf.getmembers():
            if member.issym() or member.islnk():
                raise ValueError(f"unsafe symlink/hardlink in tar: {member.name}")
            target = (out_dir / member.name).resolve()
            if not str(target).startswith(str(out_real) + os.sep) and target != out_real:
                raise ValueError(f"path traversal detected in tar: {member.name}")
        tf.extractall(out_dir)


def safe_extract_zip(archive: Path, out_dir: Path) -> None:
    out_real = out_dir.resolve()
    with zipfile.ZipFile(archive, "r") as zf:
        for info in zf.infolist():
            mode = (info.external_attr >> 16) & 0o170000
            if mode == 0o120000:
                raise ValueError(f"unsafe symlink in zip: {info.filename}")
            target = (out_dir / info.filename).resolve()
            if not str(target).startswith(str(out_real) + os.sep) and target != out_real:
                raise ValueError(f"path traversal detected in zip: {info.filename}")
        zf.extractall(out_dir)


def validate_safetensors(path: Path) -> None:
    """校验 .safetensors 头部：下回来的不是 HTML 报错页、头长度与张量偏移都得对得上。"""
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
        for req in REQUIRED_FILES_BY_ENGINE["zhiyi"]:
            hits = list(model_dir.rglob(req))
            if not hits or hits[0].stat().st_size == 0:
                raise ValueError(f"missing required zhiyi file: {req}")
        for weights in model_dir.rglob("*.safetensors"):
            validate_safetensors(weights)
    elif engine == "hanzhang":
        qjms = list(model_dir.rglob("*.qjm"))
        if not qjms or qjms[0].stat().st_size < 1024:
            raise ValueError("missing valid .qjm file for hanzhang model")
    elif engine == "static_lm":
        if not model_dir.is_file() or model_dir.stat().st_size < 1024 * 1024:
            raise ValueError("invalid static_lm .yim file size")
        with model_dir.open("rb") as fh:
            magic = fh.read(8)
        if not (magic.startswith(b"YIMA") or magic.startswith(b"YIM\x00") or magic == b"QINGJIAN"):
            raise ValueError(f"invalid static_lm .yim magic: {magic!r}")


def pack_stored_zip(src_dir: Path, zip_path: Path) -> None:
    """Create a deterministic Stored-Zip (ZIP_STORED) for fast zero-CPU unpack."""
    files = sorted(p for p in src_dir.rglob("*") if p.is_file() and not p.name.startswith("."))
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_STORED) as zf:
        for f in files:
            arcname = f.relative_to(src_dir).as_posix()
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
            wsha = v.get("weights_sha256")
            if wsha is not None and not HEX64_RE.match(str(wsha).lower()):
                errors.append(f"model {mid} variant invalid weights_sha256: {wsha!r}")
            if v.get("runtime") == "onnx":
                errors.append(f"model {mid} contains deprecated onnx variant")
            if mid in lock.get("models", {}):
                lm = lock["models"][mid]
                if lm.get("sha256") != sha or lm.get("file") != fname or lm.get("version") != m.get("version"):
                    errors.append(f"upstream-lock.json mismatch for {mid}")
            else:
                errors.append(f"model {mid} missing from upstream-lock.json")

        for ext_url in m.get("external_urls", []):
            if not ext_url.startswith("https://") or ext_url.endswith("/releases"):
                errors.append(f"model {mid} invalid non-direct external_url: {ext_url!r}")

    if errors:
        for e in errors:
            print(f"[ERROR] {e}", file=sys.stderr)
        return 1

    print(f"[OK] Contract passed: {len(models)} models synced across index.json, builtin.json, and upstream-lock.json.")
    return 0


def inspect_qingjian_updates(
    lock: dict[str, Any], target_id: str, force: bool, failed_sources: list[str] | None = None
) -> list[dict[str, Any]]:
    if target_id != "all" and target_id not in lock.get("models", {}):
        raise ValueError(f"Unknown model: {target_id!r}")
    updates: list[dict[str, Any]] = []
    try:
        qj_index = fetch_json(QINGJIAN_INDEX_URL)
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
        msg = f"qingjian-models ({QINGJIAN_INDEX_URL}): {exc}"
        print(f"[ERROR] Failed to fetch {msg}", file=sys.stderr)
        if failed_sources is not None:
            failed_sources.append(msg)
        return updates

    for item in qj_index.get("models", []):
        mid = item.get("id")
        if mid not in lock.get("models", {}):
            continue
        if target_id != "all" and mid != target_id:
            continue
        if lock["models"][mid].get("source") != "qingjian-models":
            continue
        version = str(item.get("version", "")).strip()
        locked_ver = str(lock["models"][mid].get("version", "")).strip()
        if version and (force or version != locked_ver):
            updates.append({"id": mid, "source": "qingjian-models", "version": version, "entry": item})
    return updates


def inspect_huggingface_updates(
    lock: dict[str, Any], target_id: str, force: bool, failed_sources: list[str] | None = None
) -> list[dict[str, Any]]:
    updates: list[dict[str, Any]] = []
    for mid, meta in lock.get("models", {}).items():
        if meta.get("source") != "huggingface":
            continue
        if target_id != "all" and mid != target_id:
            continue
        hf_repo = meta.get("hf_repo", "")
        filename = meta.get("filename", "sentence-model.safetensors")
        if not hf_repo:
            continue
        api_url = f"https://huggingface.co/api/models/{hf_repo}?blobs=true"
        try:
            info = fetch_json(api_url)
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
            msg = f"huggingface:{hf_repo}: {exc}"
            print(f"[ERROR] Failed to fetch {msg}", file=sys.stderr)
            if failed_sources is not None:
                failed_sources.append(msg)
            continue
        sibling = next((s for s in info.get("siblings", []) if s.get("rfilename") == filename), None)
        if not sibling:
            print(f"[WARN] {hf_repo} missing {filename}", file=sys.stderr)
            continue
        lfs = sibling.get("lfs") or {}
        remote_sha = str(lfs.get("sha256", "")).lower()
        remote_size = int(lfs.get("size") or sibling.get("size") or 0)
        locked_sha = str(meta.get("sha256", "")).lower()
        if remote_sha and (force or remote_sha != locked_sha):
            download_url = f"https://huggingface.co/{hf_repo}/resolve/main/{filename}"
            updates.append({
                "id": mid,
                "source": "huggingface",
                "version": str(info.get("lastModified") or meta.get("version") or "")[:10] or meta.get("version", "0.2.0"),
                "download_url": download_url,
                "sha256": remote_sha,
                "bytes": remote_size,
            })
    return updates


ZHIYI_NGRAM_URL_RE = re.compile(
    r"https://github\.com/dd1000001000/zhiyi_models/releases/download/(ngram-zh-[A-Za-z0-9._-]+)/[^\"\s]+\.zip"
)


def _find_zhiyi_ngram_entry(node: Any) -> tuple[str, str, str] | None:
    """Recursively locate the zhiyi ngram zip URL, tag, and optional sha256 inside deps.lock.json."""
    if isinstance(node, dict):
        url = node.get("url")
        if isinstance(url, str):
            m = ZHIYI_NGRAM_URL_RE.fullmatch(url.strip())
            if m:
                sha = str(node.get("sha256", "")).strip().lower()
                return (m.group(1), url.strip(), sha if HEX64_RE.match(sha) else "")
        for value in node.values():
            found = _find_zhiyi_ngram_entry(value)
            if found:
                return found
    elif isinstance(node, list):
        for item in node:
            found = _find_zhiyi_ngram_entry(item)
            if found:
                return found
    elif isinstance(node, str):
        m = ZHIYI_NGRAM_URL_RE.search(node)
        if m:
            return (m.group(1), m.group(0), "")
    return None


def ensure_dict_convert_bin() -> Path:
    """Return path to yiime-dict-convert, building it on demand when running in CI."""
    env_bin = os.environ.get("YIIME_DICT_CONVERT_BIN", "").strip()
    if env_bin:
        candidate = Path(env_bin)
        if candidate.is_file():
            return candidate
    runner_temp = os.environ.get("RUNNER_TEMP", "").strip()
    target_dir = Path(runner_temp) / "dict-convert" if runner_temp else REPO_ROOT / "target" / "ci-dict-convert"
    exe = "yiime-dict-convert.exe" if os.name == "nt" else "yiime-dict-convert"
    bin_path = target_dir / "release" / exe
    if not bin_path.is_file():
        print(f"[INFO] Building yiime-dict-convert in {target_dir} ...")
        subprocess.run(
            [
                "cargo", "build", "-p", "yiime-dict-convert",
                "--locked", "--release", "--target-dir", str(target_dir),
            ],
            cwd=REPO_ROOT,
            check=True,
        )
    if not bin_path.is_file():
        raise FileNotFoundError(f"yiime-dict-convert binary not found after build: {bin_path}")
    return bin_path


def inspect_zhiyi_neural_updates(
    lock: dict[str, Any], target_id: str, force: bool, failed_sources: list[str] | None = None
) -> list[dict[str, Any]]:
    """Direct official source watch for zhiyi_models releases (WBC.9)."""
    tracked = {
        mid: meta
        for mid, meta in lock.get("models", {}).items()
        if meta.get("secondary_watch") and (target_id == "all" or mid == target_id)
    }
    if not tracked:
        return []
    try:
        releases = fetch_json(ZHIYI_MODELS_RELEASES_API)
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
        msg = f"zhiyi_models ({ZHIYI_MODELS_RELEASES_API}): {exc}"
        print(f"[WARN] Secondary source unreachable: {msg}", file=sys.stderr)
        return []
    if not isinstance(releases, list):
        return []

    updates: list[dict[str, Any]] = []
    for mid, meta in tracked.items():
        token = mid.replace("zhiyi-", "").lower()
        locked_ver = str(meta.get("version", "")).strip()
        locked_wsha = str(meta.get("weights_sha256", "")).strip().lower()
        for rel in releases:
            if rel.get("draft") or rel.get("prerelease"):
                continue
            tag = str(rel.get("tag_name", "")).strip()
            pub_date = str(rel.get("published_at", ""))[:10]
            if token not in tag.lower():
                continue
            assets = rel.get("assets") or []
            digest_hint = ""
            for asset in assets:
                name = str(asset.get("name", "")).lower()
                if name.endswith(".safetensors") and isinstance(asset.get("digest"), str):
                    d = asset["digest"].removeprefix("sha256:").lower()
                    if HEX64_RE.match(d):
                        digest_hint = d
                        break
            if force or (digest_hint and digest_hint != locked_wsha) or (pub_date and pub_date > locked_ver):
                updates.append({
                    "id": mid,
                    "source": "zhiyi-models-watch",
                    "version": pub_date or tag,
                    "tag": tag,
                    "weights_sha256": digest_hint,
                })
                break
    return updates


def inspect_zhiyi_static_update(
    lock: dict[str, Any], target_id: str, force: bool, failed_sources: list[str] | None = None
) -> list[dict[str, Any]]:
    if target_id not in ("all", "zhangju-full"):
        return []
    try:
        deps = fetch_json(ZHIYI_DEPS_URL)
    except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
        msg = f"zhiyi deps.lock.json ({ZHIYI_DEPS_URL}): {exc}"
        print(f"[ERROR] Failed to fetch {msg}", file=sys.stderr)
        if failed_sources is not None:
            failed_sources.append(msg)
        return []

    found = _find_zhiyi_ngram_entry(deps)
    if not found:
        raw_text = json.dumps(deps)
        m = re.search(r"(ngram-zh-[A-Za-z0-9._-]+)", raw_text)
        if m:
            upstream_tag = m.group(1)
            locked_ver = str(lock["models"]["zhangju-full"].get("version", ""))
            if force or upstream_tag != locked_ver:
                print(
                    f"::notice title=zhangju-full upstream drift::Upstream zhiyi static LM tag {upstream_tag} "
                    f"differs from locked {locked_ver}, but no downloadable zip URL was found in deps.lock.json."
                )
        return []

    upstream_tag, download_url, remote_sha = found
    meta = lock["models"]["zhangju-full"]
    locked_ver = str(meta.get("version", ""))
    locked_ngram_sha = str(meta.get("ngram_sha256", "")).strip().lower()
    if force or (remote_sha and remote_sha != locked_ngram_sha) or upstream_tag != locked_ver:
        return [{
            "id": "zhangju-full",
            "source": "zhiyi-deps",
            "version": upstream_tag,
            "download_url": download_url,
            "ngram_sha256": remote_sha,
        }]
    return []


def ensure_release(tag: str) -> None:
    res = subprocess.run(["gh", "release", "view", tag], cwd=REPO_ROOT, capture_output=True)
    if res.returncode != 0:
        subprocess.run(
            [
                "gh", "release", "create", tag,
                "--title", f"YiIME Model Assets ({tag})",
                "--notes", "Automated upstream model assets (non-latest release channel).",
                "--latest=false",
            ],
            cwd=REPO_ROOT,
            check=True,
        )


def publish_updates(updates: list[dict[str, Any]], index_data: dict[str, Any], lock: dict[str, Any]) -> int:
    if not updates:
        print("[OK] All tracked models are up to date; nothing to publish.")
        return 0

    touched_tags: set[str] = set()
    models_by_id = {m["id"]: m for m in index_data["models"]}
    with tempfile.TemporaryDirectory(prefix="yiime-sync-models-") as tmp:
        work = Path(tmp)
        for upd in updates:
            mid = upd["id"]
            version = upd["version"]
            model = models_by_id[mid]
            variant = model["variants"][0]
            tag = variant["tag"]
            if upd["source"] == "huggingface":
                asset_name = f"{mid}-{version}-sentence-model.safetensors"
                asset_path = work / asset_name
                download_stream(upd["download_url"], asset_path)
                got_sha = sha256_file(asset_path)
                if upd.get("sha256") and got_sha != upd["sha256"].lower():
                    raise ValueError(f"{mid}: HuggingFace sha256 mismatch ({got_sha} != {upd['sha256']})")
                asset_bytes = asset_path.stat().st_size
                ensure_release(tag)
                subprocess.run(
                    ["gh", "release", "upload", tag, str(asset_path), "--clobber"],
                    cwd=REPO_ROOT,
                    check=True,
                )
                lock_entry = lock["models"][mid]
                older_file = lock_entry.get("previous_file")
                current_file = lock_entry.get("file")
                if older_file and older_file not in (current_file, asset_name):
                    subprocess.run(
                        ["gh", "release", "delete-asset", tag, older_file, "--yes"],
                        cwd=REPO_ROOT,
                        check=False,
                    )
                lock_entry["previous_file"] = current_file if current_file != asset_name else older_file
                lock_entry["version"] = version
                lock_entry["file"] = asset_name
                lock_entry["sha256"] = got_sha
                lock_entry["bytes"] = asset_bytes
                model["version"] = version
                variant["file"] = asset_name
                variant["sha256"] = got_sha
                variant["bytes"] = asset_bytes
                touched_tags.add(tag)
                print(f"[PUBLISHED] {mid} (HF) -> {tag}/{asset_name} ({asset_bytes} B, {got_sha[:12]}...)")
                continue
            if upd["source"] == "zhiyi-deps":
                zip_dl = work / f"{mid}-{version}.zip"
                download_stream(upd["download_url"], zip_dl)
                zip_sha = sha256_file(zip_dl)
                if upd.get("ngram_sha256") and zip_sha != upd["ngram_sha256"].lower():
                    raise ValueError(f"{mid}: upstream zip sha256 mismatch ({zip_sha} != {upd['ngram_sha256']})")
                extract_dir = work / f"extract-{mid}"
                extract_dir.mkdir(parents=True, exist_ok=True)
                safe_extract_zip(zip_dl, extract_dir)
                ngram_hits = sorted(extract_dir.rglob("*.ngram"))
                if not ngram_hits:
                    raise ValueError(f"{mid}: no .ngram file found in {zip_dl.name}")
                dict_convert = ensure_dict_convert_bin()
                asset_name = f"{mid}-{version}.yim"
                asset_path = work / asset_name
                subprocess.run(
                    [
                        str(dict_convert), "pack", "trigram",
                        "--input", str(ngram_hits[0]),
                        "--output", str(asset_path),
                        "--name", "章句三元静态语言模型（完整版）",
                        "--license", "Apache-2.0",
                        "--attribution", "知意输入法（dd1000001000/zhiyi_models）",
                        "--source", upd["download_url"],
                        "--data-version", version,
                    ],
                    cwd=REPO_ROOT,
                    check=True,
                )
                validate_model_tree(asset_path, "static_lm")
                got_sha = sha256_file(asset_path)
                asset_bytes = asset_path.stat().st_size
                ensure_release(tag)
                subprocess.run(
                    ["gh", "release", "upload", tag, str(asset_path), "--clobber"],
                    cwd=REPO_ROOT,
                    check=True,
                )
                lock_entry = lock["models"][mid]
                older_file = lock_entry.get("previous_file")
                current_file = lock_entry.get("file")
                if older_file and older_file not in (current_file, asset_name):
                    subprocess.run(
                        ["gh", "release", "delete-asset", tag, older_file, "--yes"],
                        cwd=REPO_ROOT,
                        check=False,
                    )
                lock_entry["previous_file"] = current_file if current_file != asset_name else older_file
                lock_entry["version"] = version
                lock_entry["file"] = asset_name
                lock_entry["sha256"] = got_sha
                lock_entry["bytes"] = asset_bytes
                lock_entry["ngram_sha256"] = zip_sha
                model["version"] = version
                variant["file"] = asset_name
                variant["sha256"] = got_sha
                variant["bytes"] = asset_bytes
                touched_tags.add(tag)
                print(f"[PUBLISHED] {mid} (zhiyi-deps) -> {tag}/{asset_name} ({asset_bytes} B, {got_sha[:12]}...)")
                continue
            entry = upd["entry"]
            variants = entry.get("variants", [])
            candle = next((v for v in variants if v.get("runtime") in ("candle", "safetensors")), None)
            if not candle:
                print(f"[WARN] {mid}: no compatible candle/safetensors variant upstream, skipping.")
                continue

            parts = candle.get("parts") or []
            if not parts:
                print(f"[WARN] {mid}: upstream variant missing parts list, skipping.")
                continue

            archive_path = work / f"{mid}-{version}.tar.gz"
            with archive_path.open("wb") as merged:
                for part in parts:
                    part_url = part.get("url")
                    part_sha = part.get("sha256", "")
                    if not part_url:
                        raise ValueError(f"{mid}: upstream part missing url")
                    part_file = work / Path(part_url).name
                    download_stream(part_url, part_file)
                    if part_sha and sha256_file(part_file) != part_sha.lower():
                        raise ValueError(f"{mid}: part checksum mismatch for {part_file.name}")
                    with part_file.open("rb") as pf:
                        shutil.copyfileobj(pf, merged, length=1024 * 1024)
                    part_file.unlink(missing_ok=True)

            extract_dir = work / f"extract-{mid}"
            extract_dir.mkdir(parents=True, exist_ok=True)
            safe_extract_tar(archive_path, extract_dir)
            validate_model_tree(extract_dir, model["engine"])

            # Locate directory root containing model files
            if model["engine"] == "zhiyi":
                model_root = next(extract_dir.rglob("model.safetensors")).parent
            else:
                model_root = next(extract_dir.rglob("*.qjm")).parent

            zip_name = f"{mid}-{version}.zip"
            zip_path = work / zip_name
            pack_stored_zip(model_root, zip_path)
            zip_sha = sha256_file(zip_path)
            zip_bytes = zip_path.stat().st_size

            ensure_release(tag)
            subprocess.run(
                ["gh", "release", "upload", tag, str(zip_path), "--clobber"],
                cwd=REPO_ROOT,
                check=True,
            )

            # Prune N-2 asset (keep N-1 rollback window)
            lock_entry = lock["models"][mid]
            older_file = lock_entry.get("previous_file")
            current_file = lock_entry.get("file")
            if older_file and older_file not in (current_file, zip_name):
                subprocess.run(
                    ["gh", "release", "delete-asset", tag, older_file, "--yes"],
                    cwd=REPO_ROOT,
                    check=False,
                )

            lock_entry["previous_file"] = current_file if current_file != zip_name else older_file
            lock_entry["version"] = version
            lock_entry["file"] = zip_name
            lock_entry["sha256"] = zip_sha
            lock_entry["bytes"] = zip_bytes

            model["version"] = version
            variant["file"] = zip_name
            variant["sha256"] = zip_sha
            variant["bytes"] = zip_bytes
            touched_tags.add(tag)
            print(f"[PUBLISHED] {mid} -> {tag}/{zip_name} ({zip_bytes} B, {zip_sha[:12]}...)")

        # 为变更的 Release 标签重新生成并上传 SHA256SUMS，确保离线验算与在线契约一致。
        for tag in sorted(touched_tags):
            lines = [
                f"{meta['sha256']}  {meta['file']}"
                for _, meta in sorted(lock.get("models", {}).items())
                if meta.get("release_tag") == tag and meta.get("file") and meta.get("sha256")
            ]
            if lines:
                sums_path = work / "SHA256SUMS"
                sums_path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
                subprocess.run(
                    ["gh", "release", "upload", tag, str(sums_path), "--clobber"],
                    cwd=REPO_ROOT,
                    check=True,
                )
                print(f"[PUBLISHED] {tag}/SHA256SUMS ({len(lines)} entries)")

    lock["updated_at"] = datetime.now(timezone.utc).strftime("%Y-%m-%d")
    formatted_index = json.dumps(index_data, ensure_ascii=False, indent=2) + "\n"
    INDEX_PATH.write_text(formatted_index, encoding="utf-8")
    BUILTIN_PATH.write_text(formatted_index, encoding="utf-8")
    LOCK_PATH.write_text(json.dumps(lock, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return check_contract()

def main() -> int:
    parser = argparse.ArgumentParser(description="YiIME full-auto upstream model sync tool")
    parser.add_argument("--check-contract", action="store_true", help="Verify local catalog contract only")
    parser.add_argument("--dry-run", action="store_true", help="Check upstream drift without downloading or uploading")
    parser.add_argument("--publish", action="store_true", help="Download, repack, upload to GitHub Release, and update catalogs")
    parser.add_argument("--model-id", default="all", help="Single model id or 'all'")
    parser.add_argument("--force", action="store_true", help="Force update even if version matches lockfile")
    args = parser.parse_args()

    if args.check_contract:
        return check_contract()

    if check_contract() != 0:
        return 1

    index_data = json.loads(INDEX_PATH.read_text(encoding="utf-8"))
    lock = json.loads(LOCK_PATH.read_text(encoding="utf-8"))
    failed_sources: list[str] = []
    updates = inspect_qingjian_updates(lock, args.model_id, args.force, failed_sources)
    updates.extend(inspect_huggingface_updates(lock, args.model_id, args.force, failed_sources))
    updates.extend(inspect_zhiyi_static_update(lock, args.model_id, args.force, failed_sources))
    # Direct watch against zhiyi_models only reports advisory drift unless already queued by primary source.
    queued_ids = {u["id"] for u in updates}
    for adv in inspect_zhiyi_neural_updates(lock, args.model_id, args.force, failed_sources):
        if adv["id"] not in queued_ids:
            print(
                f"::notice title={adv['id']} zhiyi_models drift::"
                f"Official upstream tag {adv['tag']} ({adv['version']}) detected "
                f"(locked {lock['models'][adv['id']]['version']})."
            )
            if args.dry_run:
                updates.append(adv)

    last_synced = lock.get("updated_at", "unknown")
    rollback_models = [
        f"{mid}:{meta.get('previous_file')}"
        for mid, meta in sorted(lock.get("models", {}).items())
        if meta.get("previous_file")
    ]
    print(f"[SYNC STATUS] last_synced={last_synced} rollback_slots={len(rollback_models)}")
    if failed_sources:
        print(
            f"[FAIL] {len(failed_sources)} required upstream source(s) unreachable "
            f"({', '.join(failed_sources)}); keeping existing catalog intact.",
            file=sys.stderr,
        )
        return 2

    if args.dry_run or not args.publish:
        if updates:
            for u in updates:
                print(f"[UPDATE AVAILABLE] {u['id']}: {lock['models'][u['id']]['version']} -> {u['version']}")
        else:
            print("[OK] Dry-run complete: no pending model updates.")
        return 0

    return publish_updates(updates, index_data, lock)


if __name__ == "__main__":
    raise SystemExit(main())
