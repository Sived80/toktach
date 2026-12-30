# Architecture

TokTach reads what your AI programs leave on your PC, turns it into one record and draws it. Each part knows as little as possible about the others.

| Part | What it does | What it doesn't know |
|---|---|---|
| `crates/core` | the pure rules: routes, sums, limits, costs, network policy | files, network, windows |
| `crates/http` | the only network client | what is asked, and why |
| `crates/reader` | reads this PC: programs, logs, limits, links | the interface |
| `crates/cli` | the command line | the interface |
| `ui` | bar, panel and dashboard, in plain JavaScript and CSS | where the data comes from |
| `src-tauri` | the window, which joins the reader and the interface | the rules about the data |
| `catalog` | one JSON file for each AI: how to find it, where its numbers are, its prices | code |
| `extension` | saves the limits after each Claude Code answer | the rest of the program |

`tools/gate.py` checks these borders at every commit.

## Network

- Everything goes through `crates/core/src/egress.rs`: only named hosts, with limits on time and size, and no redirects. Updates alone may follow one, between hosts fixed in the build.
- The only exception is the check of known ports on this PC, which sends nothing.
- Only automatic local routes run. One that needs a key or your consent is skipped.
- If a route gives no values, the next one is tried. Values from two routes are never mixed.
- Error messages contain only safe facts, such as host and status.

## Logs

- Files are read newest first, within limits. Anything left out is counted and reported.
- Each reading starts where the last one stopped. One-way codes recognize a file without saving its content.
- Each answer is counted once and priced on its own, with the prices in the catalog. If it has no price, it is reported and never counted as free.
- Progress is saved in `read.json`. If that file is old or damaged, it is ignored and the logs are read again.

## Your AI programs

All of this is in `crates/reader/src`:

| File | What it does |
|---|---|
| `ask.rs` | asks a program for its limits, with fixed arguments, a time limit and a long pause after a refusal. The catalog can only choose among questions written in the code |
| `kept.rs` | remembers whether you turned the questions off or linked Claude |
| `report.rs` | decides whether the terminal and the app use one account or two |
| `link.rs` | adds and removes links. It is the only code that changes another program: one entry, after you confirm, with everything else left as it was |
| `quiet.rs` | the only place that starts programs |
| `journal.rs`, `sealed.rs` | keep the event log, mask the reports and encrypt them for the developer |
| `awake.rs` | measures reading time without counting when the PC sleeps |

## Interface

`ui` receives snapshots and gives back your choices: [ui/README.md](ui/README.md) describes both. A model decides what to show, the view draws it. The bar never receives tokens or costs: only the dashboard does.

## Window

A separate thread reads the PC and sends each result to the pages. What a page may ask is listed in `src-tauri/capabilities`, and a page can never pass a path or an address. The details are in [src-tauri/README.md](src-tauri/README.md).

Updates have four parts, in `src-tauri/src`: `update.rs` holds the rules, `release.rs` checks the signature of the file and its version, `install.rs` puts it in place, `updating.rs` looks once a day. Nothing is downloaded until you press the button.
