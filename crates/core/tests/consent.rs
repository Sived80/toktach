use monitor_core::consent::ConsentSet;
use monitor_core::plan::Consents;

#[test]
fn nothing_is_granted_until_the_user_says_so() {
    let consents = ConsentSet::default();
    assert!(!consents.granted("any-route"));
    assert!(consents.is_empty());
}

#[test]
fn a_consent_is_for_one_route_only() {
    let mut consents = ConsentSet::default();
    consents.grant("claude-session");
    assert!(consents.granted("claude-session"));
    assert!(!consents.granted("claude-key"));
    assert!(!consents.granted("claude-session-2"));
    assert!(!consents.is_empty());
}

#[test]
fn a_consent_can_be_taken_back() {
    let mut consents = ConsentSet::default();
    consents.grant("a");
    consents.revoke("a");
    assert!(!consents.granted("a"));
    assert!(consents.is_empty());
    // Taking back what was never given changes nothing.
    consents.revoke("never-given");
    assert!(consents.is_empty());
}

#[test]
fn granting_twice_is_the_same_as_once() {
    let mut consents = ConsentSet::default();
    consents.grant("a");
    consents.grant("a");
    consents.revoke("a");
    assert!(!consents.granted("a"));
}

#[test]
fn the_consents_can_be_listed_in_a_stable_order() {
    let mut consents = ConsentSet::default();
    consents.grant("b");
    consents.grant("a");
    assert_eq!(consents.routes(), vec!["a", "b"]);
}

#[test]
fn a_list_given_at_start_is_taken_as_consents() {
    let consents = ConsentSet::from_routes(["x", "y", "x"]);
    assert!(consents.granted("x") && consents.granted("y"));
    assert_eq!(consents.routes(), vec!["x", "y"]);
}
