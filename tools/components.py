"""Write the list of third-party components shown by the information dialog of the window.

`python -B tools/components.py` writes src-tauri/page/host/about.js from what Cargo resolved for
the window, on Windows and on Linux; with `--check` it only says whether the file is still true.
Standard library only.
"""
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PAGE = ROOT / "src-tauri" / "page" / "host" / "about.js"
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu")
HEAD = """/** What the program knows of itself. Written by tools/components.py: do not edit. */
const COMPONENTS = `
"""
TAIL = """`;

export const ABOUT = {
  version: "%s",
  license: "%s",
  copyright: "%s",
  components: COMPONENTS.trim().split("\\n").map((line) => {
    const [name, version, license] = line.split(" | ");
    return { name, version, license };
  }),
};
"""


def tree_command(target):
    return ["cargo", "tree", "--locked", "-p", "toktach", "--target", target,
            "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}|{l}"]


def components(tree):
    """(name, version, license) of each package of others; those of this project have a path."""
    found = set()
    for line in tree.splitlines():
        package, _, declared = line.partition("|")
        words = package.split()
        if len(words) == 2:
            found.add((words[0], words[1].removeprefix("v"), declared.removesuffix(" (*)")))
    return found


def page(found, version, license_name, owner):
    lines = "".join(" | ".join(component) + "\n" for component in sorted(found))
    return HEAD + lines + TAIL % (version, license_name, owner.replace("(C)", "\u00a9"))


def told(manifest, name):
    return next(line.split('"')[1] for line in manifest.splitlines() if line.startswith(name + " "))


def current():
    found = set()
    for target in TARGETS:
        found |= components(subprocess.run(tree_command(target), cwd=ROOT, check=True, text=True,
                                           encoding="utf-8", stdout=subprocess.PIPE).stdout)
    manifest = (ROOT / "src-tauri" / "Cargo.toml").read_text(encoding="utf-8")
    settings = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
    owner = settings["bundle"]["copyright"]
    return page(found, told(manifest, "version"), told(manifest, "license"), owner)


def main(arguments):
    wanted = current()
    if arguments == ["--check"]:
        same = PAGE.is_file() and PAGE.read_text(encoding="utf-8") == wanted
        print("components: " + ("up to date" if same else "old: run tools/components.py"))
        return 0 if same else 1
    PAGE.write_text(wanted, encoding="utf-8", newline="\n")
    print(f"components: {wanted.count(' | ') // 2} written")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
