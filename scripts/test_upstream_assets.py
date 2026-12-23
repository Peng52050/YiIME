import hashlib
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from upstream_assets import download_archive, fetch_json, safe_name, verify_manifest
from sync_models import inspect_qingjian_updates, validate_safetensors


class UpstreamChecks(unittest.TestCase):
    def setUp(self):
        self.meta = {
            "tag": "demo-v1", "dict": "demo", "version": "1",
            "archive": {"bytes": 2, "sha256": hashlib.sha256(b"ab").hexdigest()},
            "parts": [
                {"name": char, "bytes": 1, "sha256": hashlib.sha256(char.encode()).hexdigest()}
                for char in "ab"
            ],
        }

    def verify(self):
        verify_manifest(self.meta, "dict", "demo", "1", "demo-v1")

    def test_path(self):
        for name in ("../evil", "/tmp/test", "sub/dir", "-x", "a?b", "a\\b"):
            with self.assertRaises(ValueError):
                safe_name(name)

    def test_manifest(self):
        self.verify()
        self.meta["parts"][1]["name"] = "a"
        with self.assertRaises(ValueError):
            self.verify()

    def test_check_part_and_archive(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "test"
            for bad in ("", "part", "archive"):
                with self.subTest(bad=bad):
                    chunks = [io.BytesIO(b"a"), io.BytesIO(b"x" if bad == "part" else b"b")]
                    if bad == "archive":
                        self.meta["archive"]["sha256"] = "0" * 64
                    with patch("urllib.request.urlopen", side_effect=chunks):
                        if bad:
                            with self.assertRaises(ValueError):
                                download_archive("https://test.invalid", self.meta, target)
                        else:
                            download_archive("https://test.invalid", self.meta, target)
                            self.assertEqual(target.read_bytes(), b"ab")

    def test_reject_html_or_truncated_weights(self):
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "sentence-model.safetensors"
            for payload in (b"<html>error</html>", b"", b"\x08" + b"\x00" * 7):
                file.write_bytes(payload)
                with self.assertRaises(ValueError):
                    validate_safetensors(file)

    def test_metadata_retries_timeout_but_not_invalid_json(self):
        with patch("builtins.print"), patch("time.sleep"), patch("urllib.request.urlopen", side_effect=[
            TimeoutError(), io.BytesIO(b'{"ok":true}'), io.BytesIO(b"invalid")
        ]) as request:
            self.assertTrue(fetch_json("https://test.invalid")["ok"])
            with self.assertRaises(ValueError):
                fetch_json("https://test.invalid")
            self.assertEqual(request.call_count, 3)

    def test_unknown_target_fails_and_unavailable_upstream_is_skipped(self):
        lock = {"models": {"demo": {"source": "qingjian-models"}}}
        with self.assertRaises(ValueError):
            inspect_qingjian_updates(lock, "missing", False)
        # 上游取不到时只跳过这一个来源并留下警告，不让整轮检查崩掉
        with patch("sync_models.fetch_json", side_effect=TimeoutError):
            self.assertEqual(inspect_qingjian_updates(lock, "all", False), [])
