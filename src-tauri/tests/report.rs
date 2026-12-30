//! The settings of the build have a key for the reports. Were it wrong, the choice to export for
//! the developer would go away in silence.

use monitor_reader::sealed::PublicKey;
use serde_json::Value;

#[test]
fn the_key_of_the_reports_can_be_used() {
    let settings: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let key = settings["plugins"]["report"]["pubkey"].as_str().unwrap();
    assert!(PublicKey::from_text(key).is_some());
}
