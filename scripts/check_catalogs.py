"""同步提交与 PR 共用的离线校验。--github 同时核对 Release 附件元数据。"""
import argparse
import json
from pathlib import Path
import re
import subprocess

from sync_models import check_contract
from upstream_assets import safe_name, sha256_file


def release(tag):
    endpoint = "repos/{owner}/{repo}/releases/" + ("latest" if tag == "latest" else f"tags/{safe_name(tag)}")
    return json.loads(subprocess.check_output(["gh", "api", endpoint]))


def verify_github(assets, software):
    latest_rel = release("latest")
    latest = latest_rel["tag_name"]
    if not re.fullmatch(r"v\d+\.\d+\.\d+", latest) or latest != "v" + software["version"]:
        raise ValueError(f"latest release and software index differ: {latest}")
    expected_title = f"逸输入法 YiIME v{software['version']}（Windows 便携版）"
    if latest_rel.get("name") != expected_title:
        raise ValueError(f"latest release title mismatch: {latest_rel.get('name')!r} != {expected_title!r}")
    latest_assets = {a["name"] for a in latest_rel.get("assets", [])}
    for required_index in ("releases.json", "releases.json.sig"):
        if required_index not in latest_assets:
            raise ValueError(f"latest release {latest} missing {required_index}")
    files = {}
    for entry in [*assets, *software["assets"]]:
        tag = entry["tag"]
        filename = entry.get("file") or entry["name"]
        if tag not in files:
            data = release(tag)
            if data["draft"] or data["tag_name"] != tag:
                raise ValueError(f"unexpected release for {tag}")
            files[tag] = {a["name"]: a for a in data["assets"]}
        remote = files[tag][filename]
        if remote["size"] != entry["bytes"] or remote["digest"] != "sha256:" + entry["sha256"]:
            raise ValueError(f"GitHub size/digest mismatch: {tag}/{filename}")
        if entry.get("url") and remote.get("browser_download_url") != entry["url"]:
            raise ValueError(f"GitHub download URL mismatch: {entry['url']} != {remote.get('browser_download_url')}")
        print(f"[OK] {tag}/{filename}")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--github", action="store_true")
    cli.add_argument(
        "--check-lock",
        action="store_true",
        help="Also cross-check tools/release/dicts.lock against dicts index.json and src YAML.",
    )
    args = cli.parse_args()
    if check_contract():
        raise SystemExit(1)
    root = Path("assets/catalog")
    assets = []
    for domain in ("models", "dicts", "schemes", "themes"):
        catalog = json.loads((root / domain / "index.json").read_bytes())
        entries = catalog[domain]
        if catalog["format"] != 1 or len(entries) != len({e["id"] for e in entries}):
            raise ValueError(f"{domain}: invalid format or duplicate ID")
        if domain == "dicts":
            builtin = json.loads(Path("crates/yiime-download/src/dicts/builtin.json").read_bytes())
            if entries != builtin["dicts"]:
                raise ValueError("outdated built-in dictionary catalog")
        for entry in entries:
            if not entry.get("license") or not entry.get("author"):
                raise ValueError(f"missing license or attribution: {entry['id']}")
            if domain in {"models", "dicts"}:
                assets.extend(entry.get("variants", [entry]))
            if raw := entry.get("raw_path"):
                path = Path(raw)
                if (path.parent not in (Path("assets/dicts"), Path("assets/glossaries"))
                        or path.is_symlink() or path.name != entry["file"]
                        or path.stat().st_size != entry["bytes"] or sha256_file(path) != entry["sha256"]):
                    raise ValueError(f"invalid raw_path: {raw}")
    software = json.loads((root / "releases.json").read_bytes())
    if software["schema_version"] != 1 or not software.get("releases"):
        raise ValueError("invalid releases.json")
    if not (root / "releases.json.sig").is_file():
        raise ValueError("missing releases.json.sig")
    latest_sw = software["releases"][0]
    ver = latest_sw.get("version", "")
    if not re.fullmatch(r"\d+\.\d+\.\d+", ver) or latest_sw.get("channel") != "stable":
        raise ValueError(f"invalid latest software entry: {ver!r}")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", latest_sw.get("date", "")):
        raise ValueError(f"missing or invalid date in latest software entry: {ver}")
    for sw_asset in latest_sw.get("assets", []):
        filename = sw_asset.get("file") or sw_asset.get("name", "")
        expected_url = f"https://github.com/Peng52050/YiIME/releases/download/v{ver}/{filename}"
        if sw_asset.get("url") != expected_url:
            raise ValueError(f"software asset url mismatch: {sw_asset.get('url')!r} != {expected_url!r}")
        if not sw_asset.get("cpu"):
            raise ValueError(f"software asset missing cpu: {filename}")
        if sw_asset.get("platform") == "windows" and sw_asset.get("cpu") != "x86_64":
            raise ValueError(f"unexpected Windows cpu: {sw_asset.get('cpu')!r}")
        if not re.fullmatch(r"[0-9a-f]{64}", sw_asset.get("sha256", "")):
            raise ValueError(f"software asset missing sha256: {filename}")
        if (sw_asset.get("bytes") or sw_asset.get("size") or 0) <= 0:
            raise ValueError(f"software asset missing byte size: {filename}")
    if args.check_lock:
        from catalog_market import check_dicts_lock_parity
        report = check_dicts_lock_parity()
        if not report["ok"]:
            raise ValueError("dicts.lock parity failed: " + "; ".join(report["errors"]))
        print(
            f"[OK] dicts.lock parity: {len(report['matched'])} matched, "
            f"{len(report['bundledOnly'])} bundled-only"
        )
    if args.github:
        verify_github(assets, latest_sw)


if __name__ == "__main__":
    main()
