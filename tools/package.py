"""Make the installer without the folders of the computer where it is made.

`python -B tools/package.py COMMAND...` runs the command line of Tauri in src-tauri, for example
`python -B tools/package.py cargo tauri build`. The compiler writes in the program where the sources
of the components are, so also the name of the person who makes it: here those folders get other names. Then
the program is looked at, and one that still has such a folder is refused. Standard library only.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "src-tauri" / "Cargo.toml"
# Between the flags, so that a folder can have spaces in its name.
BETWEEN = "\x1f"
USERS = rb"[a-z]:[\\/]+users[\\/]+[^\\/\s]"


def flags(home, cargo, root, before):
    """For the compiler. Of two folders that fit, it follows the last one."""
    names = ((home, "home"), (cargo, "cargo"), (root, "toktach"))
    renamed = [f"--remap-path-prefix={folder}={name}" for folder, name in names]
    return BETWEEN.join([before, *renamed] if before else renamed)


def traces(data, home):
    """How many times a folder of a person is there, in letters of one byte or of two."""
    own = rb"[\\/]+".join(re.escape(part.encode()) for part in re.split(r"[\\/]+", str(home)))
    pattern = re.compile(own + rb"|" + USERS, re.IGNORECASE)
    return max(len(pattern.findall(form)) for form in (data, data.replace(b"\x00", b"")))


def refusal(files, home):
    """Why these files cannot go on, or None. It never repeats what it found."""
    if not files:
        return "no program was found"
    found = [(path.name, traces(path.read_bytes(), home)) for path in files]
    bad = [f"{name}: {count} personal folders" for name, count in found if count]
    return "; ".join(bad) or None


def _target():
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))


def main(command):
    if not command:
        print("usage: python -B tools/package.py COMMAND...")
        return 2
    home = Path.home()
    cargo = Path(os.environ.get("CARGO_HOME", home / ".cargo"))
    before = os.environ.get("CARGO_ENCODED_RUSTFLAGS", "")
    wanted = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": flags(home, cargo, ROOT, before)}
    manifest = MANIFEST.read_bytes()
    try:
        made = subprocess.run(command, cwd=MANIFEST.parent, env=wanted).returncode
    finally:
        # The command line of Tauri rewrites one line of it.
        MANIFEST.write_bytes(manifest)
    if made:
        return made
    release, own = _target() / "release", ROOT / "src-tauri" / "gen"
    programs = [path for path in (release / "toktach.exe", release / "toktach") if path.is_file()]
    texts = [path for path in (own / "licenses.txt", own / "rust-library.html") if path.is_file()]
    refused = refusal(programs and programs + texts, home)
    print(f"PACKAGE {'REFUSED ' + refused if refused else 'CLEAN'}")
    return 1 if refused else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
