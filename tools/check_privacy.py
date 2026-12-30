"""Check every tracked file and Git history without printing sensitive matches.

Standard library only. Optional personal terms belong in tools/privacy.local.txt,
which must remain ignored: where that list is, a new commit must have an identity of the owner.
The commits of others keep their own. Findings use numeric file identifiers, never contents.
"""
import re
import subprocess
import sys
from pathlib import Path

NEUTRAL_IDENTITY = "Project Maintainers <maintainers@example.invalid>"
# The address that GitHub gives in place of the real one.
OWNER = "Sived80 <81388068+Sived80@users.noreply.github.com>"
OWN_IDENTITIES = {NEUTRAL_IDENTITY, OWNER}
# Who takes part in a commit is named with an address by custom, and by GitHub.
TRAILER_RE = re.compile(r"(?:co-authored-by|signed-off-by): ", re.IGNORECASE)
EMAIL_RE = re.compile(r"[A-Z0-9._%+-]+@([A-Z0-9.-]+\.[A-Z]{2,})", re.IGNORECASE)
PATH_RE = re.compile(r"(?:[a-z]:[\\/]+users[\\/]+|/(?:home|users)/)([^\\/\s\"']+)", re.IGNORECASE)
UNC_RE = re.compile(r"(?<!\\)\\\\[a-z0-9][^\\\s]*\\[^\\\s]+", re.IGNORECASE)
SECRET_RE = re.compile(
    r"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}"
    r"|sk-(?:ant-)?[A-Za-z0-9_-]{16,}|AIza[A-Za-z0-9_-]{25,}"
    r"|eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}"
    r"|-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----)"
)
EXAMPLE_USERS = {"x", "example", "example-user", "{username}"}
EXAMPLE_DOMAINS = {"example.com", "example.org", "example.net"}
MAX_BYTES = 2_000_000


def load_terms(root):
    path = Path(root) / "tools" / "privacy.local.txt"
    if not path.is_file():
        return ()
    return tuple(line.strip().casefold() for line in path.read_text(encoding="utf-8").splitlines()
                 if line.strip() and not line.startswith("#"))


def _example_domain(domain):
    domain = domain.lower()
    return domain.endswith(".invalid") or domain == "users.noreply.github.com" or any(
        domain == example or domain.endswith("." + example) for example in EXAMPLE_DOMAINS)


def _personal_email(line):
    return any(not _example_domain(match.group(1)) for match in EMAIL_RE.finditer(line))


def _personal_path(line):
    return bool(UNC_RE.search(line)) or any(
        match.group(1).lower() not in EXAMPLE_USERS for match in PATH_RE.finditer(line))


def scan_text(text, terms=()):
    found = []
    for number, line in enumerate(text.splitlines(), 1):
        checks = (("personal-term", _has_term(line, terms)),
                  ("personal-path", _personal_path(line)), ("email", _personal_email(line)),
                  ("secret", bool(SECRET_RE.search(line))))
        found.extend((number, kind) for kind, matched in checks if matched)
    return found


def _decode(data):
    if len(data) > MAX_BYTES or b"\x00" in data:
        raise ValueError("unsupported file")
    return data.decode("utf-8")


def _content_findings(label, data, terms):
    try:
        text = _decode(data)
    except (UnicodeError, ValueError):
        return [f"{label}: binary-or-unreadable"]
    return [f"{label}:{number}: {kind}" for number, kind in scan_text(text, terms)]


def _read_file(root, name):
    path = Path(root) / name
    if path.is_symlink() or not path.resolve().is_relative_to(Path(root).resolve()):
        raise ValueError("unsafe file")
    with path.open("rb") as stream:
        return stream.read(MAX_BYTES + 1)


def scan_files(root, names, terms=()):
    found = []
    for index, name in enumerate(names, 1):
        label = f"file[{index}]"
        found.extend(f"{label}:name: {kind}" for _, kind in scan_text(name, terms))
        try:
            data = _read_file(root, name)
        except (OSError, ValueError):
            found.append(f"{label}: binary-or-unreadable")
            continue
        found.extend(_content_findings(label, data, terms))
    return found


def git_bytes(args, root):
    result = subprocess.run(["git", *args], cwd=root, capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError("Git operation failed; private output suppressed")
    return result.stdout


def tracked_names(root):
    return [name for name in git_bytes(["ls-files", "-z"], root).decode("utf-8").split("\x00") if name]


def _has_term(text, terms):
    return any(term.casefold() in text.casefold() for term in terms)


def scan_identity(author, committer, terms=()):
    return ["identity: personal-term"] if _has_term(f"{author}\n{committer}", terms) else []


def scan_next_identity(root, terms=(), runner=git_bytes):
    """The settings of Git can hold the real name of the owner: seen before the commit is made."""
    if not terms:
        return []
    for role in ("GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"):
        identity = runner(["var", role], root).decode("utf-8").rsplit(" ", 2)[0]
        if identity not in OWN_IDENTITIES:
            return ["next commit: not an identity of the owner"]
    return []


def scan_message(message, terms=()):
    lines = message.splitlines()
    return [(number, kind) for number, kind in scan_text(message, terms)
            if kind != "email" or not TRAILER_RE.match(lines[number - 1])]


def scan_index(root, terms=(), runner=git_bytes):
    entries = runner(["ls-files", "--stage", "-z"], root).split(b"\x00")
    found, count = [], 0
    for entry in filter(None, entries):
        count += 1
        header, name = entry.decode("utf-8").split("\t", 1)
        mode, oid, stage = header.split()
        label = f"staged[{count}]"
        found.extend(f"{label}:name: {kind}" for _, kind in scan_text(name, terms))
        if mode not in ("100644", "100755") or stage != "0":
            found.append(f"{label}: unsupported-index-entry")
        else:
            found.extend(_content_findings(label, runner(["cat-file", "blob", oid], root), terms))
    return count, found


def _commit_findings(root, commit, terms, runner):
    data = runner(["show", "-s", "--format=%an <%ae>%x00%cn <%ce>%x00%B", commit], root)
    author, committer, message = data.decode("utf-8").split("\x00", 2)
    found = scan_identity(author, committer, terms)
    return found + [f"message:{number}: {kind}" for number, kind in scan_message(message, terms)]


def _tree_findings(root, commit, terms, runner, seen):
    entries = runner(["ls-tree", "-rz", "--full-tree", commit], root).split(b"\x00")
    found = []
    for entry in filter(None, entries):
        header, name = entry.decode("utf-8").split("\t", 1)
        mode, kind, oid = header.split()
        found.extend(f"filename: {reason}" for _, reason in scan_text(name, terms))
        if kind != "blob" or mode not in ("100644", "100755"):
            found.append("unsupported-tree-entry")
        elif oid not in seen:
            seen.add(oid)
            found.extend(_content_findings(f"blob[{len(seen)}]", runner(["cat-file", "blob", oid], root), terms))
    return found


def scan_history(root, terms=(), runner=git_bytes):
    commits = runner(["rev-list", "--all"], root).decode("ascii").splitlines()
    found, seen = [], set()
    for index, commit in enumerate(commits, 1):
        issues = _commit_findings(root, commit, terms, runner)
        issues.extend(_tree_findings(root, commit, terms, runner, seen))
        found.extend(f"commit[{index}]: {issue}" for issue in issues)
    return len(commits), found


def main(argv):
    root = Path(__file__).resolve().parent.parent
    terms, names = load_terms(root), tracked_names(root)
    found = scan_files(root, names, terms)
    if "--index" in argv:
        _, issues = scan_index(root, terms)
        found.extend(issues + scan_next_identity(root, terms))
    commits = 0
    if "--history" in argv:
        commits, issues = scan_history(root, terms)
        found.extend(issues)
    for issue in found:
        print("ERROR", issue)
    print(f"PRIVACY {'FAIL' if found or not names else 'PASS'} files={len(names)} commits={commits}")
    return 1 if found or not names else 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (OSError, RuntimeError, UnicodeError, ValueError) as error:
        print(f"PRIVACY FAIL: {type(error).__name__}; private output suppressed", file=sys.stderr)
        sys.exit(1)
