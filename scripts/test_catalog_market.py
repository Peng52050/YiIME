import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import yaml

from catalog_market import (
    DEFAULT_DICTS_INDEX,
    DEFAULT_LOCK,
    DEFAULT_SRC,
    build_index,
    check_dicts_lock_parity,
    validate_entry,
    validate_src_tree,
    verify_artifact_file,
)


def _sample_entry(entry_id: str = "demo", platforms: list[str] | None = None) -> dict:
    return {
        "schemaVersion": 1,
        "id": entry_id,
        "domain": "dicts",
        "name": "Demo Dict",
        "version": "1.0.0",
        "license": "MIT",
        "author": {"name": "YiIME", "url": "https://github.com/Peng52050/YiIME"},
        "platforms": platforms or ["windows", "linux"],
        "artifact": {
            "tag": "assets-dicts-v1",
            "file": f"{entry_id}-v1.0.0.yiz",
            "format": "yiz",
            "sizeBytes": 4,
            "sha256": hashlib.sha256(b"demo").hexdigest(),
        },
        "mirrors": {
            "github": f"https://github.com/Peng52050/YiIME/releases/download/assets-dicts-v1/{entry_id}-v1.0.0.yiz",
            "gitcode": f"https://gitcode.com/Peng52050/YiIME/releases/download/assets-dicts-v1/{entry_id}-v1.0.0.yiz",
        },
    }


class CatalogMarketTests(unittest.TestCase):
    def test_repo_src_tree_and_dicts_lock_parity(self):
        self.assertEqual(validate_src_tree(DEFAULT_SRC), [])
        report = check_dicts_lock_parity(DEFAULT_LOCK, DEFAULT_DICTS_INDEX, DEFAULT_SRC)
        self.assertTrue(report["ok"], report["errors"])
        self.assertIn("base", report["matched"])
        self.assertIn("domain-idioms", report["matched"])
        self.assertIn("general", report["matched"])
        self.assertIn("stroke", report["bundledOnly"])

    def test_rejects_bad_schema_and_insecure_mirrors(self):
        bad = _sample_entry()
        bad["artifact"]["sha256"] = "not-a-hash"
        bad["mirrors"]["cdn"] = "http://insecure.example.com/file.yiz"
        bad["platforms"] = ["windows", "windows"]
        errors = validate_entry(bad)
        self.assertGreaterEqual(len(errors), 3)

    def test_build_filters_by_platform(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src" / "dicts"
            root.mkdir(parents=True)
            (root / "win.yaml").write_text(
                yaml.safe_dump(_sample_entry("win", ["windows"]), allow_unicode=True),
                encoding="utf-8",
            )
            (root / "mac.yaml").write_text(
                yaml.safe_dump(_sample_entry("mac", ["macos"]), allow_unicode=True),
                encoding="utf-8",
            )
            built = build_index(root.parent, platform="windows")
            ids = [e["id"] for e in built["domains"]["dicts"]]
            self.assertEqual(ids, ["win"])

    def test_verify_file_detects_tampering_and_supports_fill(self):
        with tempfile.TemporaryDirectory() as tmp:
            entry_path = Path(tmp) / "demo.yaml"
            artifact = Path(tmp) / "demo-v1.0.0.yiz"
            artifact.write_bytes(b"demo")
            entry = _sample_entry()
            entry_path.write_text(yaml.safe_dump(entry, allow_unicode=True), encoding="utf-8")
            self.assertTrue(verify_artifact_file(entry_path, artifact)["verified"])

            artifact.write_bytes(b"tampered")
            with self.assertRaises(ValueError):
                verify_artifact_file(entry_path, artifact)

            filled = verify_artifact_file(entry_path, artifact, fill=True)
            self.assertEqual(filled["sizeBytes"], len(b"tampered"))
            self.assertTrue(verify_artifact_file(entry_path, artifact)["verified"])

    def test_check_dicts_lock_catches_version_drift(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock = Path(tmp) / "dicts.lock"
            index = Path(tmp) / "index.json"
            lock.write_text(f"base-v2.0.0 = {'a' * 64} dict.qj\n", encoding="utf-8")
            index.write_text(
                json.dumps({"dicts": [{"id": "base", "version": "1.0.1"}]}),
                encoding="utf-8",
            )
            report = check_dicts_lock_parity(lock, index, src_root=None)
            self.assertFalse(report["ok"])
            self.assertIn("version mismatch", report["errors"][0])


if __name__ == "__main__":
    unittest.main()
