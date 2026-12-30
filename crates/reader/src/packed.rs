//! Logs that their program has compressed with Zstandard, read as they were before. The format has
//! a check of the text, but the logs seen do not use it, so a wrong byte can go unnoticed; a file
//! cut short cannot.

use ruzstd::decoding::{FrameDecoder, StreamingDecoder};
use std::io::{self, BufRead, Error, ErrorKind, Read};
use std::path::Path;

/// What the program adds to the name of the log.
pub const ENDING: &str = ".zst";
/// How far back a file may look, which is the memory it needs. The format asks readers for at
/// least this much; the logs seen use a quarter of it.
const MAX_WINDOW_BYTES: u64 = 8 * 1024 * 1024;

pub fn is_packed(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.ends_with(ENDING))
}

type Frame<R> = StreamingDecoder<R, FrameDecoder>;

fn frame<R: Read>(source: R) -> io::Result<Frame<R>> {
    StreamingDecoder::new_with_max_window_size(source, MAX_WINDOW_BYTES).map_err(Error::other)
}

/// The text of a compressed file, one part after the other.
pub struct Unpacked<R: BufRead> {
    /// None when all was read.
    frame: Option<Frame<R>>,
    bytes_left: u64,
}

impl<R: BufRead> Unpacked<R> {
    /// A text longer than `max_bytes` ends with an error: its end alone cannot be read.
    pub fn new(source: R, max_bytes: u64) -> io::Result<Self> {
        Ok(Self {
            frame: Some(frame(source)?),
            bytes_left: max_bytes,
        })
    }
}

impl<R: BufRead> Read for Unpacked<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while let (Some(part), false) = (&mut self.frame, buffer.is_empty()) {
            let count = part.read(buffer)?;
            if count > 0 {
                let left = self.bytes_left.checked_sub(count as u64);
                self.bytes_left = left.ok_or(ErrorKind::FileTooLarge)?;
                return Ok(count);
            }
            let source = self.frame.take().map(StreamingDecoder::into_inner);
            if let Some(mut source) = source {
                if !source.fill_buf()?.is_empty() {
                    self.frame = Some(frame(source)?);
                }
            }
        }
        Ok(0)
    }
}
