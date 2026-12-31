#!/usr/bin/env python3
"""Generate Ed25519 release-auth.json / release-auth.sig for YiIME model releases.

Matches crates/yiime-download/src/release_auth.rs (`DOMAIN = "yima-model-release-v1"`).
Requires the `cryptography` package and an offline/CI Ed25519 private key (PEM or raw 32-byte hex).
Usage:
    python tools/release/sign_model_release.py \
        --key /path/to/ed25519_private.pem \
        --model-id qwen2.5-0.5b \
        --tag models-v1.0.0 \
        --manifest manifest.json \
        --archive model.zip \
        --min-engine 1.6.0 \
        --sequence 1 \
        --valid-days 365 \
        --out-dir dist/
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import time
from pathlib import Path

DOMAIN = b"yima-model-release-v1"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def load_private_key(path: Path):
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    from cryptography.hazmat.primitives.serialization import load_pem_private_key

    raw = path.read_bytes().strip()
    if raw.startswith(b"-----"):
        key = load_pem_private_key(raw, password=None)
        if not isinstance(key, Ed25519PrivateKey):
            raise SystemExit("ERROR: private key is not Ed25519")
        return key
    key_bytes = bytes.fromhex(raw.decode("ascii"))
    return Ed25519PrivateKey.from_private_bytes(key_bytes)


def main() -> int:
    parser = argparse.ArgumentParser(description="Sign a YiIME model release manifest/archive.")
    parser.add_argument("--key", required=True, type=Path)
    parser.add_argument("--model-id", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--min-engine", required=True)
    parser.add_argument("--sequence", required=True, type=int)
    parser.add_argument("--valid-days", type=int, default=365)
    parser.add_argument("--out-dir", required=True, type=Path)
    args = parser.parse_args()

    now = int(time.time())
    payload_obj = {
        "format": "yima-model-release-v1",
        "model_id": args.model_id,
        "tag": args.tag,
        "manifest_sha256": sha256_file(args.manifest),
        "archive_sha256": sha256_file(args.archive),
        "min_engine": args.min_engine,
        "issued_at": now,
        "expires_at": now + args.valid_days * 86400,
        "sequence": args.sequence,
    }
    payload_bytes = json.dumps(payload_obj, separators=(",", ":"), sort_keys=True).encode("utf-8")
    priv = load_private_key(args.key)
    sig_bytes = priv.sign(DOMAIN + b"\0" + payload_bytes)

    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / "release-auth.json").write_bytes(payload_bytes)
    (args.out_dir / "release-auth.sig").write_text(
        base64.b64encode(sig_bytes).decode("ascii") + "\n", encoding="utf-8"
    )
    print(f"Wrote release-auth.json and release-auth.sig to {args.out_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
