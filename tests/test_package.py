"""The program is made without the folders of who makes it, and nothing with them goes on."""
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import package  # noqa: E402

HOME = Path("C:/Users/example")


class Package(unittest.TestCase):
    def test_every_folder_of_this_computer_has_another_name(self):
        flags = package.flags(HOME, HOME / ".cargo", HOME / "work" / "project", "")
        self.assertEqual(flags.split("\x1f"), [
            f"--remap-path-prefix={HOME}=home",
            f"--remap-path-prefix={HOME / '.cargo'}=cargo",
            f"--remap-path-prefix={HOME / 'work' / 'project'}=toktach"])

    def test_the_flags_already_there_stay(self):
        self.assertTrue(package.flags(HOME, HOME, HOME, "-Cdebuginfo=0").startswith("-Cdebuginfo=0\x1f"))

    def test_a_folder_is_found_however_it_is_written(self):
        for text in ("C:\\Users\\example\\x", "c:/users/EXAMPLE/x", "C:\\\\Users\\\\example\\\\x", "D:\\Users\\x\\x"):
            for code in ("utf-8", "utf-16-le"):
                self.assertEqual(package.traces(b"\x01" + text.encode(code) + b"\x00", HOME), 1, (text, code))
        self.assertEqual(package.traces(b"/home/example/x", Path("/home/example")), 1)

    def test_the_new_names_are_no_trace(self):
        self.assertEqual(package.traces(b"cargo\\registry\\src\\a.rs toktach\\src\\main.rs C:\\Windows", HOME), 0)

    def test_a_program_with_a_trace_is_refused_without_saying_it(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "program"
            program.write_bytes(b"C:\\Users\\example\\x")
            told = package.refusal([program], HOME)
            self.assertIn("program", told)
            self.assertNotIn("example", told)
            program.write_bytes(b"clean")
            self.assertIsNone(package.refusal([program], HOME))

    def test_nothing_looked_at_is_refused(self):
        self.assertIsNotNone(package.refusal([], HOME))


if __name__ == "__main__":
    unittest.main()
