"""Check static settings coverage without changing a user's preferences."""
from pathlib import Path
import json
import re
import unittest

CRATES = Path(__file__).resolve().parents[2]
ROWS = (CRATES / "ui/locales/zh-CN.tsv").read_text(encoding="utf-8").splitlines()
LABELS = dict(row.split("\t", 1) for row in ROWS)


class ChineseInterface(unittest.TestCase):
    def test_catalog(self):
        self.assertEqual(len(ROWS), len(LABELS))
        for key, value in LABELS.items():
            self.assertTrue(key.strip() and value.strip(), key)
            self.assertEqual(key.count("{}"), value.count("{}"), key)
            self.assertNotIn("\t", value)

    def test_setting_labels(self):
        pattern = re.compile(r'(?:title:\s*|description:\s*(?:Some\()?|SectionHeader\()"((?:[^"\\]|\\.)*)"')
        count = 0
        for path in (CRATES / "settings_ui/src").rglob("*.rs"):
            for literal in pattern.findall(path.read_text(encoding="utf-8")):
                if literal:
                    count += 1
                    self.assertIn(json.loads('"' + literal + '"'), LABELS, path.name)
        self.assertGreater(count, 900)

    def test_messages(self):
        self.assertIn("恢复", LABELS["Are you sure you want to restore {}?"])
        self.assertIn("拒绝", LABELS["Always Deny"])
        self.assertEqual(LABELS['No settings match "{}"'].replace("{}", "测试{}"),
                         "没有与“测试{}”匹配的设置")


if __name__ == "__main__":
    unittest.main()
