"""青简 Release 分片校验和 GitHub 不可变附件上传。"""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import time
import urllib.error
import urllib.request


def fetch_json(url):
    req = urllib.request.Request(url, headers={"User-Agent": "YiIME-sync"})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                return json.load(resp)
        except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
            status = getattr(exc, "code", None)
            retryable = status is None or status in (408, 429, 500, 502, 503, 504)
            if not retryable or attempt == 2:
                print(f"::error::Metadata request failed: {url} ({exc!r})")
                raise
            print(f"::warning::Retrying metadata request: {url} ({exc!r})")
            time.sleep(3 * (attempt + 1))


def safe_name(name):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,159}", name):
        raise ValueError(f"Invalid asset name: {name!r}")
    return name


def verify_manifest(manifest, kind, identifier, version, tag):
    if (manifest[kind], manifest["version"], manifest["tag"]) != (identifier, version, tag):
        raise ValueError(f"{tag}: mismatched manifest")
    parts = manifest["parts"]
    archive = manifest["archive"]
    if not parts or len({safe_name(p["name"]) for p in parts}) != len(parts):
        raise ValueError(f"{tag}: missing or duplicate parts")
    for entry in [archive, *parts]:
        if not re.fullmatch("[0-9a-f]{64}", entry["sha256"]) or not 0 < entry["bytes"] <= 2**30:
            raise ValueError(f"{tag}: invalid digest/size")
    if sum(p["bytes"] for p in parts) != archive["bytes"]:
        raise ValueError(f"{tag}: inconsistent size")


def download_archive(base, manifest, path):
    whole = hashlib.sha256()
    with path.open("wb") as out:
        for part in manifest["parts"]:
            digest = hashlib.sha256()
            size = 0
            with urllib.request.urlopen(f"{base}/{safe_name(part['name'])}", timeout=120) as stream:
                while chunk := stream.read(1024 * 1024):
                    size += len(chunk)
                    if size > part["bytes"]:
                        raise ValueError("oversized part")
                    digest.update(chunk)
                    whole.update(chunk)
                    out.write(chunk)
            if size != part["bytes"] or digest.hexdigest() != part["sha256"]:
                raise ValueError(f"{part['name']}: size or SHA-256 mismatch")
    if whole.hexdigest() != manifest["archive"]["sha256"]:
        raise ValueError(f"{path.name}: archive checksum mismatch")


def sha256_file(path: Path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def upload_once(tag, files):
    """失败后可重试。拒绝用新内容覆盖已被旧索引引用的同名文件。"""
    files = list(files)
    if not files:
        return
    url = 'repos/{owner}/{repo}/releases/tags/' + safe_name(tag)
    release = json.loads(subprocess.check_output(["gh", "api", url]))
    existing = {a["name"]: a["digest"] for a in release["assets"]}
    for path in files:
        name = safe_name(path.name)
        if name in existing:
            if existing[name] != "sha256:" + sha256_file(path):
                raise ValueError(f"Refusing to replace {tag}/{name}, bump version first")
        else:
            subprocess.run(["gh", "release", "upload", tag, str(path)], check=True)
