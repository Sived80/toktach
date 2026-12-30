"""The description of the last version, that the installed programs read to know of an update."""
import base64
import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import latest  # noqa: E402

NAME = "TokTach_1.2.3_x64-setup.exe"
ADDRESS = "https://example.com/some/app/releases/latest/download/latest.json"


def signature(version="1.2.3", name=NAME):
    text = f"untrusted comment: x\nAAAA\ntrusted comment: timestamp:1\tfile:{name}\tversion:{version}\nBBBB\n"
    return base64.b64encode(text.encode()).decode()


class Latest(unittest.TestCase):
    def test_it_names_the_file_of_that_version_and_its_signature(self):
        told = json.loads(latest.describe("1.2.3", NAME, signature() + "\n", "First.\n", ADDRESS))
        self.assertEqual(told, {"version": "1.2.3", "notes": "First.", "platforms": {"windows-x86_64": {
            "url": f"https://example.com/some/app/releases/download/v1.2.3/{NAME}", "signature": signature()}}})

    def test_a_signature_of_something_else_is_refused(self):
        old = "TokTach_1.2.2_x64-setup.exe"
        for name, signed in ((NAME, signature("1.2.2")), (NAME, signature("1.2.33")), (NAME, signature(name=old)),
                             (NAME, "not a signature"), (NAME, ""), (old, signature(name=old)), ("other.zip", signature(name="other.zip"))):
            with self.assertRaises(ValueError, msg=(name, signed)):
                latest.describe("1.2.3", name, signed, "", ADDRESS)

    def test_the_version_is_three_plain_numbers(self):
        for version in ("1.2", "v1.2.3", "1.2.3-beta", "01.2.3", ""):
            with self.assertRaises(ValueError, msg=version):
                latest.describe(version, f"TokTach_{version}_x64-setup.exe", signature(version), "", ADDRESS)

    def test_the_address_must_be_that_of_the_last_release(self):
        with self.assertRaises(ValueError):
            latest.describe("1.2.3", NAME, signature(), "", "https://example.com/latest.json")

    def test_every_part_of_the_project_has_the_same_version(self):
        found = latest.versions(ROOT)
        self.assertGreaterEqual(len(found), 7)
        self.assertEqual(len(set(found.values())), 1, found)


if __name__ == "__main__":
    unittest.main()
