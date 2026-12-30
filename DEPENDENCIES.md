# Dependencies

Updated on 2026-12-30, from `Cargo.lock`: 5 packages of this project and 413 from others, for all systems.

The ones that end up in the program are listed in its information window, with version and license. `tools/components.py` writes that list, and a test fails if it is out of date.

## Direct dependencies

| Package | Version | Why |
|---|---|---|
| serde_json | 1.0.157 | JSON |
| ureq | 3.6.0 | HTTP |
| tauri, tauri-build | 2.13.1, 2.8.1 | window and installer, without default features or plugins |
| minisign-verify | 0.3.2 | checks the signature of updates |
| ruzstd | 0.9.1 | reads compressed logs |
| crypto_box | 0.9.1 | encrypts problem reports |

The interface in `ui` has none. The Python tools use only the standard library.

Versions to respect:

- **ruzstd** not below 0.9.1: a small file could fill the memory (RUSTSEC-2026-0344).
- **curve25519-dalek**, used by crypto_box, not below 4.1.3: its timing could reveal something about the private key.
- **cargo-platform**, a Tauri build tool, stays at 0.3.3: later versions need a newer compiler.

## From the system

- **Windows:** WebView2 and the system TLS. `src-tauri/src/engine.rs` starts WebView2, so its closed-source loader is not included.
- **Linux:** GTK 3, WebKitGTK 4.1, libsoup 3 and OpenSSL. They are linked, not included. Check their terms before distributing a package that contains them.

## In the installer

The installer is made with NSIS (zlib license, with its LZMA module under CPL-1.0 and an exception for what it packs) and the nsis_tauri_utils plugin (MIT or Apache-2.0).

## Licenses

All licenses are compatible with GPL-3.0-only, as long as their notices are kept: `src-tauri/build/notices.rs` collects them for the installer.

- Where MIT is one of the choices, we use MIT. The Unicode-3.0 terms of unicode-ident apply as well.
- Five packages use MPL-2.0. Only option-ext enters the program; cssparser, cssparser-macros, dtoa-short and selectors serve the build. We use them unchanged. Changing one would mean publishing the changed files.

## Updating

A new version is adopted after at least seven days in public, unless it fixes a vulnerability: faulty or tampered releases are usually found in the first days. Check this page again whenever `Cargo.lock` changes.
