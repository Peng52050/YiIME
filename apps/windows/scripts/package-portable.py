#!/usr/bin/env python3
"""从 Windows x86-64 编译产物和锁定的数据生成验证后的便携 ZIP。"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile
from zlib import error as CompressionError

HERE = Path(__file__).resolve().parent
REAL_ROOT = HERE.parents[2]
ROOT = REAL_ROOT
RELEASE = ROOT / "tools/release"


def release_data_dir() -> Path:
    if ROOT != REAL_ROOT:
        return ROOT / "target/release-data"
    if env := os.environ.get("YIMA_RELEASE_DATA_DIR"):
        return Path(env)
    if os.name == "nt":
        return Path(r"D:\ProgramData\.Temp\yima-release-data")
    return ROOT / "target/release-data"
BASE_DICTIONARY = Path("data/generated/dict.qj")
MIGRATED_BASE_DICTIONARY = BASE_DICTIONARY.with_suffix(".yi")
PRECOMPILED_SCHEME_IDS = ("yima", "yima_yi", "yima_yi_fixed3", "yima_easy", "yima_easy_fixed3")
BINARIES = {
    "YiIME.exe": "YiIME.exe",
    "YiIMEServer.exe": "bin/YiIMEServer.exe",
    "YiIMEConfig.exe": "bin/YiIMEConfig.exe",
    "yiime_tsf.dll": "bin/yiime_tsf.dll",
}


def sha256(file: Path) -> str:
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check_pe(file: Path, dll: bool) -> None:
    with file.open("rb") as stream:
        header = stream.read(64)
        if len(header) != 64 or not header.startswith(b"MZ"):
            raise ValueError(f"{file.name}: 缺少 DOS 头")
        pe_offset = struct.unpack_from("<I", header, 60)[0]
        if not 64 <= pe_offset < file.stat().st_size - 26:
            raise ValueError(f"{file.name}: 无效 PE 偏移")
        stream.seek(pe_offset)
        pe = stream.read(26)
    if (not pe.startswith(b"PE\0\0") or struct.unpack_from("<H", pe, 4)[0] != 0x8664
            or struct.unpack_from("<H", pe, 24)[0] != 0x20B):
        raise ValueError(f"{file.name}: 不是 Windows x86-64 PE32+")
    characteristics = struct.unpack_from("<H", pe, 22)[0]
    if bool(characteristics & 0x2000) != dll or not characteristics & 0x0002:
        raise ValueError(f"{file.name}: EXE/DLL 类型不符")


def check_pe32(file: Path, dll: bool) -> None:
    with file.open("rb") as stream:
        header = stream.read(64)
        if len(header) != 64 or not header.startswith(b"MZ"):
            raise ValueError(f"{file.name}: 缺少 DOS 头")
        pe_offset = struct.unpack_from("<I", header, 60)[0]
        if not 64 <= pe_offset < file.stat().st_size - 26:
            raise ValueError(f"{file.name}: 无效 PE 偏移")
        stream.seek(pe_offset)
        pe = stream.read(26)
    if (not pe.startswith(b"PE\0\0") or struct.unpack_from("<H", pe, 4)[0] != 0x014C
            or struct.unpack_from("<H", pe, 24)[0] != 0x010B):
        raise ValueError(f"{file.name}: 不是 Windows x86 PE32")
    characteristics = struct.unpack_from("<H", pe, 22)[0]
    if bool(characteristics & 0x2000) != dll or not characteristics & 0x0002:
        raise ValueError(f"{file.name}: EXE/DLL 类型不符")


def locked_paths(lock: Path, platform: str | None = None) -> list[Path]:
    paths = []
    for line in lock.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        _, rest = line.split("=", 1)
        _, path, *platforms = rest.split()
        if platform is None or not platforms or platform in platforms:
            relative = Path(path)
            if relative.is_absolute() or ".." in relative.parts or relative.drive:
                raise ValueError(f"锁文件路径越界: {path}")
            paths.append(relative)
    return paths


def copy_verified(source: Path, target: Path) -> None:
    if not source.is_file() or source.is_symlink() or not source.stat().st_size:
        raise ValueError(f"缺少、空白或为符号链接: {source}")
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)


def verify_minimal_dictionary(staged: Path, lock: Path) -> str:
    """校验锁定 gzip 及实际待打包的词库，不依赖其他数据，也不联网。"""
    candidates = []
    for line in lock.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        tag, sep, rest = line.partition("=")
        fields = rest.split()
        if sep and len(fields) == 2 and fields[1] == "dict.qj":
            candidates.append((tag.strip(), fields[0]))
    if len(candidates) != 1:
        raise ValueError("锁文件必须有且仅有一个基础词库 dict.qj")
    tag, digest = candidates[0]
    if not re.fullmatch(r"base-v[0-9]+\.[0-9]+\.[0-9]+", tag) or not re.fullmatch(r"[0-9a-f]{64}", digest):
        raise ValueError("基础词库的锁定标签或 SHA-256 无效")
    packed = release_data_dir() / "dicts" / f"{tag}.qjz"
    if not packed.is_file() or packed.is_symlink():
        raise ValueError(f"缺少锁定的基础词库缓存：{packed}")
    with packed.open("rb") as archive:
        if hashlib.file_digest(archive, "sha256").hexdigest() != digest:
            raise ValueError("基础词库压缩包与锁定 SHA-256 不符")
        archive.seek(0)
        with gzip.GzipFile(fileobj=archive, mode="rb") as decoded, staged.open("rb") as payload:
            if staged.suffix in (".yi", ".ym"):
                source_head, target_head = decoded.read(12), payload.read(12)
                new_magic = b"YIMA\0\0\0\0"
                if (len(source_head) != 12 or source_head[:8] not in (b"QINGJIAN", new_magic)
                        or source_head[8:] != struct.pack("<HH", 1, 1)
                        or target_head != new_magic + source_head[8:]):
                    raise ValueError("转换后的全拼词库不是对应的 YIMA 词库容器")
            while True:
                left, right = decoded.read(1 << 20), payload.read(1 << 20)
                if left != right:
                    raise ValueError("待打包基础词库与锁定压缩包的实际内容不符")
                if not left:
                    break
    return f"{tag} = {digest} dict.qj\n"


LITE_EXCLUDED_FILES = frozenset({
    "data/generated/dicts/general.yi",
    "data/generated/dicts/general.qj",
    "data/generated/dicts/idioms.yi",
    "data/generated/dicts/idioms.qj",
    "data/generated/english-ipa.yi",
    "data/generated/english-ipa.qj",
    "data/generated/english.yi",
    "data/generated/english.qj",
    "data/generated/glossary-en.yi",
    "data/generated/glossary-en.qj",
    "data/generated/glossary-zh.yi",
    "data/generated/glossary-zh.qj",
    "data/generated/vietnamese-chinese.yi",
    "data/generated/vietnamese-chinese.qj",
    "data/generated/vietnamese.yi",
    "data/generated/vietnamese.qj",
    "data/generated/zhangju-full.yim",
    "data/generated/zhangju-full.qjm",
    "data/reverse/component.yirev",
    "data/reverse/component.ymrev",
})


def validate_profile(unsigned_qa: bool, without_schemes: bool, minimal_qa: bool, lite: bool = False) -> None:
    if (without_schemes or minimal_qa) and not unsigned_qa:
        raise ValueError("正式发布包不允许省略数据；此参数只用于 --unsigned-qa")
    if without_schemes and minimal_qa:
        raise ValueError("--minimal-qa 已省略方案，不能再传 --without-schemes")
    if lite and (without_schemes or minimal_qa):
        raise ValueError("--lite 不能与 --without-schemes / --minimal-qa 同时使用")


def validate_migrated_base(migrated_base: Path | None, unsigned_qa: bool, minimal_qa: bool) -> None:
    if migrated_base is not None and not (unsigned_qa and minimal_qa):
        raise ValueError("迁移全拼词库只允许用于未签名最小验收包")


def describe_portable(config: dict, version: str, unsigned_qa: bool) -> str:
    """从正在封包的配置生成初次启动说明，避免 README 和实际默认值漂移。"""
    general = config.get("general", {})
    model = config.get("model", {})
    update = config.get("update", {})
    theme = general.get("theme", "zhiyi")
    places = {"both": "应用输入框及候选窗", "candidate_only": "仅候选窗",
              "application_only": "仅应用输入框", "none": "关闭"}
    preedit = general.get("preedit", "both")
    layout = general.get("layout", "vertical")
    orientation = {"vertical": "纵排", "horizontal": "横排"}.get(layout, str(layout))
    on_off = lambda on: "开" if on else "关"
    static_enabled = model.get("static_lm", "auto") != "off"
    static_model = "随包章句" if static_enabled else "关闭"
    if model.get("enabled", False):
        state = f"请求 {model.get('name', 'tongbian')}；实际生效取决于模型加载结果"
    else:
        state = "关闭；保留随包离线章句" if static_enabled else "关闭"
    signature = "未签名验收包，勿覆盖正式安装" if unsigned_qa else "正式签名打包路径"
    return (
        f"\n首次启动的随包配置（版本 {version}，{signature}）\n"
        f"- 主题：{theme}；{orientation}；每页 {general.get('page_size', 9)} 项；翻页键：{general.get('page_keys', '[]')}\n"
        f"- 紧凑面板：{on_off(general.get('compact_panel', True))}；"
        f"玻璃：{on_off(general.get('glass_backdrop', True))}；不透明度：{general.get('glass_opacity', 82)}%\n"
        f"- 预编辑位置：{places.get(preedit, preedit)}；首次写入目录：user；日志目录：logs\n"
        f"- 基础模型：{static_model}；额外神经模型：{state}；更新检查：{on_off(update.get('check', True))}\n"
        "例：输入 nihao，候选序号按设置中的方向排列；此处是配置预览，不是 Windows 截图。\n"
    )


def bundled_scheme_files(root: Path) -> list[Path]:
    """打包目录及各方案实际声明的单字码表，不递归收录临时文件。"""
    manifest = Path("schemes.toml")
    entries = tomllib.loads((root / manifest).read_text(encoding="utf-8")).get("scheme", [])
    if not isinstance(entries, list):
        raise ValueError("schemes.toml 应使用 [[scheme]] 条目")
    paths = [manifest]
    seen = set()
    for entry in entries:
        sid = entry.get("id") if isinstance(entry, dict) else None
        if not isinstance(sid, str) or not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", sid) or sid in seen:
            raise ValueError(f"无效或重复的内置方案 ID：{sid}")
        if entry.get("path", sid) != sid or entry.get("type") != "code":
            raise ValueError(f"内置形码目录须与方案 ID 一致：{sid}")
        seen.add(sid)
        descriptor = Path(sid) / "scheme.toml"
        config = tomllib.loads((root / descriptor).read_text(encoding="utf-8"))
        if config.get("id") != sid or config.get("type") != "code":
            raise ValueError(f"内置方案配置须匹配目录与类型：{sid}")
        table = config.get("table")
        names = [table]
        if "fixed3_table" in config:
            names.append(config["fixed3_table"])
        paths.append(descriptor)
        for name in names:
            if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9_-]+[.]tsv", name):
                raise ValueError(f"内置码表须为方案目录下的 TSV 文件：{name}")
            paths.append(Path(sid) / name)
    configured = {p.parent.name for p in root.glob("*/scheme.toml") if p.is_file()}
    if not seen or seen != configured:
        raise ValueError("内置方案目录与 schemes.toml 不一致")
    return paths


def find_dict_compiler(release_dir: Path | None = None) -> Path | None:
    """定位 `yiime-dict-convert` 编译器；缺失时返回 None（干检/CI 优雅回退到 .tsv）。"""
    if env := os.environ.get("YIMA_DICT_CONVERT"):
        candidate = Path(env)
        if candidate.is_file():
            return candidate
    names = ("yiime-dict-convert.exe", "yiime-dict-convert") if os.name == "nt" else ("yiime-dict-convert",)
    search_dirs: list[Path] = []
    if release_dir is not None:
        search_dirs.append(release_dir)
    search_dirs.extend([ROOT / "target/release", ROOT / "target/debug"])
    for directory in search_dirs:
        for name in names:
            candidate = directory / name
            if candidate.is_file():
                return candidate
    for name in names:
        if found := shutil.which(name):
            return Path(found)
    return None


def is_valid_yi_table(path: Path) -> bool:
    """校验 `.yi` 码表容器头部是否有效（`YIMA\0\0\0\0` 魔数）。"""
    try:
        with path.open("rb") as stream:
            head = stream.read(12)
        return len(head) == 12 and head[:8] == b"YIMA\0\0\0\0"
    except OSError:
        return False


def precompile_bundled_scheme_tables(
    stage_schemes_dir: Path,
    *,
    compiler: Path | None = None,
) -> list[Path]:
    """WBX.4: 预编译或校验随包 `yima`/`yima_yi`/`yima_easy`/`yima_easy_fixed3` 码表为 `.yi`。

    - 若同目录已存在有效 `.yi`，直接通过校验；
    - 否则若存在 `yiime-dict-convert`，调用 `pack codetable` 预编译并验证魔数；
    - 干检或无编译器时优雅回退保留 `.tsv`，绝不中断干检打包流程。
    """
    verified: list[Path] = []
    for sid in PRECOMPILED_SCHEME_IDS:
        descriptor = stage_schemes_dir / sid / "scheme.toml"
        if not descriptor.is_file():
            continue
        config = tomllib.loads(descriptor.read_text(encoding="utf-8"))
        table_names = [config.get("table")]
        if "fixed3_table" in config:
            table_names.append(config["fixed3_table"])
        for name in table_names:
            if not isinstance(name, str) or not name.endswith(".tsv"):
                continue
            tsv_path = stage_schemes_dir / sid / name
            if not tsv_path.is_file():
                continue
            yi_path = tsv_path.with_suffix(".yi")
            if yi_path.is_file() and is_valid_yi_table(yi_path):
                verified.append(yi_path)
                continue
            if compiler is None:
                continue
            result = subprocess.run(
                [
                    str(compiler),
                    "pack",
                    "codetable",
                    "--input",
                    str(tsv_path),
                    "--output",
                    str(yi_path),
                    "--name",
                    sid,
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            if result.returncode == 0 and is_valid_yi_table(yi_path):
                verified.append(yi_path)
            else:
                if yi_path.exists():
                    yi_path.unlink(missing_ok=True)
                print(
                    f"警告: 预编译 {sid}/{name} 失败，回退保留 .tsv（rc={result.returncode}）",
                    file=sys.stderr,
                )
    return verified


def assemble(release_dir: Path, stage: Path, version: str, unsigned_qa: bool = False,
             without_schemes: bool = False, minimal_qa: bool = False,
             migrated_base: Path | None = None, lite: bool = False,
             split_base_dir: Path | None = None, without_base_phrases: bool = False,
             tsf_x86: Path | None = None) -> None:
    validate_profile(unsigned_qa, without_schemes, minimal_qa, lite=lite)
    validate_migrated_base(migrated_base, unsigned_qa, minimal_qa)
    if minimal_qa:
        selected = MIGRATED_BASE_DICTIONARY if migrated_base is not None else BASE_DICTIONARY
        copy_verified(migrated_base if migrated_base is not None else ROOT / selected, stage / selected)
        locked_base = verify_minimal_dictionary(stage / selected, RELEASE / "dicts.lock")
    else:
        dicts = locked_paths(RELEASE / "dicts.lock")
        required = {Path("dict.qj")}
        if not without_schemes:
            required.add(Path("schemes/wubi86.qj"))
        if not required.issubset(dicts):
            raise ValueError("锁文件缺少此构件必需的词库")
        for path in (Path("data/generated") / item for item in dicts
                     if not without_schemes or item.parts[0] != "schemes"):
            if lite and path.as_posix() in LITE_EXCLUDED_FILES:
                continue
            if split_base_dir is not None and path.as_posix() in {"data/generated/dict.qj", "data/generated/dict.yi"}:
                continue
            copy_verified(ROOT / path, stage / path)
        if split_base_dir is not None:
            copy_verified(split_base_dir / "dict-chars.yi", stage / "data/generated/dict-chars.yi")
            if not without_base_phrases:
                copy_verified(
                    split_base_dir / "base-phrases.yi",
                    stage / "data/generated/dicts/base-phrases.yi",
                )
        for path in locked_paths(RELEASE / "models.lock", "windows"):
            if lite and path.as_posix() in LITE_EXCLUDED_FILES:
                continue
            copy_verified(ROOT / path, stage / path)
    for binary, relative in BINARIES.items():
        source = release_dir / binary
        check_pe(source, binary.endswith(".dll"))
        copy_verified(source, stage / relative)
    if tsf_x86 is not None:
        check_pe32(tsf_x86, True)
        copy_verified(tsf_x86, stage / "bin/yiime_tsf_x86.dll")
    if not (without_schemes or minimal_qa):
        src, dest = ROOT / "data/schemes", stage / "data/generated/schemes"
        for relative in bundled_scheme_files(src):
            copy_verified(src / relative, dest / relative)
        precompile_bundled_scheme_tables(dest, compiler=find_dict_compiler(release_dir))
    if not (lite or minimal_qa):
        component_rev = ROOT / "data/reverse/component.yirev"
        if component_rev.is_file():
            copy_verified(component_rev, stage / "data/reverse/component.yirev")
    if minimal_qa:
        (stage / "data/assets").mkdir()
    else:
        for asset_dir in ("emoji", "levels", "stroke"):
            for source in sorted((ROOT / "assets" / asset_dir).iterdir()):
                if source.is_file():
                    copy_verified(source, stage / "data/assets" / asset_dir / source.name)
    copy_verified(ROOT / "LICENSE", stage / "LICENSE")
    for crate in ("bamboo-slip", "bamboo-slip-i18n", "yiime-render"):
        copy_verified(ROOT / "crates" / crate / "LICENSE.md", stage / "licenses" / f"{crate}.md")
    if minimal_qa:
        (stage / "licenses/dicts.lock").write_text(locked_base, encoding="utf-8", newline="\n")
    else:
        copy_verified(RELEASE / "dicts.lock", stage / "licenses/dicts.lock")
        copy_verified(RELEASE / "models.lock", stage / "licenses/models.lock")
    for relative in ("schemes", "dicts", "reverse", "fonts", "themes"):
        (stage / "user" / relative).mkdir(parents=True)
    # 不预创建 logs/ 目录：默认 log_level = "off" 时零目录、零日志文件。
    copy_verified(HERE / "portable-default.toml", stage / "user/config.toml")
    if unsigned_qa:
        (stage / "QA-ONLY.txt").write_text(
            "Unsigned Windows test candidate. Not a release. Use only in an isolated test account or VM.\n",
            encoding="utf-8")
        cfg_path = stage / "user/config.toml"
        cfg_text = cfg_path.read_text(encoding="utf-8")
        import re as _re
        if _re.search(r"(?m)^\[update\]\s*$", cfg_text):
            cfg_text = _re.sub(
                r"(?ms)(^\[update\]\s*\n.*?)(?=^\[|\Z)",
                "[update]\ncheck = false\n",
                cfg_text,
                count=1,
            )
        else:
            cfg_text = cfg_text.rstrip() + "\n\n[update]\ncheck = false\n"
        if minimal_qa:
            cfg_text = cfg_text.rstrip() + '\n\n[model]\nenabled = false\nstatic_lm = "off"\n'
        cfg_path.write_text(cfg_text, encoding="utf-8", newline="\n")
    config = tomllib.loads((stage / "user/config.toml").read_text(encoding="utf-8"))
    (stage / "README-PORTABLE.txt").write_text(
        (HERE / "portable-readme.txt").read_text(encoding="utf-8").rstrip()
        + "\n" + describe_portable(config, version, unsigned_qa)
        + ("\n本验收构件未附带方案模板和形码码表；内置全拼及基础数据仍可用。\n"
           if without_schemes else "")
        + ("\n最小验收包只含基础全拼词库。未附带模型、附加词库、方案或额外素材；不验证其功能。\n"
           if minimal_qa else "")
        + ("随包全拼词库为 data/generated/dict.yi，由 licenses/dicts.lock 锁定的 dict.qj 转换并核验。\n"
           if migrated_base is not None else ""), encoding="utf-8", newline="\n")
    (stage / "VERSION").write_text(f"{version}\n", encoding="ascii")
    files = [f"{sha256(file)}  {file.relative_to(stage).as_posix()}"
             for file in sorted(stage.rglob("*")) if file.is_file()]
    (stage / "SHA256SUMS").write_text("\n".join(files) + "\n", encoding="utf-8", newline="\n")


def verify_archive(archive: ZipFile, expected: list[str]) -> None:
    if sorted(archive.namelist()) != expected:
        raise ValueError("ZIP 文件清单不符")
    actual = set()
    for line in archive.read("SHA256SUMS").decode("utf-8").splitlines():
        digest, relative = line.split("  ", 1)
        if relative in actual or relative not in expected or relative.endswith("/"):
            raise ValueError(f"ZIP 摘要路径无效或重复: {relative}")
        actual.add(relative)
        with archive.open(relative) as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"ZIP 打包后摘要不符: {relative}")
    if actual != {name for name in expected if not name.endswith("/")} - {"SHA256SUMS"}:
        raise ValueError("ZIP 摘要清单未覆盖全部文件")


def verify_windows_signatures(release_dir: Path, tsf_x86: Path | None = None) -> None:
    if os.name != "nt":
        raise ValueError("正式包需要 Windows Authenticode 校验；交叉编译仅可用 --unsigned-qa")
    script = (
        '$ErrorActionPreference = "Stop"; '
        '$s = Get-AuthenticodeSignature -LiteralPath $env:YIMA_VERIFY_FILE; '
        'if ($s.Status -ne "Valid") { throw ("Invalid Authenticode: " + $s.Status) }'
    )
    for filename in BINARIES:
        binary = release_dir / filename
        check_pe(binary, filename.endswith(".dll"))
        subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
                       env={**os.environ, "YIMA_VERIFY_FILE": str(binary.resolve())}, check=True)
    if tsf_x86 is not None:
        check_pe32(tsf_x86, True)
        subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
                       env={**os.environ, "YIMA_VERIFY_FILE": str(tsf_x86.resolve())}, check=True)


def package(version: str, release_dir: Path, output: Path, *, unsigned_qa: bool = False,
            without_schemes: bool = False, minimal_qa: bool = False,
            migrated_base: Path | None = None, lite: bool = False,
            split_base_dir: Path | None = None, without_base_phrases: bool = False,
            tsf_x86: Path | None = None) -> Path:
    validate_profile(unsigned_qa, without_schemes, minimal_qa, lite=lite)
    validate_migrated_base(migrated_base, unsigned_qa, minimal_qa)
    suffix = "-UNSIGNED-QA" if unsigned_qa else ""
    if lite:
        suffix += "-lite"
    if without_schemes:
        suffix += "-NO-SCHEMES"
    if minimal_qa:
        suffix += "-MINIMAL"
    if migrated_base is not None:
        suffix += "-YIMA"
    filename = f"yima-{version}-windows-x86_64-portable{suffix}.zip"
    final = output / filename
    if final.exists() or final.is_symlink():
        raise FileExistsError(f"不覆盖旧包: {final}")
    output.mkdir(parents=True, exist_ok=True)
    work_temp = os.environ.get("YIMA_WORK_TEMP")
    if not work_temp and ROOT == REAL_ROOT and os.name == "nt" and Path(r"D:\ProgramData\.Temp").is_dir():
        work_temp = r"D:\ProgramData\.Temp"
    temp_parent = Path(work_temp) if work_temp else output
    temp_parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".yima-", dir=temp_parent) as temp:
        scratch = Path(temp)
        stage = scratch / "payload"
        stage.mkdir()
        assemble(release_dir, stage, version, unsigned_qa, without_schemes, minimal_qa,
                 migrated_base, lite=lite, split_base_dir=split_base_dir,
                 without_base_phrases=without_base_phrases, tsf_x86=tsf_x86)
        partial = scratch / filename
        paths = sorted(stage.rglob("*"))
        with ZipFile(partial, "w", compression=ZIP_DEFLATED) as archive:
            for path in paths:
                archive.write(path, path.relative_to(stage).as_posix())
        with ZipFile(partial) as archive:
            expected = sorted(path.relative_to(stage).as_posix() + ("/" if path.is_dir() else "")
                              for path in paths)
            verify_archive(archive, expected)
        digest = sha256(partial)
        # 同盘优先原子 rename；跨盘（如 Temp -> 其他盘符）使用 shutil.move。
        if os.name == "nt":
            if partial.drive.lower() == final.drive.lower():
                partial.rename(final)
            else:
                shutil.move(str(partial), str(final))
        else:
            try:
                os.link(partial, final)
            except OSError:
                shutil.move(str(partial), str(final))
    print(f"{digest}  {filename}")
    return final


def main() -> int:
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("version")
    cli.add_argument("release_dir", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--unsigned-qa", action="store_true", help="只生成单独标记、关闭更新检查的验收 ZIP")
    cli.add_argument("--profile", choices=("qa", "release", "signed"), default=None,
                     help="构建档案：qa=带 QA-ONLY.txt 的测试包；release=无 QA 标记且保留默认更新检查的正式便携包；signed=校验 Authenticode 签名")
    profiles = cli.add_mutually_exclusive_group()
    profiles.add_argument("--without-schemes", action="store_true", help="只对未签名验收包生效：不带方案模板和形码表")
    profiles.add_argument("--minimal-qa", action="store_true", help="只对未签名验收包生效：只带基础全拼词库，无需旧包")
    profiles.add_argument("--lite", action="store_true", help="轻量便携包（约 30 MB）：剔除可选大词库、静态大模型与反查表，保留基础全拼与内置方案")
    cli.add_argument("--migrated-base", type=Path, help="只用于未签名最小包：经锁定基础词库复核的 dict.yi")
    cli.add_argument("--split-base-dir", type=Path, help="使用拆分后的 dict-chars.yi / base-phrases.yi 替代 dict.yi")
    cli.add_argument("--without-base-phrases", action="store_true", help="配合 --split-base-dir 仅随包 dict-chars.yi 单字底座")
    cli.add_argument("--tsf-x86", type=Path, help="可选 32 位 x86 TSF DLL，随包写入 bin/yiime_tsf_x86.dll")
    args = cli.parse_args()
    unsigned_qa = args.unsigned_qa or args.profile == "qa"
    unsigned_release = args.profile == "release"
    try:
        validate_profile(unsigned_qa, args.without_schemes, args.minimal_qa, lite=args.lite)
        validate_migrated_base(args.migrated_base, unsigned_qa, args.minimal_qa)
    except ValueError as exc:
        cli.error(str(exc))
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?", args.version):
        cli.error("无效版本")
    try:
        if not args.minimal_qa:
            subprocess.run([sys.executable, str(RELEASE / "dicts-fetch.py"), "--verify"], check=True)
            subprocess.run([sys.executable, str(RELEASE / "models-fetch.py"), "--platform", "windows",
                            "--verify"], check=True)
        if not unsigned_qa and not unsigned_release:
            if args.tsf_x86 is not None:
                verify_windows_signatures(args.release_dir, tsf_x86=args.tsf_x86)
            else:
                verify_windows_signatures(args.release_dir)
        package(args.version, args.release_dir, args.output, unsigned_qa=unsigned_qa,
                without_schemes=args.without_schemes, minimal_qa=args.minimal_qa,
                migrated_base=args.migrated_base, lite=args.lite,
                split_base_dir=args.split_base_dir,
                without_base_phrases=args.without_base_phrases,
                tsf_x86=args.tsf_x86)
    except (OSError, EOFError, ValueError, CompressionError, subprocess.CalledProcessError) as exc:
        print(f"打包中止: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
