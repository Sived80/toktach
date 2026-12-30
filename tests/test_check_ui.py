"""The interface and the core must stay apart: tests of the check and of the real tree."""
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import check_ui as cu  # noqa: E402


class Tree(unittest.TestCase):
    def problems(self, files):
        with tempfile.TemporaryDirectory() as folder:
            for name, text in files.items():
                path = Path(folder) / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
            return cu.boundary_problems(folder)[1]

    def test_a_clean_tree_has_no_problem(self):
        files = {"ui/src/a.js": 'import { b } from "./b.js";\n', "ui/src/b.js": "export const b = 1;\n",
                 "crates/core/src/lib.rs": "// builds a gui/ and draws nothing\n"}
        self.assertEqual(self.problems(files), [])

    def test_the_interface_cannot_name_the_core_or_a_host(self):
        for text in ("monitor_core", "monitor-cli", "../../crates/x", "../../catalog/x.json", "window.__TAURI__",
                     "@tauri-apps/api"):
            self.assertEqual(len(self.problems({"ui/src/a.js": f'const x = "{text}";\n'})), 1, text)

    def test_the_interface_cannot_use_the_network_storage_or_raw_html(self):
        for text in ("fetch('x')", "new WebSocket(x)", "new XMLHttpRequest()", "navigator.sendBeacon(x)",
                     "node.innerHTML = x", "eval(x)", "localStorage.a", "'https://example.invalid/x.js'"):
            self.assertEqual(len(self.problems({"ui/src/a.js": text + "\n"})), 1, text)

    def test_imports_stay_relative_and_inside_the_source(self):
        for target in ("lodash", "../../crates.js", "../preview/samples.js", "/x.js"):
            self.assertTrue(self.problems({"ui/src/a.js": f'import x from "{target}";\n'}), target)
        self.assertEqual(self.problems({"ui/tests/a.test.js": 'import { test } from "node:test";\n'}), [])
        self.assertTrue(self.problems({"ui/src/a.js": 'import { test } from "node:test";\n'}))
        self.assertEqual(self.problems({"ui/preview/p.js": 'import x from "../src/index.js";\n'}), [])

    def test_the_core_cannot_name_the_interface(self):
        for name in ("crates/core/src/lib.rs", "crates/cli/Cargo.toml", "Cargo.toml"):
            self.assertEqual(len(self.problems({name: 'include_str!("../../ui/src/a.js")\n'})), 1, name)

    def test_packages_cannot_be_added_quietly(self):
        self.assertTrue(self.problems({"ui/package.json": '{"dependencies": {"x": "1"}}\n'}))
        self.assertTrue(self.problems({"ui/package.json": '{"devDependencies": {"x": "1"}}\n'}))

    def test_the_real_tree_is_clean_and_was_examined(self):
        examined, problems = cu.boundary_problems(ROOT)
        self.assertEqual(problems, [])
        self.assertGreater(examined, 40)


class NodeSummary(unittest.TestCase):
    def test_counts_are_read_from_the_report(self):
        report = "ok 1 - x\n# tests 3\n# pass 2\n# fail 1\n# cancelled 0\n# skipped 0\n# todo 0\n"
        self.assertEqual(cu.node_summary(report), {"pass": 2, "fail": 1, "cancelled": 0, "skipped": 0, "todo": 0})
        self.assertEqual(cu.node_summary("")["pass"], 0)


if __name__ == "__main__":
    unittest.main()
