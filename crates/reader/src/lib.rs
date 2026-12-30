//! Reading this machine: the catalog, what is installed and the local logs.
//!
//! It gives data, never text to show, so every front end can use it. It sends nothing: the caller
//! brings the network transport. Only `ask` starts the programs of the AIs, when the front end wants
//! it, and only `link` changes something of theirs, when the user asks for it.

pub mod ask;
pub mod awake;
pub mod entries;
pub mod files;
pub mod journal;
pub mod kept;
pub mod link;
pub mod locallog;
pub mod logcache;
pub mod packed;
pub mod probe;
pub mod quiet;
pub mod reading;
pub mod report;
pub mod saved;
pub mod sealed;
pub mod session;
