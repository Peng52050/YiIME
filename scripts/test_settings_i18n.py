from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from check_settings_i18n import check_locale_parity, find_cjk_literals


class CheckSettingsI18nTests(unittest.TestCase):
    def test_detects_cjk_literal_and_ignores_comments_and_tests(self) -> None:
        sample = """
// 中文注释忽略
let ok = tr("dictionaries.size");
let bad = "未翻译标签";
#[cfg(test)]
mod tests {
    let allowed = "测试断言中文";
}
"""
        hits = find_cjk_literals(sample, "demo.rs")
        self.assertEqual(len(hits), 1)
        self.assertIn("demo.rs:4:", hits[0])

    def test_detects_locale_key_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            for lang in ("de", "en", "es", "ja", "vi", "zh-Hans", "zh-Hant"):
                extra = '\nextra = "x"\n' if lang == "en" else ""
                (d / f"{lang}.toml").write_text(f'[a]\nkey = "v"{extra}', encoding="utf-8")
            errors = check_locale_parity(d)
            self.assertTrue(any("en.toml extra" in e for e in errors))


if __name__ == "__main__":
    unittest.main()
