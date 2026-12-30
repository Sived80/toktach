"""Tests for the documentation scanner and for the real documentation."""
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import check_docs as cd  # noqa: E402


class ScannerRules(unittest.TestCase):
    def kinds(self, text, denylist=()):
        return {kind for _, kind in cd.scan_text(text, denylist)}

    def test_clean_text_passes(self):
        self.assertEqual(cd.scan_text("Plain text, an endpoint like api.example.com/v1/x and #tag"), [])

    def test_any_link_with_a_scheme_is_found(self):
        for url in ("https://docs.example.com/page", "http://www.example.org/a/b", "http://127.0.0.1:11434/api"):
            self.assertEqual(self.kinds(f"see {url}"), {"external-link"}, url)
        self.assertEqual(self.kinds("see [x](https://example.com/y)"), {"external-link"})

    def test_only_the_address_of_the_program_itself_is_not_external(self):
        self.assertEqual(cd.scan_text("connect-src http://ipc.localhost\""), [])
        for url in ("http://ipc.localhost.example.com", "http://ipc.localhost@example.com", "http://ipc.localhost:80"):
            self.assertEqual(self.kinds(url), {"external-link"}, url)

    def test_bare_hostnames_and_endpoints_are_not_links(self):
        self.assertEqual(cd.scan_text("GET api.example.com/v1/balance and host 127.0.0.1"), [])

    def test_issue_references_are_found(self):
        self.assertEqual(self.kinds("fixed in #4512"), {"issue-reference"})
        self.assertEqual(self.kinds("Project#183 is open"), {"issue-reference"})
        self.assertEqual(cd.scan_text("Heading # 1 and item #7 and hex #ff00"), [])

    def test_denylisted_names_are_found_as_whole_words(self):
        words = ["alicedev", "bob-the-builder"]
        self.assertEqual(self.kinds("by AliceDev, 2026", words), {"developer-name"})
        self.assertEqual(self.kinds("bob-the-builder/tool", words), {"developer-name"})
        self.assertEqual(cd.scan_text("alicedevelopment is a different word", words), [])

    def test_findings_report_the_line_number(self):
        text = "\n".join(["ok", "ok", "see #1234", ""])
        self.assertEqual(cd.scan_text(text), [(3, "issue-reference")])

    def test_project_scan_skips_code_and_tests_but_reads_docs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "docs.md").write_text("see #9999", encoding="utf-8")
            (root / "tests").mkdir()
            (root / "tests" / "t.md").write_text("see #9999", encoding="utf-8")
            (root / "catalog").mkdir()
            (root / "catalog" / "x.json").write_text('{"s": "https://example.com/a"}', encoding="utf-8")
            errors = cd.scan_project(root)
            self.assertEqual(sorted(errors), ["catalog/x.json:1: external-link", "docs.md:1: issue-reference"])

    def test_the_address_of_the_versions_is_allowed_only_in_its_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src-tauri").mkdir()
            ours = root / cd.VERSIONS_FILE
            ours.write_text(f'"{cd.VERSIONS}"', encoding="utf-8")
            self.assertEqual(cd.scan_project(root), [])
            for other in (cd.VERSIONS + "/x", cd.VERSIONS.replace("toktach", "other"), "https://example.com"):
                ours.write_text(f'"{cd.VERSIONS}", "{other}"', encoding="utf-8")
                self.assertEqual(len(cd.scan_project(root)), 1, other)
            ours.write_text("", encoding="utf-8")
            (root / "docs.md").write_text(f'"{cd.VERSIONS}"', encoding="utf-8")
            self.assertEqual(cd.scan_project(root), ["docs.md:1: external-link"])

    def test_findings_do_not_echo_the_offending_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a.md").write_text("by secretname", encoding="utf-8")
            errors = cd.scan_project(root, ["secretname"])
            self.assertEqual(errors, ["a.md:1: developer-name"])
            self.assertNotIn("secretname", " ".join(errors))

    def test_denylist_loader_ignores_comments_and_missing_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "deny.txt"
            path.write_text("\n".join(["# comment", "", "name-one", "  name-two  "]), encoding="utf-8")
            self.assertEqual(cd.load_denylist(path), ["name-one", "name-two"])
            self.assertIsNone(cd.load_denylist(Path(tmp) / "missing.txt"))


class RealDocumentation(unittest.TestCase):
    def test_project_documentation_is_clean(self):
        denylist = cd.load_denylist() or ()
        self.assertEqual(cd.scan_project(ROOT, denylist), [])

    def test_local_denylist_is_ignored_and_optional(self):
        ignore = (ROOT / ".gitignore").read_text(encoding="utf-8")
        self.assertIn("denylist.local.txt", ignore)
        with tempfile.TemporaryDirectory() as tmp:
            self.assertIsNone(cd.load_denylist(Path(tmp) / "denylist.local.txt"))


if __name__ == "__main__":
    unittest.main()
