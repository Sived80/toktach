//! A report that only one person can open: closed with a public key that is in the program, opened
//! with the private one that never leaves who looks into the problems.
//!
//! The form is the sealed box of libsodium: a new key pair for each file, so the program itself
//! cannot open again what it closed. Around it there is only plain text, for the places that take
//! nothing else as an attachment.

use crypto_box::aead::rand_core::RngCore;
use crypto_box::aead::OsRng;
use crypto_box::SecretKey;

const INTRO: &str = "TOKTACH ENCRYPTED REPORT (v1)
Only the developer of TokTach can open this file. It has no conversation, account, address or name.
";
const BEGIN: &str = "-----BEGIN TOKTACH REPORT-----";
const END: &str = "-----END TOKTACH REPORT-----";
/// Bytes in a line, two letters each.
const LINE: usize = 38;
const KEY_BYTES: usize = 32;

fn letters(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn bytes(letters: &str) -> Option<Vec<u8>> {
    let pairs = letters.as_bytes().chunks(2).map(|pair| {
        let [high, low] = pair.try_into().ok()?;
        let digit = |letter: u8| char::from(letter).to_digit(16);
        u8::try_from(digit(high)? << 4 | digit(low)?).ok()
    });
    pairs.collect()
}

fn key_bytes(text: &str) -> Option<[u8; KEY_BYTES]> {
    let key: [u8; KEY_BYTES] = bytes(text.trim())?.try_into().ok()?;
    key.iter().any(|byte| *byte != 0).then_some(key)
}

/// False when the system gives no random numbers. Asked first, because what needs them would stop
/// the program.
fn is_random_ready() -> bool {
    OsRng.try_fill_bytes(&mut [0; KEY_BYTES]).is_ok()
}

#[derive(Debug, Clone)]
pub struct PublicKey(crypto_box::PublicKey);

impl PublicKey {
    pub fn from_text(text: &str) -> Option<Self> {
        key_bytes(text).map(|key| Self(key.into()))
    }
}

/// The private key and the public one, as text; None without random numbers.
pub fn new_pair() -> Option<(String, String)> {
    let private = is_random_ready().then(|| SecretKey::generate(&mut OsRng))?;
    let public = private.public_key();
    Some((letters(&private.to_bytes()), letters(public.as_bytes())))
}

/// None when it could not be closed: the caller must then write nothing.
pub fn seal(report: &str, key: &PublicKey) -> Option<String> {
    let closed = is_random_ready().then(|| key.0.seal(&mut OsRng, report.as_bytes()))?;
    let mut file = format!("{INTRO}{BEGIN}\n");
    for line in closed.ok()?.chunks(LINE) {
        file.push_str(&letters(line));
        file.push('\n');
    }
    file.push_str(END);
    file.push('\n');
    Some(file)
}

/// None for another key, a changed file or something else.
pub fn unseal(file: &str, private: &str) -> Option<String> {
    let (_, rest) = file.split_once(BEGIN)?;
    let (body, _) = rest.split_once(END)?;
    let body: String = body.split_whitespace().collect();
    let key = SecretKey::from(key_bytes(private)?);
    String::from_utf8(key.unseal(&bytes(&body)?).ok()?).ok()
}
