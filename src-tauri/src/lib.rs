//! The parts of the window that need no window: where the bar stands, what the user chose, what is
//! known of a newer version, how it is checked and put in its place, and whether the program opens with the computer;
//! the texts of the licenses; on Windows, where the web engine is.

#[cfg(windows)]
pub mod engine;
pub mod install;
pub mod place;
#[cfg(windows)]
pub mod registry;
pub mod release;
pub mod startup;
pub mod store;
pub mod texts;
pub mod update;
