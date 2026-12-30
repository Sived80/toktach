# The window

The program TokTach: the bar docked to a side of the screen and the dashboard. It joins crates/reader, which gives data and never text, and the interface in ui, which draws what it is given. The two parts do not know each other, and no rule about the data lives here.

```text
cargo run --release -p toktach
```

Linux also needs the development packages listed in the workflow of the project. The page has no build step: Tauri puts the files of page, ui/src and ui/styles in the program as they are.

| File | Holds |
|---|---|
| src/place.rs | where the bar stands: a side, a size, a screen |
| src/clip.rs | shows only the drawn part of the window (Windows) |
| src/store.rs | the choices of the user in one small file, and the place of the only copy that runs |
| src/reading.rs | the reading of this machine, every minute, on a thread of its own |
| src/update.rs | the rules of an update and how far it is, without network |
| src/startup.rs | opening with the computer, on Windows and on Linux |
| src/registry.rs | the few calls to the registry of Windows that src/startup.rs and src/engine.rs need |
| src/release.rs | which version is newer, where its file is, and whether it is ours |
| src/install.rs | puts a file already checked in its place |
| src/engine.rs | finds the web engine of Windows and what starts it |
| src/loader.rs | puts src/engine.rs in the place of the loader that comes with the bindings of the window |
| src/updating.rs | looks for a newer version, downloads it, starts its installer |
| src/pages.rs | the two windows and what their pages may ask |
| page/host | the two pages: they create the views and pass the data on |
| page/host/about.js | version and components, written by tools/components.py |
| capabilities | what each page may ask, nothing else |

- The window of the bar always has room for its panel. On Windows only the drawn part of it is shown and clicked (src/clip.rs), so the rest of the screen stays free and opening the panel changes neither place nor size of the window: when it did, the bar was seen in the wrong place for 0.3 seconds. On Linux the window still grows with the panel, and this has not been seen on a real desktop. The page is laid out as large as the screen and anchored to the chosen side.
- While the dashboard is open and not reduced the bar is hidden. This does not follow the focus: hiding a window moves it, and the two windows would go on in a circle. The settings of the bar and of the panel show the real view over the dashboard.
- A press with the right button on the bar opens the menu to quit.
- On Wayland the layer for the programs of X11 is used, because a program cannot otherwise choose its place.
- What was read of the logs is saved in read.json, in the local data folder of the program, so that the next start reads only what is new. It holds instants, counts, names of models and marks: no text, no path, no identity. It can be deleted at any time: the logs are then read again.
- Started with the words tell antigravity the program opens no window: it is how the status line of Antigravity gives it the limits, once the user has linked it.
- Started with the word unlink it takes back the links with the programs of the AIs and the opening with the computer: installer/hooks.nsh does it before the program is removed, not when a newer version replaces it.
- On Windows the bindings of the window bring a compiled loader, without its source, which finds and starts the web engine. The program has its own two functions with the same names, and the linker so leaves the other one out. If a new version of Tauri asked for one more of its functions, it would come back in silence: tests/engine.rs looks for it in the program.
- Whether it opens with the computer is asked of the system each time and never kept among the choices. On Windows it is an entry of the present user, on Linux a file in the autostart folder. The entry must not have the name of the product: the installer made by Tauri removes that one, also when a newer version is installed by hand. What the user turned off in the Task Manager is said and never forced.
- Started with the word report it opens no window either: it writes toktach-log and the time among the downloads, masked and readable. The settings also make toktach-report, which only the developer can open.
- The icons are drawn from assets/icon.svg while building, by build/icon.rs, so no binary file is kept.
- The texts of the licenses of the components are collected while building, by build/notices.rs, and the installer puts them beside the program. The build stops if a component has none.
- The folders gen and permissions are written by the build and are not kept.

## Installer and updates

The command line of Tauri (tauri build) makes the installer for Windows, always started by tools/package.py, which works in this folder:

```text
python -B tools/package.py cargo tauri build
```

The compiler writes in the program the folders of the components, so also the name of the person who makes it. The tool gives those folders other names, looks at the program and refuses one that still has them. Without it the program works the same but must not be given to others. The installer is for the present user only, without administrator rights, in English and Italian. The first time it downloads the tool that packs it. If the web view of the system is missing, the installer downloads it. For Linux the AppImage is configured and not tried yet.

As it is in the repository the program has the public key of its versions and no address, so it has no updates. A public version has them: it receives public.conf.json as a second settings file, with the entries that miss.

```text
python -B tools/package.py cargo tauri build --config public.conf.json
```

| Entry | Value |
|---|---|
| bundle.createUpdaterArtifacts | true: the installer is signed |
| plugins.updater.pubkey | the public key, already in the settings of the project |
| plugins.updater.address | the encrypted address of the description of the last version |
| plugins.updater.hosts | the names of the only hosts that may answer: that of the address, and those where it sends for the files |

An entry missing, or one more that is not in the table, and the updates stay off. The description of the last version is a JSON file with version (three numbers), notes, and platforms: for each system, such as windows-x86_64 or linux-x86_64, the url of its file and its signature. `python -B tools/latest.py INSTALLER NOTES` writes it for Windows, and refuses a signature made for another file or version. The version is also inside the signature, which the command line of Tauri writes, and has to be the same. On Linux only the AppImage updates itself. A release also carries a copy of the installer named TokTach-setup.exe, for the download button of the project page.

## The key of the reports

The entry plugins.report.pubkey, in the settings of the build, is the public key that closes the reports for the developer. Who gives out a changed version must put their own there, or take it away. Without it, or with one that is not 64 hexadecimal digits, the dialog offers only the readable file. It is made and used by the developer:

```text
monitor-cli report-key --to FILE
monitor-cli report-open --key FILE --file REPORT
```

The first writes the private key in a new file, refused inside a repository, and prints the public one. Who loses the private key cannot open the reports closed until then.

## The key of the updates

The private key and its password are read from the variables TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD: they never enter a file of the project. Who loses the key cannot update the programs already installed. Who gives out a changed version puts their own public key in the settings, or takes it away: with ours it would accept our versions in place of theirs.
