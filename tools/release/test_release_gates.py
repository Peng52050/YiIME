"""用离线合成数据检验草稿和文件校验，不接触 GitHub 发布。"""

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

import releases_json
import update_catalog


def load_script(filename):
    spec = importlib.util.spec_from_file_location(filename, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


models = load_script("models-fetch.py")
TAG = "v1.2.3"
PART_TAG = "hanzhang-fixed-v1.0.0"
DIGEST = "a" * 64


class ReleaseGates(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.meta = self.root / TAG
        self.meta.mkdir()
        self.name = "yima-1.2.3-windows-x86_64-portable.zip"
        (self.meta / "SHA256SUMS").write_text(f"{DIGEST}  {self.name}\n", encoding="utf-8")
        (self.meta / "build-info.json").write_text(json.dumps({"commit": "b" * 40}))
        self.log = {"1.2.3": {"date": "2026-12-15", "channel": "stable", "notes": [], "mirrors": []}}
        self.draft = {"draft": True, "tag_name": TAG, "assets": [
            {"name": self.name, "browser_download_url": "https://github.com/example/repo/releases",
             "size": 123, "digest": f"sha256:{DIGEST}"},
        ]}

    def build(self, drafts, tag=TAG):
        return releases_json.build(self.log, drafts, "example/repo", self.root, tag)

    def test_stable_catalog_preserves_history_and_needs_both_portable_packages(self):
        catalog = {"schema_version": 1, "releases": [{"version": "1.2.2"}]}
        draft = self.build([self.draft])
        files = draft["releases"][0]["assets"]
        files.clear()
        for suffix in ("portable", "portable-lite"):
            name = f"YiIME-1.2.3-windows-x86_64-{suffix}.zip"
            self.assertEqual(releases_json.classify(name)[0], "windows")
            files.append(dict(platform="windows", cpu="x86_64", file=name, size=123, sha256=DIGEST,
                              url=f"https://github.com/example/repo/releases/download/{TAG}/{name}"))
        result = update_catalog.merge(catalog, draft, TAG)
        self.assertEqual(result["releases"][1:], catalog["releases"])
        self.assertEqual(result["releases"][0]["assets"][1]["variant"], "portable-lite")
        with self.assertRaises(ValueError):
            update_catalog.merge(result, draft, TAG)
        bad_url = json.loads(json.dumps(draft))
        bad_url["releases"][0]["assets"][0]["url"] = "https://example.invalid/wrong.zip"
        with self.assertRaisesRegex(ValueError, "expected one stable draft matching the tag"):
            update_catalog.merge(catalog, bad_url, TAG)
        missing_cpu = json.loads(json.dumps(draft))
        missing_cpu["releases"][0]["assets"][0].pop("cpu")
        with self.assertRaisesRegex(ValueError, "missing asset cpu"):
            update_catalog.merge(catalog, missing_cpu, TAG)
        files.pop()
        with self.assertRaises(ValueError):
            update_catalog.merge(catalog, draft, TAG)

    def test_macos_and_android_release_assets_and_unsigned_guard(self):
        self.assertEqual(releases_json.classify("yima-1.4.0-macos-universal.pkg")[:3], ("macos", "Universal", "universal"))
        self.assertEqual(releases_json.classify("yima-1.4.0-macos-universal-lite.pkg")[:3], ("macos", "Universal lite", "universal"))
        self.assertEqual(releases_json.classify("yima-1.4.0-android-universal.apk")[:3], ("android", "Universal", "universal"))
        self.assertEqual(releases_json.classify("yima-1.4.0-android-universal.aab")[:3], ("android", "Universal AAB", "universal"))
        catalog = {"schema_version": 1, "releases": [{"version": "1.2.2"}]}
        draft = {
            "schema_version": 1,
            "repository": "example/repo",
            "releases": [{
                "version": "1.2.3",
                "date": "2026-12-27",
                "channel": "stable",
                "assets": [
                    dict(platform="windows", cpu="x86_64", file="YiIME-1.2.3-windows-x86_64-portable.zip",
                         size=10, sha256=DIGEST, url=f"https://github.com/example/repo/releases/download/{TAG}/YiIME-1.2.3-windows-x86_64-portable.zip"),
                    dict(platform="windows", cpu="x86_64", file="YiIME-1.2.3-windows-x86_64-portable-lite.zip",
                         size=10, sha256=DIGEST, url=f"https://github.com/example/repo/releases/download/{TAG}/YiIME-1.2.3-windows-x86_64-portable-lite.zip"),
                    dict(platform="macos", cpu="universal", file="yima-1.2.3-macos-universal.pkg",
                         size=20, sha256=DIGEST, url=f"https://github.com/example/repo/releases/download/{TAG}/yima-1.2.3-macos-universal.pkg"),
                    dict(platform="android", cpu="universal", file="yima-1.2.3-android-universal.apk",
                         size=30, sha256=DIGEST, url=f"https://github.com/example/repo/releases/download/{TAG}/yima-1.2.3-android-universal.apk"),
                ],
            }],
        }
        merged = update_catalog.merge(catalog, draft, TAG)
        variants = {a["platform"]: a["variant"] for a in merged["releases"][0]["assets"]}
        self.assertEqual(variants["macos"], "pkg")
        self.assertEqual(variants["android"], "apk")

        qa_mac = json.loads(json.dumps(draft))
        qa_mac["releases"][0]["assets"][2]["file"] = "yima-1.2.3-macos-universal-UNSIGNED-QA.pkg"
        qa_mac["releases"][0]["assets"][2]["url"] = f"https://github.com/example/repo/releases/download/{TAG}/yima-1.2.3-macos-universal-UNSIGNED-QA.pkg"
        with self.assertRaisesRegex(ValueError, "QA files"):
            update_catalog.merge(catalog, qa_mac, TAG)

    def test_only_current_draft_enters_signed_index(self):
        ignored = {"draft": True, "tag_name": "v1.2.4"}
        result = self.build([ignored, self.draft])
        self.assertEqual(len(result["releases"]), 1)
        self.assertEqual(result["releases"][0]["assets"][0]["sha256"], DIGEST)
        self.assertEqual(self.build([self.draft], None)["releases"], [])

    def test_missing_checksum_or_draft_blocks_before_signature(self):
        with self.assertRaisesRegex(ValueError, "draft not found"):
            self.build([])
        with self.assertRaisesRegex(ValueError, "exactly one draft"):
            self.build([{**self.draft, "draft": False}])
        (self.meta / "SHA256SUMS").unlink()
        with self.assertRaisesRegex(ValueError, "inconsistent digest"):
            self.build([self.draft])

    def test_mirror_parts_are_bounded_and_bound_to_archive(self):
        name = f"{PART_TAG}.tar.gz.part1"
        part = {"name": name, "bytes": 32, "sha256": DIGEST}
        manifest = {"tag": PART_TAG, "archive": {"bytes": 32, "sha256": DIGEST}, "parts": [part]}
        self.assertEqual(models.checked_parts(manifest, PART_TAG, DIGEST), [part])
        for parts in ([{**part, "name": "../bad"}], [{**part, "bytes": 1}], [part, part]):
            with self.assertRaises(ValueError):
                models.checked_parts({**manifest, "parts": parts}, PART_TAG, DIGEST)
        with self.assertRaises(ValueError):
            models.checked_parts(manifest, PART_TAG, "b" * 64)

    def test_check_versions_dev_and_release_modes(self):
        from pathlib import Path
        import subprocess
        import sys
        script = str(Path(__file__).resolve().with_name("check-versions.py"))
        bad_release = subprocess.run(
            [sys.executable, script, "1.2.10-dev", "windows", "--mode", "release"],
            capture_output=True, text=True,
        )
        self.assertNotEqual(bad_release.returncode, 0)
        self.assertIn("release", bad_release.stderr + bad_release.stdout)
        dev_run = subprocess.run(
            [sys.executable, script, "1.2.10-dev", "windows", "--mode", "dev"],
            capture_output=True, text=True,
        )
        self.assertNotIn("版本需为有效 SemVer", dev_run.stderr)


if __name__ == "__main__":
    unittest.main()
