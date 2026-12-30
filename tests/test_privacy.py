"""Privacy checks must cover code, filenames and committed history without echoing data."""
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import check_privacy as privacy  # noqa: E402


class PrivacyRules(unittest.TestCase):
    def test_personal_terms_are_case_insensitive_and_never_reported(self):
        text = "Owned by PRIVATEPERSON at ExampleCompany"
        findings = privacy.scan_text(text, ("privateperson", "examplecompany"))
        self.assertEqual(findings, [(1, "personal-term")])
        self.assertNotIn("PRIVATEPERSON", str(findings))

    def test_personal_paths_are_blocked_in_both_separator_styles(self):
        for text in ("C:" + "\\Users\\" + "someone\\file", "C:" + "/Users/" + "someone/file",
                     "/home/" + "someone/file", "/Users/" + "someone/file", "\\\\" + "server\\share\\file"):
            self.assertIn((1, "personal-path"), privacy.scan_text(text), text)

    def test_synthetic_paths_and_reserved_emails_are_allowed(self):
        text = "C:/Users/x/AppData /home/x/test ~/.claude maintainers@example.invalid user@api.example.com"
        self.assertEqual(privacy.scan_text(text), [])

    def test_email_and_secrets_are_blocked(self):
        samples = [("owner@" + "private-company.net", "email"),
                   ("ghp_" + "X" * 40, "secret"),
                   ("github_pat_" + "Y" * 40, "secret"),
                   ("sk-ant-" + "Z" * 32, "secret"),
                   ("-----BEGIN " + "RSA PRIVATE KEY-----", "secret"),
                   ("eyJ" + "a" * 24 + "." + "b" * 24 + "." + "c" * 24, "secret")]
        for text, kind in samples:
            self.assertIn((1, kind), privacy.scan_text(text), kind)

    def test_filenames_are_scanned_without_echoing_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "privateperson.rs").write_text("fn main() {}", encoding="utf-8")
            findings = privacy.scan_files(root, ["privateperson.rs"], ("privateperson",))
            self.assertEqual(findings, ["file[1]:name: personal-term"])

    def test_all_text_types_are_scanned_and_binary_files_fail_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "source.rs").write_text("privateperson", encoding="utf-8")
            (root / "data.pdf").write_bytes(b"%PDF\x00\xff")
            findings = privacy.scan_files(root, ["source.rs", "data.pdf"], ("privateperson",))
            self.assertIn("file[1]:1: personal-term", findings)
            self.assertIn("file[2]: binary-or-unreadable", findings)

    def test_a_missing_file_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(privacy.scan_files(Path(tmp), ["missing.rs"]),
                             ["file[1]: binary-or-unreadable"])

    def test_others_can_sign_a_commit_and_the_owner_only_without_personal_terms(self):
        owner, other = privacy.OWNER, "Someone <someone@" + "mail.test>"
        for author, committer in ((owner, owner), (privacy.NEUTRAL_IDENTITY, owner),
                                  (other, "GitHub <noreply@" + "github.com>")):
            self.assertEqual(privacy.scan_identity(author, committer, ("privateperson",)), [])
        personal = "Someone <PrivatePerson@" + "mail.test>"
        self.assertEqual(privacy.scan_identity(personal, owner, ("privateperson",)), ["identity: personal-term"])
        self.assertEqual(privacy.scan_identity(owner, personal, ("privateperson",)), ["identity: personal-term"])

    def test_a_new_commit_of_the_owner_has_an_identity_of_the_owner(self):
        def git(args, root):
            self.assertEqual(args[0], "var")
            return identity.encode() + b" 1800000000 +0100\n"

        for identity, found in ((privacy.OWNER, []), (privacy.NEUTRAL_IDENTITY, []),
                                ("Someone <someone@" + "mail.test>", ["next commit: not an identity of the owner"])):
            self.assertEqual(privacy.scan_next_identity(ROOT, ("privateperson",), git), found)
        # Without the list of the owner it is the computer of somebody else.
        self.assertEqual(privacy.scan_next_identity(ROOT, (), git), [])

    def test_the_trailers_of_others_can_have_their_address_and_nothing_else_can(self):
        address = "someone@" + "mail.test"
        self.assertEqual(privacy.scan_message(
            f"Fix\n\nCo-authored-by: Some One <{address}>\nSigned-off-by: Some One <{address}>"), [])
        self.assertEqual(privacy.scan_message(f"Write to {address}"), [(1, "email")])
        self.assertEqual(privacy.scan_message("Co-authored-by: privateperson <a@b.invalid>", ("privateperson",)),
                         [(1, "personal-term")])
        self.assertEqual(privacy.scan_text("1+name@users.noreply.github.com"), [])

    def test_history_checks_old_blobs_and_messages(self):
        calls = []

        def git(args, root):
            calls.append(args)
            replies = {("rev-list", "--all"): b"c1\nc2\n",
                       ("show", "-s", "--format=%an <%ae>%x00%cn <%ce>%x00%B", "c1"):
                           b"Project Maintainers <maintainers@example.invalid>\x00"
                           b"Project Maintainers <maintainers@example.invalid>\x00clean",
                       ("show", "-s", "--format=%an <%ae>%x00%cn <%ce>%x00%B", "c2"):
                           b"Project Maintainers <maintainers@example.invalid>\x00"
                           b"Project Maintainers <maintainers@example.invalid>\x00privateperson",
                       ("ls-tree", "-rz", "--full-tree", "c1"): b"100644 blob b1\told.rs\x00",
                       ("ls-tree", "-rz", "--full-tree", "c2"): b"100644 blob b2\tnew.rs\x00",
                       ("cat-file", "blob", "b1"): b"privateperson",
                       ("cat-file", "blob", "b2"): b"clean"}
            return replies[tuple(args)]

        count, findings = privacy.scan_history(ROOT, ("privateperson",), git)
        self.assertEqual(count, 2)
        self.assertTrue(any("message" in finding for finding in findings))
        self.assertTrue(any("blob" in finding for finding in findings))
        self.assertIn(["cat-file", "blob", "b1"], calls)

    def test_index_checks_staged_content_instead_of_the_working_copy(self):
        def git(args, root):
            if args == ["ls-files", "--stage", "-z"]:
                return b"100644 staged 0\tclean.rs\x00"
            self.assertEqual(args, ["cat-file", "blob", "staged"])
            return b"privateperson"

        count, findings = privacy.scan_index(ROOT, ("privateperson",), git)
        self.assertEqual(count, 1)
        self.assertEqual(findings, ["staged[1]:1: personal-term"])


if __name__ == "__main__":
    unittest.main()
