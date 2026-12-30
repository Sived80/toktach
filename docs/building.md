# Building from source

You need Git, Python 3 and Rust 1.92 or later. On Linux, also install the libraries listed in `.github/workflows/ci.yml`.

Run the app:

```text
cargo run --release -p toktach
```

Use the command line:

```text
cargo run --locked -p monitor-cli -- scan --catalog catalog
cargo run --locked -p monitor-cli -- plan --catalog catalog
cargo run --locked -p monitor-cli -- status --catalog catalog
```

`scan` shows which AIs are present, `plan` how each would be read, `status` reads them.

Run all the checks, as at every commit:

```text
python -B tools/gate.py
python -B tools/check_privacy.py --index --history
```

They need Node, cargo-audit 0.22.2 and an internet connection for the list of known vulnerabilities.

More: [command line](../crates/cli/README.md), [window, installer and updates](../src-tauri/README.md), [interface](../ui/README.md).
