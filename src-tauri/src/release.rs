//! The versions offered by the place of the updates: which one is newer, where its file is, and
//! whether the file is ours. The answer itself is not signed, so nothing in it is believed: the
//! signature covers the file and the version it was made for.

use crate::update::{notes, Fault};
use minisign_verify::{PublicKey, Signature};
use monitor_core::egress::{Egress, Heard, Method, Request, Response, Transport};
use serde_json::Value;

/// How many times an answer may send elsewhere.
const MOST_TURNS: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Three plain numbers.
    pub version: String,
    pub notes: Vec<String>,
    pub address: String,
    pub signature: String,
}

/// The text inside the letters that keys and signatures travel in (base64).
pub fn plain(text: &str) -> Option<String> {
    let (mut bytes, mut held, mut bits) = (Vec::new(), 0_u32, 0);
    for letter in text.trim().trim_end_matches('=').bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    String::from_utf8(bytes).ok()
}

pub fn key(text: &str) -> Option<PublicKey> {
    PublicKey::decode(&plain(text)?).ok()
}

/// Three numbers written in the only way they can be, so that a version is also a safe name.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| {
        let number: u32 = part.parse().ok()?;
        (number.to_string() == part).then_some(number)
    });
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn read(answer: &[u8], present: &str, system: &str) -> Option<Option<Release>> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let version = answer["version"].as_str()?;
    if numbers(version)? <= numbers(present)? {
        return Some(None);
    }
    let file = answer["platforms"].get(system)?;
    Some(Some(Release {
        version: version.into(),
        notes: answer["notes"].as_str().map(notes).unwrap_or_default(),
        address: file["url"].as_str()?.into(),
        signature: file["signature"].as_str()?.into(),
    }))
}

/// The version to offer, if it is higher than the present one.
pub fn newer(answer: &[u8], present: &str, system: &str) -> Result<Option<Release>, Fault> {
    read(answer, present, system).ok_or(Fault::Network)
}

/// True when the file was signed by us as this version. An older file of ours, offered with a
/// higher number, has the wrong version in its signature.
pub fn is_ours(file: &[u8], release: &Release, key: &PublicKey) -> bool {
    let signature = plain(&release.signature).and_then(|text| Signature::decode(&text).ok());
    signature.is_some_and(|signature| {
        // The words beside the signature are to be believed only after this.
        key.verify(file, &signature, false).is_ok()
            && signature
                .trusted_comment()
                .split('\t')
                .find_map(|part| part.strip_prefix("version:"))
                == Some(&release.version)
    })
}

/// Where an answer sends: a whole address, or a path of the same place.
fn next(address: &str, response: &Response) -> Option<String> {
    let mut headers = response.headers.iter();
    let (_, to) = headers.find(|(name, _)| name.eq_ignore_ascii_case("location"))?;
    if !to.starts_with('/') {
        return Some(to.clone());
    }
    let start = address.find("://")? + 3;
    let end = address[start..]
        .find(['/', '?', '#'])
        .map_or(address.len(), |end| start + end);
    (!to.starts_with("//")).then(|| format!("{}{to}", &address[..end]))
}

/// Each address, also those where it is sent, passes the rules of the exit.
pub fn ask<T: Transport>(
    egress: &Egress<T>,
    address: &str,
    heard: Heard,
) -> Result<Vec<u8>, String> {
    let mut address = address.to_owned();
    for _ in 0..=MOST_TURNS {
        let request = Request {
            method: Method::Get,
            url: address.clone(),
            headers: vec![],
        };
        let response = egress.receive(&request, heard);
        let response = response.map_err(|error| format!("{error:?}"))?;
        match response.status {
            200 => return Ok(response.body),
            301 | 302 | 303 | 307 | 308 => {
                address = next(&address, &response).ok_or("sent to no address")?;
            }
            status => return Err(format!("status {status}")),
        }
    }
    Err("sent elsewhere too many times".into())
}
