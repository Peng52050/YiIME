#!/usr/bin/env python3
"""水杉输入法上游词库（msime-dictionary）按许可证分包同步脚本（WAO.3）。

仅拉取/转换已明确授权且与 YiIME (GPL-3.0-or-later) 兼容的词包，并在输出清单中逐包保留
原作者与许可证署名（对照上游 NOTICE.md）：
- sources/pinyin/wanxiang/*  (CC BY 4.0)
- sources/pinyin-next/packs/* (CC BY-SA 4.0 / 公有领域)
- wubi86-jidian*             (Apache-2.0)

输出 `.gz` / `.yiz` 压缩包与 `msime-manifest.json` 校验清单，严禁混入未核验协议的文件。
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
from pathlib import Path
import sys

APPROVED_PACKS: list[dict[str, str]] = [
    {
        "id": "msime-places",
        "source_rel": "sources/pinyin/places.txt",
        "license": "WTFPL",
        "author": "modood/Administrative-divisions-of-China (via msime-dictionary)",
        "description": "全国行政区划地名词库",
    },
    {
        "id": "msime-wanxiang-base",
        "source_rel": "sources/pinyin/wanxiang/jichu.dict.yaml",
        "license": "CC-BY-4.0",
        "author": "amzxyz/rime-wanxiang-data",
        "description": "万象带调基础词库 jichu.dict.yaml（CC BY 4.0）",
    },
    {
        "id": "msime-wubi86-jidian",
        "source_rel": "sources/wubi/wubi86-jidian.txt",
        "license": "Apache-2.0",
        "author": "wubi86-jidian",
        "description": "五笔 86 极点补充词库（Apache-2.0）",
    },
]


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def pack_dir(src_root: Path, out_dir: Path) -> dict[str, object]:
    out_dir.mkdir(parents=True, exist_ok=True)
    items = []
    for spec in APPROVED_PACKS:
        src = src_root / spec["source_rel"]
        if (not src.is_file() or src.is_symlink() or not src.stat().st_size
                or not src.resolve().is_relative_to(src_root.resolve())):
            raise ValueError(f"受许可词包缺失、为空或路径异常: {src}")
        raw = src.read_bytes()
        gz_bytes = gzip.compress(raw, compresslevel=9, mtime=0)
        dest_name = f"{spec['id']}-{sha256_bytes(gz_bytes)[:12]}.txt.gz"
        dest = out_dir / dest_name
        dest.write_bytes(gz_bytes)
        items.append(
            {
                "id": spec["id"],
                "file": dest_name,
                "size": len(gz_bytes),
                "raw_size": len(raw),
                "sha256": sha256_bytes(gz_bytes),
                "license": spec["license"],
                "author": spec["author"],
                "description": spec["description"],
                "source_rel": spec["source_rel"],
            }
        )
    manifest = {"format": 1, "upstream": "https://github.com/metasequoiaime/msime-dictionary", "items": items}
    (out_dir / "msime-manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return manifest


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="本地 msime-dictionary 根目录")
    parser.add_argument("--out", type=Path, required=True, help="输出目录（建议位于 D:\\ProgramData\\.Temp）")
    args = parser.parse_args(argv)
    if not args.source.is_dir():
        print(f"ERROR: 源目录不存在：{args.source}", file=sys.stderr)
        return 1
    manifest = pack_dir(args.source, args.out)
    print(f"OK: 已同步 {len(manifest['items'])} 份合规词包至 {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
