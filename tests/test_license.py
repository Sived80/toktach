"""The license of the project: its true text, and the same name everywhere."""
import hashlib
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NAME = "GPL-3.0-only"
OWNER = "Sived80"
# Of the text as its authors publish it.
TEXT = "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"


def read(name):
    return (ROOT / name).read_text(encoding="utf-8")


class License(unittest.TestCase):
    def test_the_text_is_the_true_one(self):
        self.assertEqual(hashlib.sha256(read("LICENSE").encode("utf-8")).hexdigest(), TEXT)

    def test_every_part_names_it(self):
        manifests = [ROOT / "src-tauri" / "Cargo.toml", *(ROOT / "crates").glob("*/Cargo.toml")]
        self.assertEqual(len(manifests), 5)
        for path in manifests:
            self.assertIn(f'\nlicense = "{NAME}"\n', path.read_text(encoding="utf-8"), path.parent.name)
        self.assertEqual(json.loads(read("ui/package.json"))["license"], NAME)
        self.assertIn(NAME, read("src-tauri/page/host/about.js"))
        self.assertIn(NAME, read("README.md"))

    def test_one_owner_is_named_everywhere(self):
        bundle = json.loads(read("src-tauri/tauri.conf.json"))["bundle"]
        self.assertEqual((bundle["publisher"], bundle["copyright"]), (OWNER, f"Copyright (C) 2026 {OWNER}"))
        self.assertIn(f"Copyright (C) 2026 {OWNER}\n", read("README.md"))
        self.assertIn(f"2026 {OWNER}", read("src-tauri/page/host/about.js"))

    def test_the_installer_carries_the_texts(self):
        bundle = json.loads(read("src-tauri/tauri.conf.json"))["bundle"]
        self.assertEqual(bundle["license"], NAME)
        for source in ("../LICENSE", "gen/licenses.txt", "gen/rust-library.html"):
            self.assertIn(source, bundle["resources"])


if __name__ == "__main__":
    unittest.main()
