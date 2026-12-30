//! The texts of the licenses that the installer leaves beside the program. A page asks for one of
//! them by name: no path and no address ever comes from it.

use monitor_reader::quiet::quiet;
use std::io::Result;
use std::path::{Path, PathBuf};
use std::thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// That of this program.
    License,
    /// The folder with those of its components.
    Others,
}

impl Text {
    pub fn from_name(name: &str) -> Option<Text> {
        match name {
            "license" => Some(Text::License),
            "others" => Some(Text::Others),
            _ => None,
        }
    }

    /// Where it is among the files that came with the program.
    pub fn place(self, resources: &Path) -> PathBuf {
        resources.join(match self {
            Text::License => "LICENSE.txt",
            Text::Others => "licenses",
        })
    }

    /// Opens it as the user would, with the program chosen in the system.
    pub fn open(self, resources: &Path) -> Result<()> {
        let place = self.place(resources);
        place.metadata()?;
        let mut opening = quiet(opener()).arg(place).spawn()?;
        // On Linux one that nobody waits for would stay among the programs.
        thread::spawn(move || opening.wait());
        Ok(())
    }
}

/// With its whole path, so that no other program with the same name can take its place.
#[cfg(windows)]
fn opener() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&windows).join("explorer.exe")
}

#[cfg(not(windows))]
fn opener() -> PathBuf {
    "xdg-open".into()
}
