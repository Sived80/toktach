"""Scan the project documentation for things it must not contain.

Rules (decided by the project owner):
  * no links to anything external: no text with an http or https scheme at all.
    The only one allowed is the address of the versions, in its own file.
    Bare host names and endpoint paths (api.example.com/v1/x) are technical data, not links;
  * no references to third-party issue or pull-request numbers (#1234, Name#1234);
  * no developer or product names of third parties: the words live in a local, git-ignored
    file (tools/denylist.local.txt, one per line) so this tool never contains them.

Standard library only. Findings never echo the offending text, only file, line and kind.
"""
import re
import sys
from pathlib import Path

# The page of the window reaches its own program at ipc.localhost: nothing leaves the computer.
EXTERNAL_LINK_RE = re.compile(r"https?://(?!ipc\.localhost(?![\w.:@-]))", re.IGNORECASE)
# Where a public version looks for the next one: the program needs it whole, in this file alone.
VERSIONS_FILE = "src-tauri/public.conf.json"
VERSIONS = "https://github.com/Sived80/toktach/releases/latest/download/latest.json"
ISSUE_REF_RE = re.compile(r"(?<![\w/&])(?:[A-Za-z][\w-]*)?#\d{2,6}\b")
DOC_SUFFIXES = (".md", ".json", ".txt", ".toml")
SKIP_DIRS = {".git", ".private-export", "__pycache__", "tests", "tools", "target", "node_modules",
             "gen"}  # written by the build of the window
DENYLIST_FILE = Path(__file__).resolve().parent / "denylist.local.txt"


def load_denylist(path=DENYLIST_FILE):
    """Words to refuse, or None when no local list exists."""
    path = Path(path)
    if not path.is_file():
        return None
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return [line for line in lines if line and not line.startswith("#")]


def _denylist_pattern(words):
    return re.compile(r"(?<![\w-])(?:" + "|".join(re.escape(w) for w in words) + r")(?![\w-])", re.IGNORECASE)


def scan_text(text, denylist=()):
    """Return a list of (line_number, kind) for every violation in `text`."""
    pattern = _denylist_pattern(denylist) if denylist else None
    found = []
    for number, line in enumerate(text.splitlines(), start=1):
        if EXTERNAL_LINK_RE.search(line):
            found.append((number, "external-link"))
        if ISSUE_REF_RE.search(line):
            found.append((number, "issue-reference"))
        if pattern and pattern.search(line):
            found.append((number, "developer-name"))
    return found


def doc_files(root):
    for path in sorted(Path(root).rglob("*")):
        if not path.is_file() or path.suffix.lower() not in DOC_SUFFIXES:
            continue
        if SKIP_DIRS.intersection(path.relative_to(root).parts):
            continue
        yield path


def scan_project(root, denylist=()):
    errors = []
    for path in doc_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        if path.relative_to(root).as_posix() == VERSIONS_FILE:
            text = text.replace(f'"{VERSIONS}"', '""')
        for number, kind in scan_text(text, denylist):
            errors.append(f"{path.relative_to(root).as_posix()}:{number}: {kind}")
    return errors


def main(argv):
    root = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parent.parent
    denylist = load_denylist()
    if denylist is None:
        print("NOTE: no local denylist found, names were not checked")
        denylist = ()
    errors = scan_project(root, denylist)
    for line in errors:
        print("ERROR", line)
    print(f"{len(errors)} problems")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
