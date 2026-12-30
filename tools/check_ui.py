"""Keep the interface and the core apart, and run the tests of the interface.

The widget in ui/ gets a plain snapshot and nothing else. These rules make that hold:
  * nothing in ui/ names the crates, the catalog or a desktop shell;
  * nothing in ui/ uses the network, browser storage, raw markup or code from text;
  * imports in ui/ are relative, except the node test library in ui/tests/; ui/src/ never
    leaves ui/src/;
  * ui/package.json has no dependencies;
  * nothing in the Rust workspace names ui/.

Standard library only; the tests need node.
"""
import json
import posixpath
import re
from pathlib import Path

UI_SUFFIXES = (".js", ".css", ".html", ".json")
CORE_SUFFIXES = (".rs", ".toml")
CORE_RE = re.compile(r"monitor[_-]\w+|\bcrates/|\bcatalog/|tauri", re.IGNORECASE)
FORBIDDEN_RE = re.compile(
    r"\bfetch\s*\(|\bXMLHttpRequest\b|\bWebSocket\b|\bEventSource\b|\bsendBeacon\b|\b(?:local|session)Storage\b"
    r"|\bindexedDB\b|\b(?:inner|outer)HTML\b|\binsertAdjacentHTML\b|\beval\s*\(|\bnew Function\b|https?://")
# The name of a vocabulary, not an address: nothing is asked of it.
SVG_NAMESPACE = "http://www.w3.org/2000/svg"
IMPORT_RE = re.compile(r"""\b(?:from|import)\s*\(?\s*["']([^"']+)["']""")
UI_IN_CORE_RE = re.compile(r"(?<![\w-])ui/")
SUMMARY_RE = re.compile(r"^# (pass|fail|cancelled|skipped|todo) (\d+)$", re.MULTILINE)


def _files(root, folder, suffixes):
    return [p for p in sorted((Path(root) / folder).rglob("*"))
            if p.suffix in suffixes and not {"target", "node_modules"} & set(p.parts)]


def _name(root, path):
    return path.relative_to(root).as_posix()


def _import_problem(name, target):
    if target.startswith("node:") and name.startswith("ui/tests/"):
        return None
    if not target.startswith("."):
        return "import is not relative"
    home = "ui/src/" if name.startswith("ui/src/") else "ui/"
    if not posixpath.normpath(posixpath.join(posixpath.dirname(name), target)).startswith(home):
        return f"import leaves {home}"
    return None


def _line_problems(name, line):
    found = []
    if CORE_RE.search(line):
        found.append("names the core or a host")
    if FORBIDDEN_RE.search(line.replace(SVG_NAMESPACE, "")):
        found.append("uses the network, storage, raw markup or code from text")
    imports = [_import_problem(name, target) for target in IMPORT_RE.findall(line)]
    return found + [problem for problem in imports if problem]


def _package_problems(root):
    path = Path(root) / "ui" / "package.json"
    if not path.is_file():
        return []
    keys = json.loads(path.read_text(encoding="utf-8"))
    return [f"ui/package.json: {key} is not allowed" for key in keys if key.lower().endswith("dependencies")]


def boundary_problems(root):
    """Return (files examined, problems)."""
    ui = _files(root, "ui", UI_SUFFIXES)
    core = _files(root, "crates", CORE_SUFFIXES) + [p for p in [Path(root) / "Cargo.toml"] if p.is_file()]
    problems = _package_problems(root)
    for path in ui:
        lines = path.read_text(encoding="utf-8").splitlines()
        problems += [f"{_name(root, path)}:{number}: {problem}" for number, line in enumerate(lines, 1)
                     for problem in _line_problems(_name(root, path), line)]
    for path in core:
        lines = path.read_text(encoding="utf-8").splitlines()
        problems += [f"{_name(root, path)}:{number}: names the interface"
                     for number, line in enumerate(lines, 1) if UI_IN_CORE_RE.search(line)]
    return len(ui) + len(core), problems


def node_command(root):
    tests = sorted((Path(root) / "ui" / "tests").glob("*.test.js"))
    tests += sorted((Path(root) / "extension" / "tests").glob("*.test.mjs"))
    return ["node", "--test", "--test-reporter=tap"] + [_name(root, path) for path in tests]


def node_summary(report):
    counts = dict.fromkeys(("pass", "fail", "cancelled", "skipped", "todo"), 0)
    counts.update({name: int(count) for name, count in SUMMARY_RE.findall(report)})
    return counts
