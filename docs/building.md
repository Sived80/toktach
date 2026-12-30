# Building from the source

Python 3, Git and Rust 1.92 or later are needed; 1.88 is enough for the command line. Linux also needs the libraries listed in .github/workflows/ci.yml.

```text
cargo run --release -p toktach
cargo run --locked -p monitor-cli -- scan --catalog catalog
cargo run --locked -p monitor-cli -- plan --catalog catalog
cargo run --locked -p monitor-cli -- status --catalog catalog
python -B tools/gate.py
python -B tools/check_privacy.py --index --history
```

[crates/cli/README.md](../crates/cli/README.md) explains the command line, [src-tauri/README.md](../src-tauri/README.md) the window, the installer and the updates; [ui/README.md](../ui/README.md) explains the interface, which can also be opened alone with invented data. The full gate requires cargo-audit 0.22.2 and network access to the advisory database. Of the command line, status reads the automatic local routes, while plan makes no HTTP requests; to see what is present both try known ports of this computer.
