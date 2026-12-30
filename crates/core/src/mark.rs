//! A mark of some bytes: the same bytes give the same mark, and the bytes cannot be read from it.

use std::hash::{DefaultHasher, Hasher};

fn half(salt: u8, bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u8(salt);
    hasher.write(bytes);
    hasher.finish()
}

/// Two halves, so that two different texts with one mark are not to be expected. Another version
/// of the compiler may give other marks: who keeps them must also keep the mark of a known text.
pub fn mark(bytes: &[u8]) -> u128 {
    u128::from(half(1, bytes)) << 64 | u128::from(half(2, bytes))
}
