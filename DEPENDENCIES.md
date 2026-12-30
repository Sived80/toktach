# Dependency license inventory

Snapshot: 2026-12-30. Source: locked Cargo metadata and target-specific Cargo dependency graph.

The lockfile contains 5 local workspace packages and 413 external packages across all targets. The components that enter the program on Windows or on Linux, with version and declared license, are listed in src-tauri/page/host/about.js: tools/components.py writes the list from what Cargo resolved, the program shows it in its information dialog and a test fails when it is old.

Direct dependencies: serde_json 1.0.157 (JSON), ureq 3.6.0 (blocking HTTP), tauri 2.13.1 with tauri-build 2.8.1 (window, page and packaging), minisign-verify 0.3.2 (checks the signature of the updates), ruzstd 0.9.1 (reads the logs that their program has compressed) and crypto_box 0.9.1 (closes the reports of problems for the developer). minisign-verify and ruzstd bring no other package. crypto_box brings 21, all under permissive licenses; an earlier version of it was audited from outside in 2022. The curve25519-dalek under it must not go below 4.1.3: before it the time of an operation said something of the private key. ruzstd is under the MIT license, needs no C compiler and must not go below 0.9.1: before it a small file could take all the memory (RUSTSEC-2026-0344). Tauri is used by src-tauri only, without its default features and without plugins: wry is the engine of the page, x11 the layer used on Linux, custom-protocol the pages inside the program. TLS is provided transitively by native-tls 0.2.18 and schannel 0.1.31 on Windows; Linux uses OpenSSL. cargo-platform, a build tool of Tauri, is held at 0.3.3 because later versions need a newer compiler.

Linux also needs the system libraries GTK 3, WebKitGTK 4.1 and libsoup 3, mostly under the LGPL. They are linked, not included; review their terms before distributing a package that contains them. On Windows the page uses the WebView2 runtime of the system, found and started by src-tauri/src/engine.rs: the compiled loader that comes with the bindings does not enter the program.

The installer and the uninstaller also carry what makes them: NSIS (zlib license; its LZMA module under the CPL-1.0, with an exception that leaves the terms of what it carries free) and the plugin nsis_tauri_utils (MIT or Apache-2.0). Cargo does not know of them, so src-tauri/build/notices.rs names them with their texts.

The Python tools use only the standard library. The compiler, Git, GitHub CLI, cargo-audit and hosted CI actions are development tools, not bundled application libraries.

## Review policy

A newer version is taken once it has been public for at least seven days and is not withdrawn, unless it closes a vulnerability: a faulty or a tampered one is mostly found in the first days. On 2026-12-30 the lock file followed this rule for every package; the ones left behind had a newer version of less than seven days, or one that needs a newer compiler.

Choose the MIT alternative where explicitly offered; keep Apache-2.0 for the Apache-only package. The Unicode-3.0 term on unicode-ident applies in addition to the selected MIT/Apache alternative. The LGPL option on r-efi is optional: its MIT alternative is available. Legacy MIT/Apache-2.0 declarations require confirming the included license texts when assembling distribution notices.

All declared licenses are compatible with GPL-3.0-only, the license of the application, if their notices are kept: src-tauri/build/notices.rs collects them for the installer.

Five packages declare MPL-2.0: option-ext enters the program; cssparser, cssparser-macros, dtoa-short and selectors serve only the build. The MPL applies file by file: using them unchanged asks for a notice and access to their source, changing them would ask to publish the changed files.

Recheck this inventory whenever Cargo.lock, target platforms or features change. No personal author fields, machine paths or raw metadata are included in this report.

The widget in ui/ has no dependencies. Its tests use the test library included in Node, which is needed only for development and is not distributed.
