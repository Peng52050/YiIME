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
from upstream_assets import download_archive, fetch_json, safe_name, sha256_file, verify_manifest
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

    tracked = {key for key, item in merged.items() if item["tag"] == args.target_tag}
    if not tracked or not tracked.issubset({d["id"] for d in upstream_dicts}):
        raise ValueError("上游缺少已跟踪词包，请检查来源")
    for item in upstream_dicts:
        item_id = item.get("id")
        if item_id not in tracked:
            print(f"未纳入同步白名单，等待授权复核: {item_id}")
            continue
        previous = merged[item_id]
        if not item.get("author") or not item.get("license") or item["license"] != previous["license"]:
            raise ValueError(f"{item_id}: 请复核署名和许可")
        version = safe_name(item["version"])
        tag = safe_name(item["tag"])
        base = f"{args.release_base}/{tag}"
        manifest = fetch_json(f"{base}/manifest.json")
        verify_manifest(manifest, "dict", item_id, version, tag)
        if version == previous["version"]:
            raw = Path(previous["raw_path"])
            if raw.stat().st_size != previous["bytes"] or sha256_file(raw) != previous["sha256"]:
                raise ValueError(f"{item_id}: 本地词包校验失败")
            print(f"[OK] {tag}")
            continue
        if args.dry_run:
            print(f"[UPDATE] {item_id} -> {version}")
            continue
        combined_qjz = tmp_dir / f"{item_id}-v{version}.qjz"
        download_archive(base, manifest, combined_qjz)

        out_file = f"{item_id}-v{version}.yiz"
        out_path = out_dir / out_file
        size, digest = convert_qjz_to_yiz(combined_qjz, out_path)
        print(f"已转换 {item_id} -> {out_file} ({size} B, sha256={digest[:12]}…)")

        sub = "glossaries" if item.get("kind") == "glossary" else "dicts"
        if size > (12 if sub == "glossaries" else 8) * 1024**2:
            raise ValueError(f"{item_id}: 超出 Git 直存上限")
        raw_rel = f"assets/{sub}/{out_file}"
        raw_dst = Path(raw_rel)
        raw_dst.parent.mkdir(parents=True, exist_ok=True)
        # 清理同词库旧版本 .yiz 产物，防止仓库持续堆积过期二进制包（WAZ.14）。
        for old_file in raw_dst.parent.glob(f"{item_id}-*.yiz"):
            if old_file.name != out_file:
                old_file.unlink(missing_ok=True)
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

    if converted_count:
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
