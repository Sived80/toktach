//! Opening with the computer, only for the present user and only if the user wants it. The system
//! is the one that knows: nothing about it is kept among the choices of the app.

use std::io::Result;
use std::path::{Path, PathBuf};

/// Not the name of the product: the installer made by Tauri removes the entry with that name, also
/// when a newer version is installed by hand.
pub const NAME: &str = "toktach.desktop";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// The user turned it off in the system, and only there it can be turned on.
    Blocked,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Off => "off",
            State::On => "on",
            State::Blocked => "blocked",
        }
    }
}

/// The entry of one copy of the program. That of another copy is never removed.
pub struct Startup {
    place: PathBuf,
    program: String,
}

impl Startup {
    /// Where the system looks. None if this cannot be known.
    pub fn new() -> Option<Startup> {
        let program = system::program()?;
        Some(Startup::at(&system::place()?, &program))
    }

    pub fn at(place: &Path, program: &Path) -> Startup {
        Startup {
            place: place.to_path_buf(),
            program: program.to_string_lossy().into_owned(),
        }
    }

    pub fn state(&self) -> Result<State> {
        system::state(self)
    }

    pub fn set(&self, wanted: bool) -> Result<()> {
        if wanted {
            system::add(self)
        } else if system::is_mine(self)? {
            system::remove(self)
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
mod system {
    use super::{Startup, State, NAME};
    use crate::registry;
    use std::io::Result;
    use std::path::PathBuf;

    pub fn program() -> Option<PathBuf> {
        std::env::current_exe().ok()
    }

    pub fn place() -> Option<PathBuf> {
        Some("Software\\Microsoft\\Windows\\CurrentVersion".into())
    }

    fn run(startup: &Startup) -> String {
        format!("{}\\Run", startup.place.display())
    }

    /// Where the Task Manager writes what the user turns off.
    fn approved(startup: &Startup) -> String {
        format!(
            "{}\\Explorer\\StartupApproved\\Run",
            startup.place.display()
        )
    }

    fn line(startup: &Startup) -> String {
        format!("\"{}\"", startup.program)
    }

    pub fn is_mine(startup: &Startup) -> Result<bool> {
        Ok(registry::text(&run(startup), NAME)?.is_some_and(|text| text == line(startup)))
    }

    /// Windows marks what is turned off with an odd first byte.
    pub fn state(startup: &Startup) -> Result<State> {
        if !is_mine(startup)? {
            return Ok(State::Off);
        }
        let mark = registry::bytes(&approved(startup), NAME)?;
        let is_off = mark.is_some_and(|mark| mark.first().is_some_and(|first| first % 2 == 1));
        Ok(if is_off { State::Blocked } else { State::On })
    }

    pub fn add(startup: &Startup) -> Result<()> {
        registry::set_text(&run(startup), NAME, &line(startup))
    }

    pub fn remove(startup: &Startup) -> Result<()> {
        registry::remove(&run(startup), NAME)?;
        registry::remove(&approved(startup), NAME)
    }
}

/// The desktops of Linux open what they find in one folder.
#[cfg(not(windows))]
mod system {
    use super::{Startup, State, NAME};
    use monitor_reader::files::write_whole;
    use monitor_reader::probe::home_folder;
    use std::fs;
    use std::io::{ErrorKind, Result};
    use std::path::PathBuf;

    /// An `AppImage` runs from a folder that is there only meanwhile: it says where its file is.
    pub fn program() -> Option<PathBuf> {
        let image = std::env::var_os("APPIMAGE").map(PathBuf::from);
        image.or_else(|| std::env::current_exe().ok())
    }

    pub fn place() -> Option<PathBuf> {
        let chosen = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let config = chosen.filter(|folder| folder.is_absolute());
        let config = config.unwrap_or_else(|| home_folder().join(".config"));
        config.is_absolute().then(|| config.join("autostart"))
    }

    fn file(startup: &Startup) -> PathBuf {
        startup.place.join(format!("{NAME}.desktop"))
    }

    /// Between quotes some signs need a mark before them, which is itself written twice.
    fn line(startup: &Startup) -> String {
        let mut program = String::new();
        for sign in startup.program.chars() {
            match sign {
                '\\' => program.push_str("\\\\\\\\"),
                '"' | '`' | '$' => program.extend(['\\', '\\', sign]),
                '%' => program.push_str("%%"),
                _ => program.push(sign),
            }
        }
        format!("Exec=\"{program}\"")
    }

    fn whole(startup: &Startup) -> String {
        let line = line(startup);
        format!("[Desktop Entry]\nType=Application\nName=TokTach\n{line}\nTerminal=false\n")
    }

    fn read(startup: &Startup) -> Result<String> {
        match fs::read_to_string(file(startup)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
            read => read,
        }
    }

    pub fn is_mine(startup: &Startup) -> Result<bool> {
        let line = line(startup);
        Ok(read(startup)?.lines().any(|one| one == line))
    }

    /// A file changed by the desktop, which so turns it off, is no longer the one written here.
    pub fn state(startup: &Startup) -> Result<State> {
        let is_whole = read(startup)? == whole(startup);
        Ok(if is_whole { State::On } else { State::Off })
    }

    pub fn add(startup: &Startup) -> Result<()> {
        write_whole(&file(startup), whole(startup).as_bytes())
    }

    pub fn remove(startup: &Startup) -> Result<()> {
        fs::remove_file(file(startup))
    }
}
