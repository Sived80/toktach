//! Files read within limits: the tail of one, the recent ones of a folder, many until a limit.

use crate::packed::ENDING;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Of one file. Totals that leave out the start of a long conversation are far too low, so only the
/// limit of all the files together cuts it.
pub const DEFAULT_TAIL_BYTES: u64 = DEFAULT_LIMITS.total_bytes;
pub const DEFAULT_MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
pub const DEFAULT_MAX_DEDUPE: usize = 200_000;
pub const DEFAULT_MAX_DEDUPE_BYTES: usize = 32 * 1024 * 1024;
pub const DEFAULT_MAX_DEPTH: usize = 4;

/// How much one run may read, all files together. What is left out is always counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLimits {
    pub total_bytes: u64,
    /// Files read, newest first.
    pub max_files: usize,
    /// Folder entries looked at while listing.
    pub max_entries: usize,
}

pub const DEFAULT_LIMITS: ReadLimits = ReadLimits {
    total_bytes: 4 * 1024 * 1024 * 1024,
    max_files: 2_000,
    max_entries: 50_000,
};

/// Files found in a folder tree, split by whether they can still matter.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Modified inside the period of interest, newest first.
    pub recent: Vec<PathBuf>,
    /// Not modified since the period began: they cannot hold rows inside it.
    pub skipped_old: usize,
    pub unreadable_dirs: usize,
    /// There were more entries than allowed: some files, even recent ones, may be missing.
    pub cut: bool,
}

/// The end of a file, read as it is consumed.
pub struct Tail<R: Read> {
    pub reader: BufReader<io::Take<R>>,
    /// The file is longer than what is read: older lines were left out.
    pub cut: bool,
    /// Most bytes that will be read.
    pub bytes: u64,
    /// Where the reader starts in the file.
    pub start: u64,
}

/// The last `max_bytes` of an input that was `length` bytes long. Nothing appended after that is
/// read. When the input is longer, the first partial line is skipped, so the result always starts
/// at the beginning of a line.
pub fn tail_of<R: Read + Seek>(mut input: R, length: u64, max_bytes: u64) -> io::Result<Tail<R>> {
    if length <= max_bytes {
        input.seek(SeekFrom::Start(0))?;
        return Ok(Tail {
            reader: BufReader::new(input.take(length)),
            cut: false,
            bytes: length,
            start: 0,
        });
    }
    // One byte earlier than the cut tells whether the cut is exactly on a line start.
    let early = length - max_bytes - 1;
    input.seek(SeekFrom::Start(early))?;
    let bytes = max_bytes + 1;
    let mut reader = BufReader::new(input.take(bytes));
    let skipped = reader.skip_until(b'\n')?;
    Ok(Tail {
        reader,
        cut: true,
        bytes,
        start: early + skipped as u64,
    })
}

/// A regular file and its length; anything else could have no end, so it is refused.
pub fn open_regular(path: &Path) -> io::Result<(File, u64)> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    Ok((file, length))
}

/// Written beside and then moved over the old file, which stays whole if this fails.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    let beside = path.with_extension("new");
    fs::write(&beside, bytes)?;
    fs::rename(&beside, path)
}

/// The tail of a regular file.
pub fn open_tail(path: &Path, max_bytes: u64) -> io::Result<Tail<File>> {
    let (file, length) = open_regular(path)?;
    tail_of(file, length, max_bytes)
}

fn modified_seconds(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let elapsed = modified.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(elapsed.as_secs()).ok()
}

struct Walk<'a> {
    matches: &'a dyn Fn(&str) -> bool,
    since_unix: i64,
    entries_left: usize,
    found: Vec<(i64, PathBuf)>,
    listing: Listing,
}

impl Walk<'_> {
    fn file(&mut self, path: PathBuf) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // While a program compresses a log both can be there: only one of them counts.
        let is_packed = |plain| (self.matches)(plain) && !path.with_file_name(plain).exists();
        if !(self.matches)(name) && !name.strip_suffix(ENDING).is_some_and(is_packed) {
            return;
        }
        match modified_seconds(&path) {
            Some(seconds) if seconds >= self.since_unix => self.found.push((seconds, path)),
            _ => self.listing.skipped_old += 1,
        }
    }

    /// Symbolic links are neither followed nor listed, so a link loop cannot trap the walk.
    fn dir(&mut self, dir: &Path, depth_left: usize) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            if self.entries_left == 0 {
                self.listing.cut = true;
                return Ok(());
            }
            self.entries_left -= 1;
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_file() {
                self.file(entry.path());
            } else if kind.is_dir()
                && depth_left > 0
                && self.dir(&entry.path(), depth_left - 1).is_err()
            {
                self.listing.unreadable_dirs += 1;
            }
        }
        Ok(())
    }
}

/// Files with `extension` under `dir`, also compressed, down to `max_depth` folder levels. Files not modified
/// since `since_unix` are counted but not listed. At most `max_entries` entries are looked at.
pub fn list_recent(
    dir: &Path,
    extension: &str,
    since_unix: i64,
    max_depth: usize,
    max_entries: usize,
) -> io::Result<Listing> {
    let matches = |name: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
    };
    list_matching(dir, &matches, since_unix, max_depth, max_entries)
}

/// `list_recent` for the files whose name passes the check.
pub fn list_matching(
    dir: &Path,
    matches: &dyn Fn(&str) -> bool,
    since_unix: i64,
    max_depth: usize,
    max_entries: usize,
) -> io::Result<Listing> {
    let mut walk = Walk {
        matches,
        since_unix,
        entries_left: max_entries,
        found: Vec::new(),
        listing: Listing::default(),
    };
    walk.dir(dir, max_depth)?;
    walk.found
        .sort_by_key(|(seconds, _)| std::cmp::Reverse(*seconds));
    walk.listing.recent = walk.found.into_iter().map(|(_, path)| path).collect();
    Ok(walk.listing)
}

/// The first second of the longest window.
pub fn period_start(windows: &[u64], now_unix: i64) -> i64 {
    let longest = windows.iter().copied().max().unwrap_or(0);
    now_unix.saturating_sub(i64::try_from(longest).unwrap_or(i64::MAX))
}

/// What happened to the files of one run.
#[derive(Default)]
pub struct FileCounts {
    pub read: usize,
    pub unreadable: usize,
    pub cut: usize,
    pub over_limit: usize,
}

/// What reading one file took.
pub struct FileRead {
    pub bytes: u64,
    /// Older lines were left out.
    pub cut: bool,
}

/// Read each file, newest first, until a limit is reached; `read` gets the most bytes it may use.
/// A file that cannot be read is counted.
pub fn read_files(
    mut read: impl FnMut(&Path, u64) -> io::Result<FileRead>,
    paths: &[PathBuf],
    tail_bytes: u64,
    limits: &ReadLimits,
) -> FileCounts {
    let mut counts = FileCounts::default();
    let mut bytes_left = limits.total_bytes;
    for (index, path) in paths.iter().enumerate() {
        if index >= limits.max_files || bytes_left == 0 {
            counts.over_limit = paths.len() - index;
            break;
        }
        let Ok(file) = read(path, tail_bytes.min(bytes_left)) else {
            counts.unreadable += 1;
            continue;
        };
        bytes_left = bytes_left.saturating_sub(file.bytes);
        counts.read += 1;
        counts.cut += usize::from(file.cut);
    }
    counts
}
