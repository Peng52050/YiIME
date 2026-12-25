#!/usr/bin/env python3
"""从 Cargo 解析后的工作区元数据校验发版号，兼容 version.workspace。"""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
PLATFORMS = {
    "macos": ("yiime-macos", "yiime-settings"),
    "windows": ("yiime-windows-launcher", "yiime-windows-server", "yiime-windows-tsf",
                "yiime-windows-settings", "yiime-settings"),
    "linux": ("yiime-linux-server", "yiime-linux-ibus", "yiime-settings"),
    "android": ("yiime-android",),
    "clipboard": ("yiime-clipboard-app",),
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("platforms", choices=tuple(PLATFORMS), nargs="+")
    parser.add_argument("--mode", choices=("release", "dev"), default="release",
                        help="release 拒绝 -dev 版本；dev 允许 -dev 预发布后缀")
    args = parser.parse_args()
    is_semver = re.fullmatch(
        r"(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}"
        r"(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?",
        args.version,
    )
    has_dev = bool(re.search(r"(?:^|[.-])dev(?:[.-]|$)", args.version))
    if not is_semver or (args.mode == "release" and has_dev):
        parser.error("版本需为有效 SemVer" + ("（release 模式不含 dev）" if args.mode == "release" else ""))
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8",
    )
    workspace = json.loads(result.stdout)
    members = set(workspace["workspace_members"])
    versions = {package["name"]: package["version"] for package in workspace["packages"]
                if package["id"] in members}
    selected = dict.fromkeys(name for platform in args.platforms for name in PLATFORMS[platform])
    errors = [f"{name}: {versions.get(name, '不在工作区中')}（预期 {args.version}）"
              for name in selected if versions.get(name) != args.version]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"{args.version}: {', '.join(selected)}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as error:
        print(error.stderr or str(error), file=sys.stderr)
        sys.exit(error.returncode or 1)
