//! Presence detection: is this AI here, and in which sense?
//!
//! Only a closed list from the catalog is ever asked about, one yes or no per item. The probe
//! has no way to return the content of a file or the value of a variable, so detection cannot
//! leak a secret by construction. Network access is not part of it: a port is only asked about
//! on this machine.

use serde_json::Value;

/// Answers yes or no about this machine. Real and fake probes are interchangeable.
pub trait Probe {
    fn path_exists(&self, path: &str) -> bool;
    fn env_is_set(&self, name: &str) -> bool;
    fn on_path(&self, program: &str) -> bool;
    /// False when the program is there but what it needs to start is missing.
    fn can_start(&self, _program: &str) -> bool {
        true
    }
    fn port_open(&self, port: u16) -> bool;
    fn process_running(&self, name: &str) -> bool;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetectSpec {
    pub executables: Vec<String>,
    pub paths: Vec<String>,
    pub env_names: Vec<String>,
    pub local_ports: Vec<u16>,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceKind {
    Executable,
    Path,
    EnvName,
    Port,
    Process,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub kind: EvidenceKind,
    /// What was found: a name, a path or a port. Never a value.
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presence {
    pub evidence: Vec<Evidence>,
}

impl Presence {
    fn has(&self, kinds: &[EvidenceKind]) -> bool {
        self.evidence.iter().any(|e| kinds.contains(&e.kind))
    }

    /// A program or a data folder is on this machine.
    pub fn installed(&self) -> bool {
        self.has(&[EvidenceKind::Executable, EvidenceKind::Path])
    }

    /// A process is running or a local port answers.
    pub fn running(&self) -> bool {
        self.has(&[EvidenceKind::Port, EvidenceKind::Process])
    }

    /// A variable that usually holds a key exists (only its name was looked at).
    pub fn configured(&self) -> bool {
        self.has(&[EvidenceKind::EnvName])
    }

    pub fn any(&self) -> bool {
        !self.evidence.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetectError {
    NotAnObject,
    MissingList(String),
    BadItem(String),
}

/// Ask about every item of one kind and keep the ones that are there.
fn collect<T: ToString>(
    evidence: &mut Vec<Evidence>,
    kind: EvidenceKind,
    items: &[T],
    is_there: impl Fn(&T) -> bool,
) {
    for item in items.iter().filter(|item| is_there(item)) {
        evidence.push(Evidence {
            kind,
            label: item.to_string(),
        });
    }
}

pub fn detect(spec: &DetectSpec, probe: &dyn Probe) -> Presence {
    let mut evidence = Vec::new();
    collect(
        &mut evidence,
        EvidenceKind::Executable,
        &spec.executables,
        |n| probe.on_path(n),
    );
    collect(&mut evidence, EvidenceKind::Path, &spec.paths, |p| {
        probe.path_exists(p)
    });
    collect(&mut evidence, EvidenceKind::EnvName, &spec.env_names, |n| {
        probe.env_is_set(n)
    });
    collect(&mut evidence, EvidenceKind::Port, &spec.local_ports, |p| {
        probe.port_open(*p)
    });
    collect(&mut evidence, EvidenceKind::Process, &spec.processes, |n| {
        probe.process_running(n)
    });
    Presence { evidence }
}

fn list<'a>(
    object: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a [Value], DetectError> {
    object
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| DetectError::MissingList(key.into()))
}

fn texts(object: &serde_json::Map<String, Value>, key: &str) -> Result<Vec<String>, DetectError> {
    list(object, key)?
        .iter()
        .map(|item| item.as_str().map(str::to_string))
        .collect::<Option<_>>()
        .ok_or_else(|| DetectError::BadItem(key.into()))
}

fn ports(object: &serde_json::Map<String, Value>, key: &str) -> Result<Vec<u16>, DetectError> {
    list(object, key)?
        .iter()
        .map(|item| item.as_u64().and_then(|port| u16::try_from(port).ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| DetectError::BadItem(key.into()))
}

/// Read the `detect` object of a catalog entry. Unknown keys are tolerated.
pub fn spec_from_json(value: &Value) -> Result<DetectSpec, DetectError> {
    let object = value.as_object().ok_or(DetectError::NotAnObject)?;
    Ok(DetectSpec {
        executables: texts(object, "executables")?,
        paths: texts(object, "paths")?,
        env_names: texts(object, "env_names")?,
        local_ports: ports(object, "local_ports")?,
        processes: texts(object, "processes")?,
    })
}
