"""Write latest.json, that tells the installed programs of a new version.

`python -B tools/latest.py INSTALLER NOTES` reads the installer, its signature beside it (the same
name with .sig) and a text file with the news, and writes latest.json beside them. It refuses a
signature made for another file or another version. It does not check the signature itself: the
program does, with its own key. It sends and publishes nothing. Standard library only.
"""
import base64
import binascii
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SYSTEM = "windows-x86_64"
LAST = "/releases/latest/download/latest.json"
MOST_BYTES = 256 * 1024
NUMBER = r"(?:0|[1-9]\d*)"
VERSION = re.compile(rf"{NUMBER}\.{NUMBER}\.{NUMBER}")
CARGO = ("crates/cli", "crates/core", "crates/http", "crates/reader", "src-tauri")
PAGES = ("src-tauri/page/host/about.js", "ui/preview/about.js")


def versions(root):
    """The version each part of the project says of itself, by file."""
    places = [(f"{part}/Cargo.toml", r'^version = "([^"]+)"') for part in CARGO]
    places += [(page, r'^  version: "([^"]+)"') for page in PAGES]
    places.append(("ui/package.json", r'^  "version": "([^"]+)"'))
    found = {}
    for name, pattern in places:
        match = re.search(pattern, (Path(root) / name).read_text(encoding="utf-8"), re.MULTILINE)
        found[name] = match and match[1]
    return found


def _signed(signature):
    """What the signature says it was made for: {"file": ..., "version": ...}."""
    try:
        text = base64.b64decode(signature, validate=True).decode()
    except (binascii.Error, UnicodeDecodeError):
        raise ValueError("this is not a signature") from None
    start = "trusted comment: "
    lines = [line[len(start):] for line in text.splitlines() if line.startswith(start)]
    if len(lines) != 1:
        raise ValueError("this is not a signature")
    return dict(part.split(":", 1) for part in lines[0].split("\t") if ":" in part)


def describe(version, name, signature, notes, address):
    if not VERSION.fullmatch(version):
        raise ValueError("the version is not three plain numbers")
    if name != f"TokTach_{version}_x64-setup.exe":
        raise ValueError("the installer is not the one of this version")
    signature = signature.strip()
    signed = _signed(signature)
    if (signed.get("file"), signed.get("version")) != (name, version):
        raise ValueError("the signature was made for another file or version")
    if not address.endswith(LAST):
        raise ValueError("the address is not that of the last release")
    url = f"{address[:-len(LAST)]}/releases/download/v{version}/{name}"
    told = {"version": version, "notes": notes.strip(),
            "platforms": {SYSTEM: {"url": url, "signature": signature}}}
    return json.dumps(told, ensure_ascii=False, indent=2) + "\n"


def main(arguments):
    if len(arguments) != 2:
        print("usage: python -B tools/latest.py INSTALLER NOTES")
        return 2
    installer, notes = map(Path, arguments)
    try:
        said = set(versions(ROOT).values())
        if len(said) != 1 or None in said:
            raise ValueError("the parts of the project do not have the same version")
        if not installer.is_file():
            raise ValueError("there is no installer")
        settings = json.loads((ROOT / "src-tauri" / "public.conf.json").read_text(encoding="utf-8"))
        signature = installer.with_name(installer.name + ".sig").read_text(encoding="utf-8")
        text = describe(said.pop(), installer.name, signature, notes.read_text(encoding="utf-8"),
                        settings["plugins"]["updater"]["address"])
        if len(text.encode()) > MOST_BYTES:
            raise ValueError("the news are too long")
    except (OSError, ValueError) as error:
        print(f"LATEST REFUSED {type(error).__name__ if isinstance(error, OSError) else error}")
        return 1
    installer.with_name("latest.json").write_text(text, encoding="utf-8", newline="\n")
    print("LATEST WRITTEN")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
