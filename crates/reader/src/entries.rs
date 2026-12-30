//! The entries of the catalog folder, read once and shared by the commands that need them.

use monitor_core::detect::{spec_from_json, DetectSpec};
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::Value;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// A catalog entry reduced to what the commands need.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    /// The name without the part in brackets that explains it.
    pub name: String,
    /// How common its use is; the most common ones come first.
    pub rank: u64,
    /// Its models run on this machine.
    pub local: bool,
    pub detect: DetectSpec,
    pub routes: Vec<RouteSpec>,
}

/// Why an entry cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unusable {
    /// The entry, or its file when the entry has no readable name.
    pub name: String,
    pub reason: &'static str,
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} error={}", self.name, self.reason)
    }
}

/// An entry that can be used, or why it cannot.
#[derive(Debug, Clone)]
pub enum Loaded {
    Entry(Entry),
    Unusable(Unusable),
}

/// Most bytes of one catalog file.
pub const MAX_ENTRY_BYTES: u64 = 256 * 1024;
/// Most catalog files; more is an error, because reading only some would hide the others.
pub const MAX_CATALOG_FILES: usize = 256;
const UNREADABLE_ENTRY: &str = "unreadable_entry";
const BAD_ROUTE: &str = "bad_route";

/// The JSON of one catalog file, or the reason it cannot be used. Never holds more than one byte
/// over the limit, whatever the size of the file.
fn read_entry(path: &Path) -> Result<Value, &'static str> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| UNREADABLE_ENTRY)?;
    if bytes.len() as u64 > MAX_ENTRY_BYTES {
        return Err("entry_too_large");
    }
    serde_json::from_slice(&bytes).map_err(|_| UNREADABLE_ENTRY)
}

/// An entry whose id and detection spec are good; its routes have not been looked at.
pub struct RawEntry {
    pub id: String,
    pub detect: DetectSpec,
    name: String,
    rank: u64,
    local: bool,
    stem: String,
    routes: Option<Value>,
}

fn unusable(name: &str, reason: &'static str) -> Unusable {
    Unusable {
        name: name.into(),
        reason,
    }
}

/// The id and the detection spec; `None` when the shape is wrong.
fn head_of(value: &Value) -> Option<(String, DetectSpec)> {
    Some((
        value.get("id")?.as_str()?.to_string(),
        spec_from_json(value.get("detect")?).ok()?,
    ))
}

/// The name to show; an entry without one shows its id.
fn name_of(value: &Value, id: &str) -> String {
    let full = value.get("name").and_then(Value::as_str).unwrap_or(id);
    full.split(" (").next().unwrap_or(full).to_string()
}

/// One file up to what every command needs, or why it cannot be used.
fn load_raw(path: &Path) -> Result<RawEntry, Unusable> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
    let mut value = read_entry(path).map_err(|reason| unusable(stem, reason))?;
    let (id, detect) = head_of(&value).ok_or_else(|| unusable(stem, UNREADABLE_ENTRY))?;
    Ok(RawEntry {
        name: name_of(&value, &id),
        local: value.get("category").is_some_and(|kind| kind == "local"),
        rank: value
            .get("common_use_rank")
            .and_then(Value::as_u64)
            .unwrap_or(u64::MAX),
        id,
        detect,
        stem: stem.to_string(),
        routes: value.get_mut("routes").map(Value::take),
    })
}

impl RawEntry {
    /// The routes, or why the entry cannot be used; one bad route is enough. A local log outside
    /// the paths the entry detects is a bad route.
    pub fn routes(&self) -> Result<Vec<RouteSpec>, &'static str> {
        self.routes
            .as_ref()
            .and_then(Value::as_array)
            .ok_or(UNREADABLE_ENTRY)?
            .iter()
            .map(|route| {
                route_from_json(route)
                    .ok()
                    .filter(|route| route.stays_inside(&self.detect.paths))
                    .ok_or(BAD_ROUTE)
            })
            .collect()
    }
}

/// The entry with its routes checked. A bad route is reported under the id of the entry, a wrong
/// shape under the name of the file.
fn with_routes(raw: RawEntry) -> Result<Entry, Unusable> {
    match raw.routes() {
        Ok(routes) => Ok(Entry {
            id: raw.id,
            name: raw.name,
            rank: raw.rank,
            local: raw.local,
            detect: raw.detect,
            routes,
        }),
        Err(BAD_ROUTE) => Err(unusable(&raw.id, BAD_ROUTE)),
        Err(reason) => Err(unusable(&raw.stem, reason)),
    }
}

/// The catalog files that describe an AI: `*.json`, not starting with an underscore, by name.
fn catalog_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if path.is_file() && name.ends_with(".json") && !name.starts_with('_') {
            files.push(path);
        }
        if files.len() > MAX_CATALOG_FILES {
            return Err(io::ErrorKind::QuotaExceeded.into());
        }
    }
    files.sort();
    Ok(files)
}

/// The one way every command reads the catalog: `use_entry` gets each entry in file order, or why
/// it cannot be used. Only one file is held at a time.
pub fn map_entries<T>(
    dir: &Path,
    use_entry: impl Fn(Result<RawEntry, Unusable>) -> T,
) -> io::Result<Vec<T>> {
    Ok(catalog_files(dir)?
        .iter()
        .map(|path| use_entry(load_raw(path)))
        .collect())
}

/// Every entry of the folder with its routes; broken ones are reported, never fatal.
pub fn load_entries(dir: &Path) -> io::Result<Vec<Loaded>> {
    map_entries(dir, |raw| {
        raw.and_then(with_routes)
            .map_or_else(Loaded::Unusable, Loaded::Entry)
    })
}
