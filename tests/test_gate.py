"""Tests for tools/gate.py (written before the gate itself)."""
import ast
import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import gate  # noqa: E402


def func(source):
    return ast.parse(source).body[0]


def ifs(count):
    """A function with `count` independent if statements."""
    body = "".join(f"    if x == {i}:\n        pass\n" for i in range(count))
    return f"def g(x):\n{body}"


def nested_ifs(depth):
    lines = ["def g(x):"]
    for level in range(depth):
        lines.append("    " * (level + 1) + "if x:")
    lines.append("    " * (depth + 1) + "pass")
    return "\n".join(lines) + "\n"


MIXED = """
def f(a, b):
    if a and b:
        for i in a:
            pass
    while b:
        b -= 1
    try:
        pass
    except ValueError:
        pass
    return [x for x in a if x]
"""


class Measures(unittest.TestCase):
    def test_a_plain_function_has_complexity_one(self):
        self.assertEqual(gate.branch_count(func("def f(a):\n    return a\n")), 1)

    def test_every_decision_point_counts(self):
        self.assertEqual(gate.branch_count(func(MIXED)), 8)

    def test_nested_functions_are_measured_on_their_own(self):
        source = "def outer():\n    def inner(x):\n        if x:\n            pass\n    return inner\n"
        outer = func(source)
        self.assertEqual(gate.branch_count(outer), 1)
        self.assertEqual(sorted(name for name, _ in gate.iter_functions(source)), ["inner", "outer"])

    def test_nesting_depth_counts_compound_statements_on_a_path(self):
        self.assertEqual(gate.nesting_depth(func(nested_ifs(1))), 1)
        self.assertEqual(gate.nesting_depth(func(nested_ifs(4))), 4)
        self.assertEqual(gate.nesting_depth(func(ifs(5))), 1)


class SilentExcepts(unittest.TestCase):
    def test_swallowing_handlers_are_found(self):
        self.assertEqual(gate.silent_excepts("try:\n    x = 1\nexcept Exception:\n    pass\n"), [3])
        self.assertEqual(gate.silent_excepts("def f():\n    try:\n        return 1\n    except:\n        return []\n"), [4])

    def test_named_expected_exceptions_are_allowed(self):
        self.assertEqual(gate.silent_excepts("try:\n    x = 1\nexcept ValueError:\n    pass\n"), [])

    def test_broad_handlers_that_log_or_reraise_are_allowed(self):
        logged = "import logging\ntry:\n    x = 1\nexcept Exception as e:\n    logging.debug(e)\n"
        reraised = "try:\n    x = 1\nexcept Exception:\n    raise\n"
        self.assertEqual(gate.silent_excepts(logged), [])
        self.assertEqual(gate.silent_excepts(reraised), [])


class UnittestSummary(unittest.TestCase):
    def test_a_clean_run(self):
        self.assertEqual(gate.parse_unittest_summary("Ran 5 tests in 0.1s\n\nOK\n"), {"ran": 5, "ok": True, "skipped": 0})

    def test_skipped_tests_are_reported(self):
        summary = gate.parse_unittest_summary("Ran 5 tests in 0.1s\n\nOK (skipped=2)\n")
        self.assertEqual((summary["ok"], summary["skipped"]), (True, 2))

    def test_failures_and_empty_output_are_not_ok(self):
        self.assertFalse(gate.parse_unittest_summary("Ran 3 tests in 0.0s\n\nFAILED (failures=1)\n")["ok"])
        self.assertEqual(gate.parse_unittest_summary(""), {"ran": 0, "ok": False, "skipped": 0})


class ProjectBuilder:
    """Builds a throw-away project folder for a test (mixed in with a TestCase)."""

    def project(self, files):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        for name, text in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return root


class Checks(ProjectBuilder, unittest.TestCase):
    def test_complexity_threshold_is_ten(self):
        ok = gate.check_complexity(self.project({"tools/a.py": ifs(9)}))
        bad = gate.check_complexity(self.project({"tools/a.py": ifs(10)}))
        self.assertTrue(ok.ok)
        self.assertFalse(bad.ok)
        self.assertEqual(ok.count, 1)

    def test_nesting_threshold_is_four(self):
        self.assertTrue(gate.check_complexity(self.project({"tools/a.py": nested_ifs(4)})).ok)
        self.assertFalse(gate.check_complexity(self.project({"tools/a.py": nested_ifs(5)})).ok)

    def test_findings_name_file_and_function_but_not_code(self):
        result = gate.check_complexity(self.project({"tools/a.py": ifs(12)}))
        self.assertTrue(any("tools/a.py" in p and "g" in p for p in result.problems))

    def test_compile_check_finds_syntax_errors(self):
        self.assertTrue(gate.check_compile(self.project({"tools/a.py": "x = 1\n"})).ok)
        self.assertFalse(gate.check_compile(self.project({"tools/a.py": "def (:\n"})).ok)

    def test_silent_except_check_scans_the_project(self):
        bad = self.project({"tools/a.py": "try:\n    x = 1\nexcept Exception:\n    pass\n"})
        self.assertFalse(gate.check_silent_except(bad).ok)

    def test_docs_check_reports_links(self):
        self.assertTrue(gate.check_docs(self.project({"NOTE.md": "plain text\n"})).ok)
        self.assertFalse(gate.check_docs(self.project({"NOTE.md": "see https://example.com/x\n"})).ok)


class Verdict(unittest.TestCase):
    def test_green_needs_every_check_ok_and_non_empty(self):
        green = [gate.CheckResult("a", True, 3, []), gate.CheckResult("b", True, 1, [])]
        self.assertEqual(gate.verdict(green), (True, []))

    def test_a_failed_check_makes_it_red(self):
        results = [gate.CheckResult("a", True, 3, []), gate.CheckResult("b", False, 1, ["broken"])]
        ok, reasons = gate.verdict(results)
        self.assertFalse(ok)
        self.assertTrue(any("b" in r for r in reasons))

    def test_a_check_that_examined_nothing_is_inert_and_makes_it_red(self):
        ok, reasons = gate.verdict([gate.CheckResult("a", True, 0, [])])
        self.assertFalse(ok)
        self.assertTrue(any("inert" in r for r in reasons))

    def test_run_gate_prints_the_verdict_and_returns_the_exit_code(self):
        def green(root):
            return gate.CheckResult("one", True, 1, [])

        def red(root):
            return gate.CheckResult("two", False, 1, ["problem here"])

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(gate.run_gate(ROOT, [("one", green)]), 0)
            self.assertEqual(gate.run_gate(ROOT, [("one", green), ("two", red)]), 1)
        text = out.getvalue()
        self.assertIn("GATE GREEN", text)
        self.assertIn("GATE RED", text)
        self.assertLess(text.index("one"), text.index("two"))


CARGO_OK = (
    "running 3 tests\n"
    "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
)


def fake_runner(returncode, output):
    """A stand-in for running a command: records the command and returns a fixed outcome."""
    calls = []

    def run(command, cwd):
        calls.append(command)
        return returncode, output

    run.calls = calls
    return run


class CargoSummary(unittest.TestCase):
    def test_counts_are_summed_over_all_test_binaries(self):
        text = CARGO_OK + CARGO_OK.replace("3 passed", "4 passed")
        self.assertEqual(gate.parse_cargo_test_summary(text), {"passed": 7, "failed": 0, "ignored": 0})

    def test_failures_and_ignored_tests_are_reported(self):
        failed = "test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n"
        ignored = "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n"
        self.assertEqual(gate.parse_cargo_test_summary(failed)["failed"], 1)
        self.assertEqual(gate.parse_cargo_test_summary(ignored)["ignored"], 1)

    def test_no_output_means_nothing_ran(self):
        self.assertEqual(gate.parse_cargo_test_summary(""), {"passed": 0, "failed": 0, "ignored": 0})


class RustChecks(ProjectBuilder, unittest.TestCase):
    def rust_project(self):
        return self.project({"crates/core/src/lib.rs": "pub fn f() {}\n"})

    def test_rust_files_are_found_outside_the_build_folder(self):
        root = self.project({"crates/a/src/lib.rs": "", "target/debug/build.rs": "", "tools/x.py": ""})
        self.assertEqual([p.name for p in gate.rust_files(root)], ["lib.rs"])

    def test_fmt_runs_a_check_and_passes_when_the_command_succeeds(self):
        runner = fake_runner(0, "")
        result = gate.check_rust_fmt(self.rust_project(), runner)
        self.assertEqual((result.ok, result.count), (True, 1))
        self.assertIn("--check", runner.calls[0])

    def test_fmt_fails_when_the_command_fails(self):
        self.assertFalse(gate.check_rust_fmt(self.rust_project(), fake_runner(1, "Diff in lib.rs")).ok)

    def test_clippy_treats_warnings_as_errors(self):
        runner = fake_runner(0, "")
        self.assertTrue(gate.check_rust_clippy(self.rust_project(), runner).ok)
        self.assertIn("warnings", runner.calls[0])
        self.assertIn("-D", runner.calls[0])

    def test_clippy_failures_report_the_diagnostic_lines(self):
        result = gate.check_rust_clippy(self.rust_project(), fake_runner(101, "noise\nwarning: unused variable\n"))
        self.assertFalse(result.ok)
        self.assertTrue(any("warning" in p for p in result.problems))

    def test_rust_tests_need_tests_that_ran_and_none_ignored(self):
        root = self.rust_project()
        good = gate.check_rust_tests(root, fake_runner(0, CARGO_OK))
        self.assertEqual((good.ok, good.count), (True, 3))
        ignored = CARGO_OK.replace("0 ignored", "1 ignored")
        self.assertFalse(gate.check_rust_tests(root, fake_runner(0, ignored)).ok)
        none_ran = CARGO_OK.replace("3 passed", "0 passed")
        self.assertFalse(gate.check_rust_tests(root, fake_runner(0, none_ran)).ok)
        self.assertFalse(gate.check_rust_tests(root, fake_runner(101, CARGO_OK)).ok)

    def test_a_project_without_rust_files_examines_nothing(self):
        empty = self.project({"tools/x.py": ""})
        self.assertEqual(gate.check_rust_fmt(empty, fake_runner(0, "")).count, 0)

    def test_locked_packages_are_counted(self):
        lock = '[[package]]\nname = "a"\nversion = "1"\n\n[[package]]\nname = "b"\nversion = "2"\n'
        self.assertEqual(gate.count_locked_packages(self.project({"Cargo.lock": lock})), 2)
        self.assertEqual(gate.count_locked_packages(self.project({"x.txt": ""})), 0)

    def test_audit_denies_warnings_and_fails_when_the_command_fails(self):
        root = self.project({"Cargo.lock": '[[package]]\nname = "a"\nversion = "1"\n'})
        runner = fake_runner(0, "")
        good = gate.check_rust_audit(root, runner)
        self.assertEqual((good.ok, good.count), (True, 1))
        self.assertIn("audit", runner.calls[0])
        self.assertIn("--deny", runner.calls[0])
        bad = gate.check_rust_audit(root, fake_runner(1, "Crate: x\nID: RUSTSEC-2026-0001\nerror: 1 vulnerability found!\n"))
        self.assertFalse(bad.ok)
        self.assertTrue(any("RUSTSEC" in p for p in bad.problems))

    def test_audit_without_a_lock_file_examines_nothing(self):
        result = gate.check_rust_audit(self.project({"x.txt": ""}), fake_runner(0, ""))
        self.assertEqual(result.count, 0)

    def test_the_real_workspace_has_rust_files(self):
        self.assertGreater(len(gate.rust_files(ROOT)), 0)


class NetworkExit(ProjectBuilder, unittest.TestCase):
    """Network access lives in crates/http (plus listed exceptions); nowhere else."""

    def test_a_socket_in_the_core_is_refused_and_named(self):
        root = self.project({"crates/core/src/a.rs": "fn f() {\n    let s = TcpStream::connect(a);\n}\n"})
        result = gate.check_network_exit(root)
        self.assertFalse(result.ok)
        self.assertTrue(any("crates/core/src/a.rs:2" in p for p in result.problems))

    def test_sockets_and_udp_and_listeners_are_all_refused(self):
        for token in ("TcpListener::bind(a)", "UdpSocket::bind(a)"):
            root = self.project({"crates/core/src/a.rs": f"fn f() {{ {token}; }}\n"})
            self.assertFalse(gate.check_network_exit(root).ok, token)

    def test_a_download_tool_started_as_a_process_is_refused(self):
        root = self.project({"crates/core/src/a.rs": 'fn f() { Command::new("curl"); }\n'})
        self.assertFalse(gate.check_network_exit(root).ok)

    def test_the_transport_crate_may_use_the_network(self):
        files = {"crates/http/src/lib.rs": "fn f() { TcpStream::connect(a); }\n",
                 "crates/http/Cargo.toml": 'ureq = { version = "3" }\n'}
        self.assertTrue(gate.check_network_exit(self.project(files)).ok)

    def test_the_listed_exception_is_the_local_port_probe_only(self):
        text = "fn f() { TcpStream::connect_timeout(a, t); }\n"
        self.assertTrue(gate.check_network_exit(self.project({"crates/reader/src/probe.rs": text})).ok)
        self.assertFalse(gate.check_network_exit(self.project({"crates/cli/src/other.rs": text})).ok)

    def test_no_library_with_a_network_of_its_own_is_allowed_in_the_window(self):
        for name in ("tauri-plugin-updater", "reqwest"):
            text = f'[dependencies]\n{name} = "2"\n'
            self.assertFalse(gate.check_network_exit(self.project({"src-tauri/Cargo.toml": text})).ok, name)

    def test_an_http_library_in_another_manifest_is_refused(self):
        for name in ("ureq", "reqwest", "native-tls", "hyper"):
            root = self.project({"crates/core/Cargo.toml": f'[dependencies]\n{name} = "1"\n'})
            result = gate.check_network_exit(root)
            self.assertFalse(result.ok, name)
            self.assertTrue(any("crates/core/Cargo.toml" in p for p in result.problems))

    def test_comments_and_test_folders_are_not_scanned(self):
        files = {"crates/core/src/a.rs": "// no TcpStream here\nfn f() {}\n",
                 "crates/core/tests/server.rs": "fn f() { TcpListener::bind(a); }\n"}
        self.assertTrue(gate.check_network_exit(self.project(files)).ok)

    def test_a_project_without_rust_sources_examines_nothing(self):
        self.assertEqual(gate.check_network_exit(self.project({"tools/x.py": ""})).count, 0)

    def test_the_count_is_the_sources_and_manifests_looked_at(self):
        files = {"crates/core/src/a.rs": "fn f() {}\n", "crates/core/Cargo.toml": "[package]\n"}
        self.assertEqual(gate.check_network_exit(self.project(files)).count, 2)


class Resources(unittest.TestCase):
    def test_limits_are_applied_without_raising(self):
        info = gate.limit_resources(max_cores=4)
        self.assertLessEqual(info["cores"], 4)
        self.assertGreaterEqual(info["cores"], 1)
        self.assertIn(info["priority"], ("low", "unchanged"))


class RealProject(unittest.TestCase):
    """The gate must be green on this very project (the tests check is left out: it would recurse)."""

    def test_the_project_passes_the_static_checks(self):
        for check in (gate.check_compile, gate.check_silent_except, gate.check_complexity,
                      gate.check_docs, gate.check_catalog, gate.check_network_exit):
            result = check(ROOT)
            self.assertTrue(result.ok, f"{result.name}: {result.problems}")
            self.assertGreater(result.count, 0, f"{result.name} examined nothing")


if __name__ == "__main__":
    unittest.main()
