//! What is asked to the place of the versions, and which file is accepted as ours. The files were
//! signed with a key made for these tests and used nowhere else.

use monitor_core::egress::{Egress, Limits, Policy, Request, Response, Transport, TransportError};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::time::Duration;
use toktach::release::{ask, is_ours, key, newer, Release};
use toktach::update::Fault;

const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDhDMzE5OEZGRkE0OTYwQUYKUldTdllFbjYvNWd4akptbVV6czY3TlhCVG1vdElMTkI0djV4SmR6ajk0b0N4Qi9vZm9BYnVvV3kK";
const FILE: &[u8] = b"MZ the program";
/// Of the file above, as version 2.0.0.
const SIGNED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTdllFbjYvNWd4akdVTDQyUDRURWdvNnVSRjVNMzg3VmdjODlldmNlS0hDcEpDN0dkVFNVSFgxeVI5cjZoc2ZPekJ2cGp1dWtvMzIxbzhiQlMzNHZod3lCaXAvQ1VsTWdRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NDg4NTcwCWZpbGU6dHdvLmV4ZQl2ZXJzaW9uOjIuMC4wCnA2ZFpWQXNEb2NUbExCREpYWlAxWU5UQXNPMXgzRGQ2ZTcyZHFJRlRqZFFlNEl3aW9RekV5NmFmZEgyY01OVGVPT1l3QVFrVm1CWmFlMUxtRlBKQkJRPT0K";
/// Of the same file, without saying a version.
const NO_VERSION: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTdllFbjYvNWd4alB5Y1FoRTBVRTVMV0ZHdVJwUHNZMmVlamVUVHJydHQ1RFRRazhZMDRkTXJmYXpMZU5vcmd5V0pIajF6bFJmbHZ4bjV4YTQ5QXErNkl5b3h3a3lUeXdFPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NDg4NTcwCWZpbGU6dHdvLmV4ZQpHRmx3YW4xSHlyb2c3V3hKTU1JQzhDbzA5S1QzcStabzZGOTYvaVlDUTBYdm5XeHVVVE9NYlRqNm16dzBkTlZUM3hqb0tWKzA5ZVpUOTJBa0ErU1ZCQT09Cg==";

fn release(version: &str, signature: &str) -> Release {
    Release {
        version: version.into(),
        notes: vec![],
        address: String::new(),
        signature: signature.into(),
    }
}

/// The same signature with some words of its text changed, written again as it travels.
fn altered(from: &str, to: &str) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let text = toktach::release::plain(SIGNED).unwrap();
    assert!(text.contains(from));
    let mut written = String::new();
    for three in text.replace(from, to).as_bytes().chunks(3) {
        let held = three
            .iter()
            .fold(0, |held, &byte| held << 8 | u32::from(byte));
        let held = held << (8 * (3 - three.len()));
        for place in 0..=three.len() {
            let letter = held >> (18 - 6 * place) & 63;
            written.push(LETTERS[letter as usize] as char);
        }
    }
    written
}

#[test]
fn only_our_file_of_that_version_is_accepted() {
    let key = key(KEY).unwrap();
    assert!(is_ours(FILE, &release("2.0.0", SIGNED), &key));
    let mut changed = FILE.to_vec();
    changed[5] ^= 1;
    assert!(!is_ours(&changed, &release("2.0.0", SIGNED), &key));
    assert!(!is_ours(&FILE[1..], &release("2.0.0", SIGNED), &key));
    assert!(!is_ours(b"", &release("2.0.0", SIGNED), &key));
}

#[test]
fn an_older_file_is_not_accepted_as_a_newer_version() {
    let key = key(KEY).unwrap();
    assert!(!is_ours(FILE, &release("2.0.1", SIGNED), &key));
    assert!(!is_ours(FILE, &release("2.0.0", NO_VERSION), &key));
    // The version in the signature cannot be rewritten without the private key.
    assert!(is_ours(
        FILE,
        &release("2.0.0", &altered("2.0.0", "2.0.0")),
        &key
    ));
    let rewritten = altered("version:2.0.0", "version:2.0.1");
    assert!(!is_ours(FILE, &release("2.0.1", &rewritten), &key));
}

#[test]
fn what_is_not_a_signature_or_a_key_is_refused() {
    let ours = key(KEY).unwrap();
    for bad in ["", "=", "è", "AAAA", KEY, &SIGNED[..300]] {
        assert!(!is_ours(FILE, &release("2.0.0", bad), &ours), "{bad}");
    }
    for bad in ["", "key", SIGNED, &KEY[..100]] {
        assert!(key(bad).is_none(), "{bad}");
    }
    // Another key, although of the right form.
    let other = "dW50cnVzdGVkIGNvbW1lbnQ6IGtleQpSV1FmNkxSQ0dBOWk1M21sWWVjTzRJelQ1MVRHUHB2V3VjTlNDaDFDQk0wUVRhTG43M1k3R0ZPMwo=";
    let other = key(other).unwrap();
    assert!(!is_ours(FILE, &release("2.0.0", SIGNED), &other));
}

fn told(change: impl Fn(&mut Value)) -> Result<Option<Release>, Fault> {
    let mut answer = json!({
        "version": "0.10.0",
        "notes": "- One",
        "platforms": { "here": { "url": "https://a.invalid/f", "signature": "s" } },
    });
    change(&mut answer);
    newer(answer.to_string().as_bytes(), "0.9.1", "here")
}

#[test]
fn only_a_higher_version_is_offered() {
    let found = told(|_| {}).unwrap().unwrap();
    assert_eq!(
        (found.version.as_str(), &found.notes[..]),
        ("0.10.0", &["One".to_string()][..])
    );
    assert_eq!(
        (found.address.as_str(), found.signature.as_str()),
        ("https://a.invalid/f", "s")
    );
    for version in ["0.9.1", "0.9.0", "0.0.99"] {
        assert_eq!(
            told(|answer| answer["version"] = json!(version)),
            Ok(None),
            "{version}"
        );
    }
    for version in ["1.0.0", "0.9.2"] {
        assert!(told(|answer| answer["version"] = json!(version))
            .unwrap()
            .is_some());
    }
}

#[test]
fn an_answer_of_another_form_is_a_failure_and_not_an_offer() {
    for version in [
        "",
        "1",
        "1.0",
        "1.0.0.0",
        "1.0.0-beta",
        "v1.0.0",
        "+1.0.0",
        "1.0.x",
        "01.0.0",
        r"1.0.0\..\x",
    ] {
        assert_eq!(
            told(|answer| answer["version"] = json!(version)),
            Err(Fault::Network),
            "{version}"
        );
    }
    assert_eq!(
        told(|answer| answer["platforms"] = json!({})),
        Err(Fault::Network)
    );
    assert_eq!(
        told(|answer| answer["platforms"]["here"]["url"] = json!(1)),
        Err(Fault::Network)
    );
    assert_eq!(newer(b"<html>", "0.9.1", "here"), Err(Fault::Network));
    assert!(told(|answer| answer["notes"] = json!(null))
        .unwrap()
        .unwrap()
        .notes
        .is_empty());
}

/// Gives its answers one after the other, and keeps the addresses that it was asked.
struct Spy {
    answers: RefCell<Vec<(u16, &'static str)>>,
    asked: RefCell<Vec<String>>,
}

impl Transport for &Spy {
    fn send(&self, request: &Request, _: &Limits) -> Result<Response, TransportError> {
        self.asked.borrow_mut().push(request.url.clone());
        let (status, to) = self.answers.borrow_mut().remove(0);
        Ok(Response {
            status,
            headers: vec![("location".into(), to.into())],
            body: b"body".to_vec(),
        })
    }
}

fn asked(answers: &[(u16, &'static str)]) -> (Result<Vec<u8>, String>, Vec<String>) {
    let spy = Spy {
        answers: RefCell::new(answers.to_vec()),
        asked: RefCell::default(),
    };
    let policy = Policy {
        allowed_hosts: vec!["a.invalid".into(), "b.invalid".into()],
        timeout: Duration::from_secs(1),
        max_body: 100,
        user_agent: "test".into(),
    };
    let answer = ask(
        &Egress::new(&spy, policy),
        "https://a.invalid/x/y?z",
        &mut |_, _| true,
    );
    (answer, spy.asked.take())
}

#[test]
fn it_goes_where_it_is_sent_only_among_the_hosts_of_the_build() {
    let (answer, seen) = asked(&[(302, "https://b.invalid/1"), (307, "/2"), (200, "")]);
    assert_eq!(answer.unwrap(), b"body");
    assert_eq!(seen[1..], ["https://b.invalid/1", "https://b.invalid/2"]);
    for to in [
        "https://c.invalid/1",
        "http://b.invalid/1",
        "//c.invalid/1",
        "https://b.invalid@c.invalid/",
        "file:///c",
        "other",
        "",
    ] {
        let (answer, seen) = asked(&[(302, to), (200, "")]);
        assert!(answer.is_err(), "{to}");
        assert_eq!(seen.len(), 1, "{to}");
    }
}

#[test]
fn it_is_not_sent_around_for_ever_and_an_error_is_not_a_file() {
    let (answer, seen) = asked(&[(302, "/again"); 20]);
    assert!(answer.is_err());
    assert_eq!(seen.len(), 6);
    for status in [204, 304, 404, 500] {
        assert!(asked(&[(status, "/x")]).0.is_err(), "{status}");
    }
}
