"""Quality gate for the project's own code, documents and catalog (standard library only).

Run it before every commit:   python -B tools/gate.py

It never says green without proof: a check that examined nothing is reported as inert and
makes the gate red. Checks, in order: syntax, silent exception handlers, function complexity
and nesting, documents (links, issue numbers, names), catalog, the single network exit (no socket
or HTTP library outside crates/http except a listed exception), the Python unit tests (none may be
skipped), the separation of the interface from the core and the interface tests (needs node), then the
Rust formatting, lints (warnings are errors), tests (none ignored) and the security
advisories for the locked dependencies (needs cargo-audit and the network). The
process is limited to a few cores and a low priority, as the project rules ask.
"""
import ast
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_catalog as _catalog  # noqa: E402
import check_docs as _docs  # noqa: E402
import check_privacy as _privacy  # noqa: E402
import check_ui as _ui  # noqa: E402

MAX_COMPLEXITY = 10
MAX_NESTING = 4
MAX_SHOWN = 20
SCAN_DIRS = ("tools", "tests")
TEST_TIMEOUT_SECONDS = 600
CARGO_JOBS = 2
RUST_DIRS = ("crates", "src-tauri")
CARGO_RESULT_RE = re.compile(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored")
DIAGNOSTIC_RE = re.compile(r"^(error|warning)\b")
AUDIT_LINE_RE = re.compile(r"^(error|warning|Crate:|ID:|Title:)")
COMPOUND = (ast.If, ast.For, ast.AsyncFor, ast.While, ast.Try, ast.With, ast.AsyncWith)
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)
BROAD_EXCEPTIONS = {"Exception", "BaseException"}


@dataclass
class CheckResult:
    name: str
    ok: bool
    count: int
    problems: list = field(default_factory=list)


# ---------------------------------------------------------------- measures

def iter_functions(source):
    """Every function in `source` as (name, node), nested ones included."""
    return [(n.name, n) for n in ast.walk(ast.parse(source)) if isinstance(n, FUNCTIONS)]


def _own_nodes(function):
    """Every node of a function except those inside nested functions or lambdas."""
    stack = list(ast.iter_child_nodes(function))
    while stack:
        node = stack.pop()
        yield node
        if not isinstance(node, FUNCTIONS + (ast.Lambda,)):
            stack.extend(ast.iter_child_nodes(node))


def _weight(node):
    if isinstance(node, (ast.If, ast.IfExp, ast.For, ast.AsyncFor, ast.While, ast.ExceptHandler)):
        return 1
    if isinstance(node, ast.BoolOp):
        return len(node.values) - 1
    if isinstance(node, ast.comprehension):
        return 1 + len(node.ifs)
    return 0


def branch_count(function):
    """Cyclomatic complexity: one plus the number of decision points."""
    return 1 + sum(_weight(node) for node in _own_nodes(function))


def _blocks(statement):
    """Statement lists nested directly under a compound statement (an elif chain is one level)."""
    if isinstance(statement, ast.If):
        blocks, orelse = [statement.body], statement.orelse
        while len(orelse) == 1 and isinstance(orelse[0], ast.If):
            blocks.append(orelse[0].body)
            orelse = orelse[0].orelse
        return blocks + [orelse]
    blocks = [getattr(statement, name) for name in ("body", "orelse", "finalbody") if hasattr(statement, name)]
    return blocks + [handler.body for handler in getattr(statement, "handlers", [])]


def _depth(statements):
    deepest = 0
    for statement in statements:
        if isinstance(statement, COMPOUND):
            inner = max((_depth(block) for block in _blocks(statement)), default=0)
            deepest = max(deepest, 1 + inner)
    return deepest


def nesting_depth(function):
    """Deepest chain of nested compound statements (if, for, while, try, with)."""
    return _depth(function.body)


# ---------------------------------------------------------------- silent handlers

def _names(node):
    if isinstance(node, ast.Name):
        return {node.id}
    if isinstance(node, ast.Tuple):
        return {element.id for element in node.elts if isinstance(element, ast.Name)}
    return set()


def _is_broad(handler):
    return handler.type is None or bool(BROAD_EXCEPTIONS & _names(handler.type))


def _acts_on_error(handler):
    return any(isinstance(node, (ast.Call, ast.Raise)) for statement in handler.body for node in ast.walk(statement))


def silent_excepts(source):
    """Line numbers of broad handlers that neither log, call anything nor re-raise."""
    handlers = (n for n in ast.walk(ast.parse(source)) if isinstance(n, ast.ExceptHandler))
    return sorted(h.lineno for h in handlers if _is_broad(h) and not _acts_on_error(h))


# ---------------------------------------------------------------- unit test output

def parse_unittest_summary(text):
    ran = re.search(r"Ran (\d+) tests?", text)
    skipped = re.search(r"skipped=(\d+)", text)
    return {
        "ran": int(ran.group(1)) if ran else 0,
        "ok": re.search(r"^OK\b", text, re.MULTILINE) is not None,
        "skipped": int(skipped.group(1)) if skipped else 0,
    }


# ---------------------------------------------------------------- checks

def _python_files(root):
    for folder in SCAN_DIRS:
        for path in sorted((Path(root) / folder).rglob("*.py")):
            if "__pycache__" not in path.parts:
                yield path


def _relative(root, path):
    return path.relative_to(root).as_posix()


def check_compile(root):
    problems, files = [], list(_python_files(root))
    for path in files:
        try:
            compile(path.read_text(encoding="utf-8"), str(path), "exec")
        except SyntaxError as error:
            problems.append(f"{_relative(root, path)}:{error.lineno}: syntax error")
    return CheckResult("compile", not problems, len(files), problems)


def check_silent_except(root):
    problems, files = [], list(_python_files(root))
    for path in files:
        try:
            lines = silent_excepts(path.read_text(encoding="utf-8"))
        except SyntaxError:
            continue
        problems += [f"{_relative(root, path)}:{n}: silent except" for n in lines]
    return CheckResult("silent_except", not problems, len(files), problems)


def _function_problems(rel, name, node):
    problems = []
    complexity, nesting = branch_count(node), nesting_depth(node)
    if complexity > MAX_COMPLEXITY:
        problems.append(f"{rel}:{node.lineno} {name}: complexity {complexity} > {MAX_COMPLEXITY}")
    if nesting > MAX_NESTING:
        problems.append(f"{rel}:{node.lineno} {name}: nesting {nesting} > {MAX_NESTING}")
    return problems


def check_complexity(root):
    problems, examined = [], 0
    for path in _python_files(root):
        try:
            functions = iter_functions(path.read_text(encoding="utf-8"))
        except SyntaxError:
            continue
        examined += len(functions)
        for name, node in functions:
            problems += _function_problems(_relative(root, path), name, node)
    return CheckResult("complexity", not problems, examined, problems)


def check_docs(root):
    denylist = _docs.load_denylist(Path(root) / "tools" / "denylist.local.txt") or ()
    problems = _docs.scan_project(Path(root), denylist)
    return CheckResult("docs", not problems, len(list(_docs.doc_files(root))), problems)


def check_catalog(root):
    entries, problems = _catalog.load_catalog(Path(root) / "catalog")
    return CheckResult("catalog", not problems, len(entries), problems)


def check_privacy(root):
    names = _privacy.tracked_names(root)
    problems = _privacy.scan_files(root, names, _privacy.load_terms(root))
    return CheckResult("privacy", not problems, len(names), problems)


def check_tests(root):
    command = [sys.executable, "-B", "-I", "-m", "unittest", "discover", "-s", "tests"]
    run = subprocess.run(command, cwd=root, capture_output=True, text=True, timeout=TEST_TIMEOUT_SECONDS)
    summary = parse_unittest_summary(run.stdout + run.stderr)
    problems = [line for line in (run.stdout + run.stderr).splitlines() if re.match(r"(FAIL|ERROR):", line)]
    if summary["skipped"]:
        problems.append(f"{summary['skipped']} tests were skipped: none may be skipped")
    ok = summary["ok"] and summary["ran"] > 0 and not summary["skipped"]
    return CheckResult("tests", ok, summary["ran"], problems)


# ---------------------------------------------------------------- rust checks

def run_command(command, cwd):
    """Run a command with the cargo job limit; return (exit code, combined output)."""
    env = {**os.environ, "CARGO_BUILD_JOBS": str(CARGO_JOBS)}
    try:
        run = subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True,
                             timeout=TEST_TIMEOUT_SECONDS)
    except FileNotFoundError:
        return 127, f"command not found: {command[0]}"
    return run.returncode, run.stdout + run.stderr


def rust_files(root):
    found = []
    for folder in RUST_DIRS:
        found += [p for p in sorted((Path(root) / folder).rglob("*.rs")) if "target" not in p.parts]
    return found


def parse_cargo_test_summary(text):
    """Sum the passed, failed and ignored counts over every test binary in the output."""
    totals = {"passed": 0, "failed": 0, "ignored": 0}
    for passed, failed, ignored in CARGO_RESULT_RE.findall(text):
        totals["passed"] += int(passed)
        totals["failed"] += int(failed)
        totals["ignored"] += int(ignored)
    return totals


def _diagnostics(output):
    return [line for line in output.splitlines() if DIAGNOSTIC_RE.match(line)][:MAX_SHOWN]


def _cargo_check(name, root, command, runner):
    code, output = (runner or run_command)(command, root)
    problems = _diagnostics(output) if code else []
    if code and not problems:
        problems = [f"{name} exited with code {code}"]
    return CheckResult(name, code == 0, len(rust_files(root)), problems)


def check_rust_fmt(root, runner=None):
    return _cargo_check("rust_fmt", root, ["cargo", "fmt", "--all", "--", "--check"], runner)


def check_rust_clippy(root, runner=None):
    command = ["cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"]
    return _cargo_check("rust_clippy", root, command, runner)


def _rust_test_problems(code, output, summary):
    problems = _diagnostics(output) if code else []
    problems += [ln for ln in output.splitlines() if ln.startswith("test ") and ln.endswith("FAILED")]
    if summary["ignored"]:
        problems.append(f"{summary['ignored']} tests were ignored: none may be ignored")
    if code == 0 and not summary["passed"]:
        problems.append("no test ran")
    return problems


def _rust_tests_ok(code, summary):
    return code == 0 and not summary["failed"] and not summary["ignored"] and summary["passed"] > 0


def check_rust_tests(root, runner=None):
    code, output = (runner or run_command)(["cargo", "test", "--locked"], root)
    summary = parse_cargo_test_summary(output)
    problems = _rust_test_problems(code, output, summary)
    return CheckResult("rust_tests", _rust_tests_ok(code, summary), summary["passed"], problems)


def count_locked_packages(root):
    """Number of packages in Cargo.lock (0 without the file): what the audit looks at."""
    lock = Path(root) / "Cargo.lock"
    return lock.read_text(encoding="utf-8").count("[[package]]") if lock.is_file() else 0


def check_rust_audit(root, runner=None):
    """Known security advisories for the locked dependencies; warnings count as failures."""
    code, output = (runner or run_command)(["cargo", "audit", "--deny", "warnings"], root)
    problems = [ln for ln in output.splitlines() if AUDIT_LINE_RE.match(ln)][:MAX_SHOWN] if code else []
    if code and not problems:
        problems = [f"rust_audit exited with code {code}"]
    return CheckResult("rust_audit", code == 0, count_locked_packages(root), problems)


# ---------------------------------------------------------------- single network exit

NETWORK_CODE_RE = re.compile(r"\b(TcpStream|TcpListener|UdpSocket)\b|Command::new\(\s*\"(curl|wget|nc|ncat|ssh)\"")
NETWORK_CRATES = ("ureq", "reqwest", "hyper", "isahc", "surf", "attohttpc", "minreq", "curl",
                  "native-tls", "openssl", "rustls", "tauri-plugin-updater")
MANIFEST_DEPENDENCY_RE = re.compile(r"^\s*(" + "|".join(NETWORK_CRATES) + r")\s*=", re.MULTILINE)
EXIT_CRATE = "crates/http/"
# Source files allowed to open a socket outside the exit crate, each with its reason. The probe
# only connects to a port on this machine and sends nothing.
NETWORK_EXCEPTIONS = {"crates/reader/src/probe.rs": "checks whether a local port accepts a connection"}


def _network_source_files(root):
    """Rust sources under a `src` folder (tests may open sockets to serve fake replies)."""
    return [p for p in rust_files(root) if "src" in p.relative_to(root).parts]


def _manifests(root):
    found = []
    for folder in RUST_DIRS:
        found += [p for p in sorted((Path(root) / folder).rglob("Cargo.toml")) if "target" not in p.parts]
    return found


def _socket_lines(text):
    """Line numbers where network code appears; comment lines are ignored."""
    return [n for n, line in enumerate(text.splitlines(), 1)
            if not line.lstrip().startswith("//") and NETWORK_CODE_RE.search(line)]


def _outside_exit(root, path):
    return not _relative(root, path).startswith(EXIT_CRATE)


def check_network_exit(root):
    """Only the exit crate (and the listed exceptions) may touch the network."""
    problems, sources, manifests = [], _network_source_files(root), _manifests(root)
    for path in sources:
        rel = _relative(root, path)
        if _outside_exit(root, path) and rel not in NETWORK_EXCEPTIONS:
            problems += [f"{rel}:{n}: network code outside {EXIT_CRATE}"
                         for n in _socket_lines(path.read_text(encoding="utf-8"))]
    for path in manifests:
        if _outside_exit(root, path):
            found = MANIFEST_DEPENDENCY_RE.findall(path.read_text(encoding="utf-8"))
            problems += [f"{_relative(root, path)}: network library {name} outside {EXIT_CRATE}" for name in found]
    return CheckResult("network_exit", not problems, len(sources) + len(manifests), problems)


# ---------------------------------------------------------------- interface

def check_ui_boundary(root):
    examined, problems = _ui.boundary_problems(root)
    return CheckResult("ui_boundary", not problems, examined, problems)


def check_ui_tests(root, runner=None):
    """The interface tests: all must pass and none may be skipped."""
    code, output = (runner or run_command)(_ui.node_command(root), root)
    counts = _ui.node_summary(output)
    problems = [ln.strip() for ln in output.splitlines() if ln.lstrip().startswith("not ok")]
    problems += [f"{counts[kind]} tests were {kind}" for kind in ("cancelled", "skipped", "todo") if counts[kind]]
    if code and not problems:
        problems = [f"ui_tests exited with code {code}"]
    return CheckResult("ui_tests", not problems, counts["pass"], problems)


# ---------------------------------------------------------------- verdict and resources

def verdict(results):
    reasons = []
    for result in results:
        if not result.ok:
            reasons.append(f"{result.name}: failed ({len(result.problems)} problems)")
        elif result.count == 0:
            reasons.append(f"{result.name}: inert (examined nothing)")
    return not reasons, reasons


def run_gate(root, checks=None):
    results = []
    for _, check in DEFAULT_CHECKS if checks is None else checks:
        result = check(root)
        results.append(result)
        print(f"[{'ok' if result.ok else 'FAIL'}] {result.name}: examined {result.count}")
        for problem in result.problems[:MAX_SHOWN]:
            print("    " + problem)
    ok, reasons = verdict(results)
    print("GATE GREEN" if ok else "GATE RED: " + "; ".join(reasons))
    return 0 if ok else 1


def _windows_limits(cores):
    import ctypes

    kernel = ctypes.windll.kernel32
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    kernel.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    kernel.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
    handle = kernel.GetCurrentProcess()
    below_normal = 0x00004000
    lowered = bool(kernel.SetPriorityClass(handle, below_normal))
    kernel.SetProcessAffinityMask(handle, (1 << cores) - 1)
    return lowered


def _posix_limits(cores):
    if hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, set(range(cores)))
    os.nice(10)
    return True


def limit_resources(max_cores=4):
    """Lower the priority and pin the process (and its children) to at most `max_cores` cores."""
    cores = max(1, min(max_cores, os.cpu_count() or 1))
    try:
        lowered = _windows_limits(cores) if sys.platform == "win32" else _posix_limits(cores)
    except (OSError, AttributeError, ValueError) as error:
        print(f"resource limits not applied: {type(error).__name__}", file=sys.stderr)
        lowered = False
    return {"cores": cores, "priority": "low" if lowered else "unchanged"}


DEFAULT_CHECKS = [
    ("compile", check_compile),
    ("silent_except", check_silent_except),
    ("complexity", check_complexity),
    ("docs", check_docs),
    ("catalog", check_catalog),
    ("privacy", check_privacy),
    ("network_exit", check_network_exit),
    ("tests", check_tests),
    ("ui_boundary", check_ui_boundary),
    ("ui_tests", check_ui_tests),
    ("rust_fmt", check_rust_fmt),
    ("rust_clippy", check_rust_clippy),
    ("rust_tests", check_rust_tests),
    ("rust_audit", check_rust_audit),
]


def main():
    info = limit_resources()
    print(f"resources: {info['cores']} cores at most, priority {info['priority']}")
    return run_gate(Path(__file__).resolve().parent.parent)


if __name__ == "__main__":
    sys.exit(main())
