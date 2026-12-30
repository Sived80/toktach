//! The texts of the licenses of the components, which must travel with the program. They hold the
//! names of their authors, so they are taken from the packages while building and never kept here.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};

const BEGINNINGS: [&str; 6] = [
    "license",
    "licence",
    "copying",
    "copyright",
    "notice",
    "unlicense",
];
const LINE: &str =
    "================================================================================";
/// For the packages that name this license without carrying its text.
const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

/// What the maker of the installer puts in it and in the uninstaller: Cargo does not know of it.
const INSTALLER: &str =
    "nsis_tauri_utils | MIT OR Apache-2.0 | https://github.com/tauri-apps/nsis-tauri-utils
NSIS | Zlib, and CPL-1.0 with an exception for LZMA | https://nsis.sourceforge.io
";
const INSTALLER_OWNER: &str =
    "Copyright (c) 2019 - 2022 Tauri Programme within The Commons Conservancy";
const NSIS: &str = "Copyright (C) 1999-2026 Contributors

This software is provided 'as-is', without any express or implied warranty. In no event will the authors be held liable for any damages arising from the use of this software.

Permission is granted to anyone to use this software for any purpose, including commercial applications, and to alter it and redistribute it freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim that you wrote the original software. If you use this software in a product, an acknowledgment in the product documentation would be appreciated but is not required.

2. Altered source versions must be plainly marked as such, and must not be misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.

The LZMA compression module is under the Common Public License version 1.0, with this exception: its authors expressly permit you to statically or dynamically link your code (or bind by name) to its files without subjecting your linked code to the terms of that license. TokTach does not change it; its source is at the address above.";

pub struct Package {
    pub name: String,
    pub version: String,
    pub license: String,
    /// Where its source is.
    pub source: String,
    pub authors: Vec<String>,
    pub folder: PathBuf,
}

/// The packages known to Cargo that are in the list of what enters the program.
pub fn packages(known: &Value, list: &str) -> Option<Vec<Package>> {
    let listed = |name: &str, version: &str| {
        let start = format!("{name} | {version} | ");
        list.lines().any(|line| line.starts_with(&start))
    };
    let mut found = Vec::new();
    for package in known["packages"].as_array()? {
        let word = |key: &str| package[key].as_str().unwrap_or_default().to_owned();
        let (name, version) = (word("name"), word("version"));
        if listed(&name, &version) {
            let authors = package["authors"].as_array()?.iter();
            found.push(Package {
                license: word("license"),
                source: word("repository"),
                authors: authors
                    .filter_map(|a| Some(a.as_str()?.to_owned()))
                    .collect(),
                folder: Path::new(&word("manifest_path")).parent()?.to_owned(),
                name,
                version,
            });
        }
    }
    Some(found)
}

/// Not the files of code with such a name.
fn is_text(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    BEGINNINGS.iter().any(|start| name.starts_with(start))
        && ![".rs", ".html", ".spdx"]
            .iter()
            .any(|end| name.ends_with(end))
}

fn collect(folder: &Path, texts: &mut Vec<String>) -> Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), texts)?;
        } else if is_text(&entry.file_name().to_string_lossy()) {
            let text = fs::read(entry.path())?;
            let text = String::from_utf8_lossy(&text).replace('\r', "");
            texts.push(text.trim_end().to_owned());
        }
    }
    Ok(())
}

fn texts_of(package: &Package) -> Result<Vec<String>> {
    let mut texts = Vec::new();
    collect(&package.folder, &mut texts)?;
    if texts.is_empty() {
        if !package.license.split([' ', '/']).any(|name| name == "MIT") {
            let why = format!("no text of the license in {}", package.name);
            return Err(Error::other(why));
        }
        let owners = match package.authors.as_slice() {
            [] => format!("the authors of {}", package.name),
            authors => authors.join(", "),
        };
        texts.push(format!("MIT License\n\nCopyright (c) {owners}\n\n{MIT}"));
    }
    Ok(texts)
}

/// First the packages, then each text once, under the names of those that carry it.
pub fn text(packages: &[Package]) -> Result<String> {
    let mut list = String::new();
    let mut users: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in packages {
        let title = format!("{} {}", package.name, package.version);
        list += &format!("{title} | {} | {}\n", package.license, package.source);
        for text in texts_of(package)? {
            let names = users.entry(text).or_default();
            if !names.contains(&title) {
                names.push(title.clone());
            }
        }
    }
    let texts = users
        .iter()
        .map(|(text, names)| format!("\n{LINE}\n{}\n{LINE}\n\n{text}\n", names.join(", ")));
    Ok(format!(
        "TokTach contains these components of others, unchanged. Each line has the name, the \
         license and where the source is; the source of each version is also in the public \
         registry of the packages of Rust. The texts of the licenses follow.\n\n{list}\n\
         The installer and the uninstaller also contain:\n\n{INSTALLER}{}\
         \n{LINE}\nnsis_tauri_utils\n{LINE}\n\nMIT License\n\n{INSTALLER_OWNER}\n\n{MIT}\n\
         \n{LINE}\nNSIS\n{LINE}\n\n{NSIS}\n",
        texts.collect::<String>()
    ))
}
