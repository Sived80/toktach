//! The web engine of the system is found and started by this program, without the loader of its
//! maker, whose source is not public.
#![cfg(windows)]

use std::fs;
use std::path::Path;
use toktach::engine::{installed, starter, usable, version};

fn holds(program: &[u8], words: &[u8]) -> bool {
    program.windows(words.len()).any(|part| part == words)
}

/// If the window asked for one more function of that loader, the linker would put it back in
/// silence.
#[test]
fn the_program_does_not_hold_the_other_loader() {
    let program = fs::read(env!("CARGO_BIN_EXE_toktach")).unwrap();
    assert!(holds(&program, br"\EdgeUpdate\ClientState\"), "this one");
    for word in ["WebView2Loader", "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER"] {
        let wide: Vec<u8> = word.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(!holds(&program, &wide), "{word}");
    }
}

#[test]
fn only_a_whole_path_that_holds_the_engine_is_used() {
    let folder = std::env::temp_dir().join(format!("toktach-engine-{}", std::process::id()));
    let kind = folder.join("EBWebView").join(toktach::engine::KIND);
    fs::create_dir_all(&kind).unwrap();
    let written = folder.to_str().unwrap().to_owned();
    assert_eq!(usable(&written), None);
    fs::write(kind.join("EmbeddedBrowserWebView.dll"), "").unwrap();
    assert_eq!(usable(&written).as_deref(), Some(folder.as_path()));
    // Not a program: it is refused and not started.
    assert!(starter(&folder).is_err());
    fs::remove_dir_all(&folder).unwrap();
    for bad in ["", "EBWebView", r"..\engine", &written] {
        assert_eq!(usable(bad), None, "{bad}");
    }
}

#[test]
fn the_engine_of_this_computer_can_be_started() {
    let folder = installed().expect("Windows comes with the engine");
    let version = version(&folder);
    assert!(version.split('.').all(|part| part.parse::<u32>().is_ok()));
    assert_eq!(folder.file_name(), Path::new(&version).file_name());
    assert!(starter(&folder).is_ok());
}
