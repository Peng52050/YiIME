#!/usr/bin/env python3
"""从 qingjian-team/qingjian-dicts 自动拉取 `.qjz`（Gzip 压缩 `.qj`），
流式校验并仅将前 8 字节魔数从 `QINGJIAN` 无损改写为 `YIMA\\x00\\x00\\x00\\x00`，
输出标准 `.yi` 文件并合并更新 `assets/catalog/dicts/index.json`。

仅依赖 Python 标准库，无需在 CI 中编译 Rust 工具链。
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import struct
import sys
import time
import urllib.request
from pathlib import Path

QINGJIAN_MAGIC = b"QINGJIAN"
YIMA_MAGIC = b"YIMA\x00\x00\x00\x00"
YIM_MAGIC = b"YIM\x00\x00\x00\x00\x00"
DEFAULT_INDEX_URL = "https://raw.githubusercontent.com/qingjian-team/qingjian-dicts/main/index.json"
DEFAULT_RELEASE_BASE = "https://github.com/qingjian-team/qingjian-dicts/releases/download"
YIIME_RELEASE_TAG = "qingjian-dicts-v1"


def convert_qjz_to_yiz(src_path: Path, dst_path: Path) -> tuple[int, str]:
    """流式解压上游 `.qjz`，校验魔数与格式版本并将前 8 字节归一为 `YIMA\\0\\0\\0\\0`，
    再流式 Gzip 重压输出为标准 `.yiz`，返回 `.yiz` 的字节数与 SHA-256。"""
    with gzip.open(src_path, "rb") as fin, dst_path.open("wb") as raw_out:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_out, compresslevel=9, mtime=0) as gout:
            header = fin.read(16)
            if len(header) < 16:
                raise ValueError(f"{src_path.name}: 解压内容不足 16 字节")
            magic = header[:8]
            if magic not in (QINGJIAN_MAGIC, YIMA_MAGIC, YIM_MAGIC):
                raise ValueError(f"{src_path.name}: 未识别的容器魔数 {magic!r}")
            fmt_ver = struct.unpack_from("<H", header, 8)[0]
            if fmt_ver != 1:
                raise ValueError(f"{src_path.name}: 不支持的容器格式版本 {fmt_ver}")
            gout.write(YIMA_MAGIC + header[8:])
            while True:
                chunk = fin.read(65536)
                if not chunk:
                    break
                gout.write(chunk)
    sha = hashlib.sha256()
    total = 0
    with dst_path.open("rb") as fh:
        while True:
            chunk = fh.read(65536)
            if not chunk:
                break
            sha.update(chunk)
            total += len(chunk)
    return total, sha.hexdigest()


def fetch_json(url: str) -> dict:
    req = urllib.request.Request(url, headers={"User-Agent": "YiIME-Sync/1.1.0"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


def download_file(url: str, dst: Path, expected_sha: str | None = None, retries: int = 3) -> tuple[int, str]:
    """流式下载到 dst，返回 (字节数, sha256)，供 manifest 校验使用。
    网络中断或 sha 不符时自动重试（上游偶发断流会导致半截文件）。"""
    last_err: Exception | None = None
    for attempt in range(retries):
        digest = hashlib.sha256()
        total = 0
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "YiIME-Sync/1.1.0"})
            with urllib.request.urlopen(req, timeout=120) as resp, dst.open("wb") as fout:
                while True:
                    chunk = resp.read(65536)
                    if not chunk:
                        break
                    fout.write(chunk)
                    digest.update(chunk)
                    total += len(chunk)
            actual = digest.hexdigest()
            if expected_sha and actual != expected_sha:
                raise ValueError(f"sha 校验失败（期望 {expected_sha[:12]}… 实得 {actual[:12]}…）")
            return total, actual
        except Exception as exc:
            last_err = exc
            print(f"  下载重试 {attempt + 1}/{retries}: {url.rsplit('/', 1)[-1]} ({exc})")
            time.sleep(2)
    raise RuntimeError(f"下载失败（已重试 {retries} 次）: {url} — {last_err}")


def part_name(part) -> str:
    """上游 manifest.parts 既可能是对象 {"name":..., "bytes":..., "sha256":...}，也可能是字符串。"""
    if isinstance(part, dict):
        return part["name"]
    return str(part)


def part_sha256(part) -> str | None:
    return part.get("sha256") if isinstance(part, dict) else None


def sync(args: argparse.Namespace) -> int:
    catalog_path = Path(args.catalog)
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir = out_dir / "_tmp_qjz"
    tmp_dir.mkdir(parents=True, exist_ok=True)

    upstream = fetch_json(args.index_url)
    upstream_dicts = upstream.get("dicts", [])
    print(f"已获取上游清单：{len(upstream_dicts)} 条词库/释义表")

    if catalog_path.is_file():
        local_catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    else:
        local_catalog = {
            "format": 1,
            "repository": "https://github.com/Peng52050/YiIME",
            "base_url": "https://raw.githubusercontent.com/Peng52050/YiIME/main/assets/catalog/dicts",
            "release_base_url": "https://github.com/Peng52050/YiIME/releases/download",
            "dicts": [],
        }

    # 保留核心随包/自建条目（general、component-reverse 等）
    merged = {item["id"]: item for item in local_catalog.get("dicts", [])}
    converted_count = 0

    for item in upstream_dicts:
        item_id = item.get("id")
        version = item.get("version", "1.0.0")
        tag = item.get("tag", "")
        if not item_id or not tag:
            continue
        if args.dry_run:
            print(f"[DRY-RUN] 将同步 {item_id} v{version} ({item.get('kind', 'extra')})")
            continue

        manifest_url = f"{args.release_base}/{tag}/manifest.json"
        parts: list = []
        try:
            manifest = fetch_json(manifest_url)
            # parts 是对象数组 [{"name","bytes","sha256"}] 或字符串数组；兼容两者。
            raw_parts = manifest.get("parts") or []
            parts = [p for p in raw_parts if part_name(p)]
            if not parts and manifest.get("file"):
                parts = [manifest["file"]]
        except Exception:
            parts = []

        # manifest 拉取失败时按惯例拼接单文件回退名
        if not parts:
            parts = [f"{item_id}-v{version}.qjz"]

        combined_qjz = tmp_dir / f"{item_id}-v{version}.qjz"
        with combined_qjz.open("wb") as fout:
            for part in parts:
                name = part_name(part)
                part_path = tmp_dir / name
                expected_sha = part_sha256(part)
                download_file(f"{args.release_base}/{tag}/{name}", part_path, expected_sha)
                fout.write(part_path.read_bytes())

        out_file = f"{item_id}-v{version}.yiz"
        out_path = out_dir / out_file
        size, digest = convert_qjz_to_yiz(combined_qjz, out_path)
        print(f"已转换 {item_id} -> {out_file} ({size} B, sha256={digest[:12]}…)")

        sub = "glossaries" if item.get("kind") == "glossary" else "dicts"
        raw_rel = f"assets/{sub}/{out_file}"
        raw_dst = Path(raw_rel)
        raw_dst.parent.mkdir(parents=True, exist_ok=True)
        raw_dst.write_bytes(out_path.read_bytes())

        entry = dict(item)
        entry["tag"] = args.target_tag
        entry["file"] = out_file
        entry["raw_path"] = raw_rel
        entry["bytes"] = size
        entry["sha256"] = digest
        entry["official"] = True
        entry["min_app"] = entry.get("min_app", "1.0.0")
        merged[item_id] = entry
        converted_count += 1

    if not args.dry_run:
        local_catalog["dicts"] = list(merged.values())
        catalog_path.write_text(
            json.dumps(local_catalog, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        builtin_path = Path("crates/yiime-download/src/dicts/builtin.json")
        if builtin_path.parent.is_dir():
            builtin_data = {k: v for k, v in local_catalog.items() if k != "upstream_sources"}
            builtin_path.write_text(
                json.dumps(builtin_data, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
        print(f"已更新目录索引 {catalog_path}（共转换 {converted_count} 项）")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="从 qingjian-dicts 同步并转换 .qjz -> .yi")
    parser.add_argument("--index-url", default=DEFAULT_INDEX_URL)
    parser.add_argument("--release-base", default=DEFAULT_RELEASE_BASE)
    parser.add_argument("--catalog", default="assets/catalog/dicts/index.json")
    parser.add_argument("--out-dir", default="dist/dicts")
    parser.add_argument("--target-tag", default=YIIME_RELEASE_TAG)
    parser.add_argument("--dry-run", action="store_true")
    return sync(parser.parse_args())


if __name__ == "__main__":
    sys.exit(main())
