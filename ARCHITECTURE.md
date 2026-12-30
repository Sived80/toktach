# Architecture

TokTach reads what the programs of the AIs leave on this computer, turns it into one record and draws it. Each part knows as little as it can of the others.

| Part | What it does | What it does not know |
|---|---|---|
| crates/core | the pure rules: routes, recipes, sums, limits, costs, the policy of the network exit | files, network, windows |
| crates/http | the only network client, blocking, with the TLS of the system | what is asked and why |
| crates/reader | reads this machine: catalog, installed programs, logs, questions, links, journal | the interface |
| crates/cli | the command line over the reader | the interface |
| ui | bar, panel and dashboard, plain modules and styles, no build step | where the data comes from |
| src-tauri | the window: the only code that knows both the reader and ui | no rule about the data |
| catalog | one JSON file for each AI: how it is found, where its numbers are, its prices | code |
| extension | a small piece for Claude that writes the limits in a file after each response | the rest of the program |

The path of a reading: catalog, presence on the computer, plan of the routes, reads allowed, extraction, record, interface. The gate (tools/gate.py) checks these borders at every commit.

## Network

There is one way out, crates/core/src/egress.rs with crates/http behind it: named hosts only, limits on time and size, no redirects. The updates alone follow a redirect, among the hosts named by the build. The one exception is the look at known ports of this computer, which sends nothing. Diagnostic text holds only safe facts: method, scheme, host, status, sizes.

Only automatic local routes run. A route that needs a key or a consent is skipped. A route that answers without values moves on to the next one, and values of two routes are never merged. A pinned route is exclusive.

## Logs and sums

- Files are read as a stream, newest first, with limits on bytes, files and rows. What is left out is counted and told, never hidden.
- A file is recognized by one-way marks of its first bytes and of those before the point reached, so only what is new is read. A log compressed by its program is unpacked within a limit of memory and read once.
- One digest gives the rolling sums, the days and the models. A row is counted once by its identity; a row without a whole identity stays in the totals and is counted as doubtful.
- Each response is priced alone, with the prices and the date written in the catalog. One that cannot be priced is counted, never free.
- The memory of what was read is saved in read.json. A file of another version, too old, too large or damaged is ignored.

## Questions to the installed programs

crates/reader/src/ask.rs starts the program of an AI, found in the PATH, with fixed arguments and a time limit. The catalog can only name a question written in the code. Every question has its pace and a long silence after a refusal; an answer without limits never replaces one that had them. Claude is asked only while the user has neither linked it nor turned the questions off: crates/reader/src/kept.rs remembers the choice. The extension writes the limits of the terminal and those of the desktop app in two files; report.rs gives two providers of one family, or one when both windows end at the same moments. Of two sources the one read last is shown.

crates/reader/src/link.rs puts and takes back the links with Claude and Antigravity. It is the only code that changes something of another program: only after two presses of the user, one entry only, and written only if all the rest reads the same as before.

crates/reader/src/quiet.rs is the only place that starts programs. crates/reader/src/journal.rs keeps what happened in a small file and makes the report, masked, when the user asks for it. crates/reader/src/sealed.rs closes it with the public key of the developer: the program cannot open again what it closed, and one that cannot be closed is not written. crates/reader/src/awake.rs times a reading without the sleep of the computer.

## Interface

ui receives snapshots from a source and gives back the choices of the user; ui/README.md describes both. A pure model decides what is shown, the view draws it. The colours, the bars, the icons and the raised sheet are each in one place. The snapshot of the bar has no tokens and no money: the dashboard receives them in a record of its own.

## Window

The thread that reads the machine sends each reading to the pages as an event. What a page may ask is listed in src-tauri/capabilities, and a page never gives a path or an address. The window saves the choices of the user; opening with the computer is asked of the system each time. src-tauri/README.md tells the details for each system.

The updates have four parts. update.rs has the rules and the state; release.rs reads the answer and checks the signature, which covers the file and its version; install.rs puts the file in its place; updating.rs looks once a day while the user wants it and downloads only after a press. Without an address in the settings of the build nothing starts.
