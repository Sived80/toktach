//! `scan`: what each catalog entry finds on this machine, by kind and name only.

use crate::args::{next_value, require, unknown_flag, ArgsError};
use monitor_core::detect::{detect, EvidenceKind, Presence, Probe};
use monitor_reader::entries::{map_entries, RawEntry};
use std::io;
use std::path::Path;

/// The folder named by `--catalog`.
pub fn parse_scan_args(args: &[String]) -> Result<String, ArgsError> {
    let mut catalog = None;
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        if flag != "--catalog" {
            return Err(unknown_flag(flag));
        }
        catalog = Some(next_value(&mut items, flag)?);
    }
    require(catalog, "--catalog")
}

fn kind_name(kind: EvidenceKind) -> &'static str {
    match kind {
        EvidenceKind::Executable => "executable",
        EvidenceKind::Path => "path",
        EvidenceKind::EnvName => "env",
        EvidenceKind::Port => "port",
        EvidenceKind::Process => "process",
    }
}

fn evidence_text(presence: &Presence) -> String {
    if !presence.any() {
        return "none".into();
    }
    let parts: Vec<String> = presence
        .evidence
        .iter()
        .map(|e| format!("{}:{}", kind_name(e.kind), e.label))
        .collect();
    parts.join(",")
}

fn describe(entry: &RawEntry, probe: &dyn Probe) -> String {
    let presence = detect(&entry.detect, probe);
    let problem = entry
        .routes()
        .map_or_else(|reason| format!(" error={reason}"), |_| String::new());
    format!(
        "{} installed={} running={} configured={} evidence={}{problem}",
        entry.id,
        presence.installed(),
        presence.running(),
        presence.configured(),
        evidence_text(&presence)
    )
}

/// One line per catalog entry: what was found on this machine, by kind and name only. An
/// entry whose routes cannot be used is still described, with the reason `plan` gives at the end.
pub fn scan(dir: &Path, probe: &dyn Probe) -> io::Result<Vec<String>> {
    map_entries(dir, |loaded| {
        loaded.map_or_else(|why| why.to_string(), |entry| describe(&entry, probe))
    })
}
