"""The list of components shown by the program must be the true one."""
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import components as co  # noqa: E402

TREE = "toktach v0.0.1 (some/folder)|\nserde v1.0.0|MIT OR Apache-2.0\nserde v1.0.0|MIT OR Apache-2.0 (*)\nserde v2.0.0|MIT\n"


class Components(unittest.TestCase):
    def test_the_packages_of_the_project_are_left_out_and_versions_are_kept_apart(self):
        self.assertEqual(co.components(TREE), {("serde", "1.0.0", "MIT OR Apache-2.0"), ("serde", "2.0.0", "MIT")})

    def test_the_page_has_one_line_for_each(self):
        text = co.page(co.components(TREE), "9.8.7", "GPL-3.0-only", "Copyright (C) 2026 Someone")
        self.assertIn("serde | 1.0.0 | MIT OR Apache-2.0\nserde | 2.0.0 | MIT\n`;", text)
        self.assertIn('version: "9.8.7"', text)
        self.assertIn('license: "GPL-3.0-only"', text)
        self.assertIn('copyright: "Copyright \u00a9 2026 Someone"', text)

    def test_the_list_in_the_program_is_up_to_date(self):
        self.assertTrue(co.PAGE.read_text(encoding="utf-8") == co.current(), "run tools/components.py")

    def test_every_component_declares_a_license(self):
        lines = [line for line in co.PAGE.read_text(encoding="utf-8").splitlines() if line.count(" | ") == 2]
        self.assertGreater(len(lines), 100)
        self.assertEqual([line for line in lines if line.endswith("| ")], [])


if __name__ == "__main__":
    unittest.main()
