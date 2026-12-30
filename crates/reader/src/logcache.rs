//! What was already read of the local logs, kept so that a second reading only reads what
//! was added to each file. `saved` can write it for the next time the program starts, so neither
//! texts nor paths are here: only counts, names of models and marks.
//!
//! A file is recognized by its content: its first bytes and the bytes before the point reached. When
//! either differs, or the file is shorter, it is read again from the start. A change in the middle
//! that keeps both is not noticed: programs add to these logs, they do not edit them.

use crate::files::{open_regular, tail_of, FileRead, Tail};
use crate::packed::{is_packed, Unpacked};
use monitor_core::conversation::LogState;
use monitor_core::jsonl::{digest, Digest, JsonlSpec};
use monitor_core::limits::NewestLimits;
use monitor_core::locallog::LocalLog;
use monitor_core::mark::mark;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Bytes compared at each end of what was read.
const MARK_BYTES: u64 = 1024;
/// Most rows kept, all files together. A file that does not fit is read again every time.
pub const MAX_KEPT_ROWS: usize = 500_000;

/// What the last rows of a file say is true now.
#[derive(Debug, Clone)]
pub(crate) struct Present {
    pub limits: NewestLimits,
    pub state: LogState,
}

impl Present {
    fn see(&mut self, log: &LocalLog, now_unix: i64, row: &Value) {
        self.limits.see(&log.limits, &log.time, now_unix, row);
        self.state.see(&log.state, &log.time, now_unix, row);
    }

    fn is_settled(&self) -> bool {
        self.limits.future == 0 && self.state.is_settled()
    }
}

/// The rows of a file and what they say is true now.
#[derive(Debug)]
pub(crate) struct Content {
    pub rows: Arc<Digest>,
    pub present: Present,
}

#[derive(Debug)]
pub(crate) struct Known {
    /// First byte of the file that has not been read as a finished line.
    pub end: u64,
    /// The marks of the first bytes and of those before `end`.
    pub head: u128,
    pub before_end: u128,
    pub cut: bool,
    pub content: Content,
}

/// The files of one log, valid only for the declaration they were read with.
#[derive(Debug)]
pub(crate) struct Memory {
    pub declared: u128,
    /// How many numbers each row has.
    pub columns: usize,
    /// By the mark of their path.
    pub files: HashMap<u128, Known>,
}

fn path_mark(path: &Path) -> u128 {
    mark(path.as_os_str().as_encoded_bytes())
}

/// What a file holds now.
pub(crate) struct FileContent {
    pub finished: Arc<Digest>,
    pub unfinished: Digest,
    pub present: Present,
    pub read: FileRead,
}

#[derive(Debug)]
pub struct LogCache {
    max_rows: usize,
    pub(crate) now_unix: i64,
    pub(crate) logs: HashMap<String, Memory>,
    /// Bytes of logs read since the start.
    pub bytes_read: u64,
}

impl Default for LogCache {
    fn default() -> Self {
        Self::with_max_rows(MAX_KEPT_ROWS)
    }
}

fn mark_at(file: &mut File, start: u64, length: u64) -> io::Result<u128> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(start))?;
    file.take(length).read_to_end(&mut bytes)?;
    Ok(mark(&bytes))
}

impl Content {
    fn nothing(log: &LocalLog) -> Self {
        Self {
            rows: Arc::default(),
            present: Present {
                limits: NewestLimits::new(log.limits.len()),
                state: LogState::default(),
            },
        }
    }
}

impl Known {
    fn at(file: &mut File, end: u64, cut: bool, content: Content) -> io::Result<Self> {
        let marked = end.min(MARK_BYTES);
        Ok(Self {
            end,
            head: mark_at(file, 0, marked)?,
            before_end: mark_at(file, end - marked, marked)?,
            cut,
            content,
        })
    }

    /// True when the file still starts and goes on as it did.
    fn is_start_of(&self, file: &mut File, length: u64) -> io::Result<bool> {
        let marked = self.end.min(MARK_BYTES);
        Ok(length >= self.end
            && mark_at(file, 0, marked)? == self.head
            && mark_at(file, self.end - marked, marked)? == self.before_end)
    }
}

/// What was added to a file after `start`.
fn added(mut file: File, start: u64, length: u64, cut: bool) -> io::Result<Tail<File>> {
    file.seek(SeekFrom::Start(start))?;
    let bytes = length - start;
    Ok(Tail {
        reader: BufReader::new(file.take(bytes)),
        cut,
        bytes,
        start,
    })
}

impl LogCache {
    pub fn with_max_rows(max_rows: usize) -> Self {
        Self {
            max_rows,
            now_unix: 0,
            logs: HashMap::new(),
            bytes_read: 0,
        }
    }

    /// Start a reading of the log `key`: forget what a clock moved back or a changed declaration
    /// makes useless, and the files that are not there any more.
    pub(crate) fn begin(
        &mut self,
        key: &str,
        log: &LocalLog,
        spec: &JsonlSpec,
        paths: &[PathBuf],
        now_unix: i64,
    ) {
        if now_unix < self.now_unix {
            self.logs.clear();
        }
        self.now_unix = now_unix;
        // Rows say their model only when the log has prices.
        let declared = mark(format!("{log:?} {}", spec.cost.is_some()).as_bytes());
        let columns = spec.tokens.len();
        let nothing = || Memory {
            declared,
            columns,
            files: HashMap::new(),
        };
        let memory = self.logs.entry(key.into()).or_insert_with(nothing);
        if (memory.declared, memory.columns) != (declared, columns) {
            *memory = nothing();
        }
        let present: HashSet<u128> = paths.iter().map(|path| path_mark(path)).collect();
        memory.files.retain(|path, _| present.contains(path));
    }

    fn kept_rows(&self) -> usize {
        let files = self.logs.values().flat_map(|memory| memory.files.values());
        files.map(|known| known.content.rows.len()).sum()
    }

    /// What was read before of this file, when it is still its beginning and little enough was
    /// added since.
    fn take_known(
        &mut self,
        key: &str,
        path: &Path,
        file: &mut File,
        length: u64,
        max_bytes: u64,
    ) -> io::Result<Option<Known>> {
        let memory = self.logs.get_mut(key);
        let known = memory.and_then(|memory| memory.files.remove(&path_mark(path)));
        let Some(known) = known else {
            return Ok(None);
        };
        let resumes =
            length.saturating_sub(known.end) <= max_bytes && known.is_start_of(file, length)?;
        Ok(resumes.then_some(known))
    }

    /// Keep the finished part of a file, if it cannot change by itself and there is room.
    fn keep(&mut self, key: &str, path: &Path, known: Known) {
        let content = &known.content;
        let settled = content.rows.is_settled(self.now_unix) && content.present.is_settled();
        let fits = self.kept_rows() + content.rows.len() <= self.max_rows;
        if let (true, Some(memory)) = (settled && fits, self.logs.get_mut(key)) {
            memory.files.insert(path_mark(path), known);
        }
    }

    /// The content of a file: what was kept and what was added since. At most `max_bytes` are read;
    /// when more was added than that, the file is read as if it were new.
    pub(crate) fn read(
        &mut self,
        key: &str,
        log: &LocalLog,
        spec: &JsonlSpec,
        path: &Path,
        max_bytes: u64,
    ) -> io::Result<FileContent> {
        if is_packed(path) {
            return self.read_packed(key, log, spec, path, max_bytes);
        }
        let (mut file, length) = open_regular(path)?;
        let (mut content, mut tail) =
            match self.take_known(key, path, &mut file, length, max_bytes)? {
                Some(known) => (known.content, added(file, known.end, length, known.cut)?),
                None => (Content::nothing(log), tail_of(file, length, max_bytes)?),
            };
        let now = self.now_unix;
        let mut with_unfinished = None;
        let found = digest(&mut tail.reader, spec, &mut |row, finished| {
            if finished {
                content.present.see(log, now, row);
            } else {
                let mut present = content.present.clone();
                present.see(log, now, row);
                with_unfinished = Some(present);
            }
        });
        self.bytes_read += tail.bytes;
        Arc::make_mut(&mut content.rows).append(found.finished);
        let file_content = FileContent {
            finished: content.rows.clone(),
            unfinished: found.unfinished,
            present: with_unfinished.unwrap_or_else(|| content.present.clone()),
            read: FileRead {
                bytes: tail.bytes,
                cut: tail.cut,
            },
        };
        let end = tail.start + found.finished_bytes;
        let mut file = tail.reader.into_inner().into_inner();
        // Without its marks the file is only read again the next time.
        if let Ok(known) = Known::at(&mut file, end, tail.cut, content) {
            self.keep(key, path, known);
        }
        Ok(file_content)
    }

    /// The content of a compressed file. Nothing is ever added to one, so it is read only once, and
    /// its marks are those of the compressed bytes. One that is damaged or too long gives nothing.
    fn read_packed(
        &mut self,
        key: &str,
        log: &LocalLog,
        spec: &JsonlSpec,
        path: &Path,
        max_bytes: u64,
    ) -> io::Result<FileContent> {
        let (mut file, length) = open_regular(path)?;
        let known = self.take_known(key, path, &mut file, length, 0)?;
        let mut bytes = 0;
        let content = match known {
            Some(known) => known.content,
            None => {
                file.seek(SeekFrom::Start(0))?;
                let mut content = Content::nothing(log);
                let text = Unpacked::new(BufReader::new(&file), max_bytes)?;
                // The last line is finished too, even without its end.
                let mut lines = BufReader::new(text.chain(&b"\n"[..]));
                let now = self.now_unix;
                let found = digest(&mut lines, spec, &mut |row, _| {
                    content.present.see(log, now, row);
                });
                if found.finished.read_error {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                bytes = found.finished_bytes;
                content.rows = Arc::new(found.finished);
                content
            }
        };
        self.bytes_read += bytes;
        let file_content = FileContent {
            finished: content.rows.clone(),
            unfinished: Digest::default(),
            present: content.present.clone(),
            read: FileRead { bytes, cut: false },
        };
        if let Ok(known) = Known::at(&mut file, length, false, content) {
            self.keep(key, path, known);
        }
        Ok(file_content)
    }
}
