"""按 YiIME 客户端的 catalog 和 releases 路径准备模型与词库镜像。"""
import argparse
import json
import os
from pathlib import Path
import shutil
import urllib.request

from upstream_assets import safe_name, sha256_file


def stage(target):
    for domain in ("models", "dicts"):
        index = Path("assets/catalog") / domain / "index.json"
        destination = target / "catalog" / domain
        destination.mkdir(parents=True, exist_ok=True)
        for source in [index, index.with_suffix(".json.sig")]:
            shutil.copyfile(source, destination / source.name)
        for item in json.loads(index.read_bytes())[domain]:
            for variant in item.get("variants", [item]):
                tag, name = safe_name(variant["tag"]), safe_name(variant["file"])
                path = target / "releases" / tag / name
                path.parent.mkdir(parents=True, exist_ok=True)
                if raw := variant.get("raw_path"):
                    shutil.copyfile(raw, path)
                else:
                    url = f"https://github.com/Peng52050/YiIME/releases/download/{tag}/{name}"
                    with urllib.request.urlopen(url, timeout=180) as response, path.open("wb") as out:
                        shutil.copyfileobj(response, out)
                if path.stat().st_size != variant["bytes"] or sha256_file(path) != variant["sha256"]:
                    raise ValueError(f"mirror verification failed: {name}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("--upload", action="store_true")
    args = cli.parse_args()
    if args.upload:
        from modelscope_hub.api import HubApi
        HubApi(token=os.environ["MODELSCOPE_TOKEN"]).upload_folder(
            repo_id="Peng52050/YiIME", repo_type="model", folder_path=args.directory,
            revision="master", sync_remote_repo=False,
        )
    else:
        stage(args.directory)
