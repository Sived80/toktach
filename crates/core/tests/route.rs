use monitor_core::recipe::{RecipeError, Source, Transform};
use monitor_core::route::{
    route_from_json, Auth, Confidence, Effort, Level, Provenance, RouteError, Status, TermsRisk,
};
use serde_json::{json, Value};

fn local_route() -> Value {
    json!({
        "id": "demo-local",
        "effort": "A",
        "auth": "none",
        "consent_required": false,
        "hosts": ["127.0.0.1"],
        "port": 11434,
        "endpoints": ["GET /api/version", "GET /api/tags"],
        "reads": [{
            "endpoint": "GET /api/version",
            "recipe": {"id": "demo-version", "fields": [
                {"name": "version", "json": "/version", "transform": "text"}
            ]}
        }]
    })
}

#[test]
fn a_route_is_read_with_its_hosts_port_and_reads() {
    let route = route_from_json(&local_route()).unwrap();
    assert_eq!(route.id, "demo-local");
    assert_eq!(route.hosts, vec!["127.0.0.1"]);
    assert_eq!(route.port, Some(11434));
    assert_eq!(route.reads.len(), 1);
    assert_eq!(route.reads[0].path, "/api/version");
    assert_eq!(route.reads[0].recipe.id, "demo-version");
    assert_eq!(
        route.reads[0].recipe.fields[0].source,
        Source::Json("/version".into())
    );
    assert_eq!(route.reads[0].recipe.fields[0].transform, Transform::Text);
}

#[test]
fn reads_and_port_are_optional() {
    let mut value = local_route();
    value.as_object_mut().unwrap().remove("reads");
    value.as_object_mut().unwrap().remove("port");
    let route = route_from_json(&value).unwrap();
    assert!(route.reads.is_empty());
    assert_eq!(route.port, None);
}

#[test]
fn unknown_extra_keys_are_tolerated() {
    let mut value = local_route();
    value["notes"] = json!("anything");
    value["brand_new_key"] = json!(1);
    assert!(route_from_json(&value).is_ok());
}

#[test]
fn only_a_get_of_a_listed_path_can_be_read() {
    let mut post = local_route();
    post["endpoints"] = json!(["POST /api/version"]);
    post["reads"][0]["endpoint"] = json!("POST /api/version");
    assert_eq!(
        route_from_json(&post).err(),
        Some(RouteError::BadEndpoint("POST /api/version".into()))
    );
    let mut unlisted = local_route();
    unlisted["reads"][0]["endpoint"] = json!("GET /api/other");
    assert_eq!(
        route_from_json(&unlisted).err(),
        Some(RouteError::EndpointNotListed("GET /api/other".into()))
    );
}

#[test]
fn a_path_must_be_only_a_path() {
    for bad in [
        "GET api/version",
        "GET /a?x=1",
        "GET /a#b",
        "GET http://x/y",
        "GET /a b",
        "GET ",
        "GET",
    ] {
        let mut value = local_route();
        value["endpoints"] = json!([bad]);
        value["reads"][0]["endpoint"] = json!(bad);
        assert_eq!(
            route_from_json(&value).err(),
            Some(RouteError::BadEndpoint(bad.into())),
            "{bad}"
        );
    }
}

#[test]
fn a_bad_recipe_is_reported_with_its_reason() {
    let mut value = local_route();
    value["reads"][0]["recipe"]["fields"][0]["transform"] = json!("magic");
    assert_eq!(
        route_from_json(&value).err(),
        Some(RouteError::Recipe(RecipeError::UnknownTransform(
            "magic".into()
        )))
    );
}

#[test]
fn the_port_must_be_a_real_port() {
    for bad in [json!(0), json!(65536), json!("11434"), json!(-1)] {
        let mut value = local_route();
        value["port"] = bad;
        assert_eq!(
            route_from_json(&value).err(),
            Some(RouteError::BadValue("port".into()))
        );
    }
}

#[test]
fn required_keys_and_shapes_are_checked() {
    for key in [
        "id",
        "hosts",
        "endpoints",
        "effort",
        "auth",
        "consent_required",
    ] {
        let mut value = local_route();
        value.as_object_mut().unwrap().remove(key);
        assert_eq!(
            route_from_json(&value).err(),
            Some(RouteError::MissingKey(key.into())),
            "{key}"
        );
    }
    let mut hosts = local_route();
    hosts["hosts"] = json!("127.0.0.1");
    assert_eq!(
        route_from_json(&hosts).err(),
        Some(RouteError::BadValue("hosts".into()))
    );
    assert_eq!(
        route_from_json(&json!(5)).err(),
        Some(RouteError::NotAnObject)
    );
}

#[test]
fn only_a_local_route_without_key_or_consent_is_automatic() {
    assert!(route_from_json(&local_route()).unwrap().automatic());

    let mut consent = local_route();
    consent["consent_required"] = json!(true);
    assert!(!route_from_json(&consent).unwrap().automatic());

    let mut key = local_route();
    key["auth"] = json!("api_key");
    assert!(!route_from_json(&key).unwrap().automatic());

    let mut effort = local_route();
    effort["effort"] = json!("C");
    assert!(!route_from_json(&effort).unwrap().automatic());

    let mut remote = local_route();
    remote["hosts"] = json!(["api.example.com"]);
    assert!(!route_from_json(&remote).unwrap().automatic());

    let mut no_host = local_route();
    no_host["hosts"] = json!([]);
    assert!(!route_from_json(&no_host).unwrap().automatic());
}

// ---------------------------------------------------------------- facts used to rank routes

fn full_route() -> Value {
    let mut value = local_route();
    value["source_level"] = json!("L2");
    value["terms_risk"] = json!("low");
    value["official"] = json!(true);
    value["provenance"] = json!("measured");
    value["confidence"] = json!("high");
    value["status"] = json!("first_round");
    value
}

#[test]
fn the_facts_for_ranking_are_read_as_typed_values() {
    let route = route_from_json(&full_route()).unwrap();
    assert_eq!(route.effort, Effort::A);
    assert_eq!(route.auth, Auth::Nothing);
    assert!(!route.consent_required);
    assert_eq!(route.level, Level::L2);
    assert_eq!(route.terms_risk, TermsRisk::Low);
    assert!(route.official);
    assert_eq!(route.provenance, Provenance::Measured);
    assert_eq!(route.confidence, Confidence::High);
    assert_eq!(route.status, Status::FirstRound);
}

#[test]
fn what_is_missing_ranks_worst_so_an_undocumented_route_never_wins() {
    let route = route_from_json(&local_route()).unwrap();
    assert_eq!(route.level, Level::L3);
    assert_eq!(route.terms_risk, TermsRisk::Unknown);
    assert!(!route.official);
    assert_eq!(route.provenance, Provenance::Absent);
    assert_eq!(route.confidence, Confidence::Unverified);
    assert_eq!(route.status, Status::Later);
}

#[test]
fn a_value_that_is_present_but_unknown_is_an_error_not_a_guess() {
    for (key, bad) in [
        ("effort", "Z"),
        ("auth", "magic"),
        ("source_level", "L9"),
        ("terms_risk", "scary"),
        ("provenance", "guessed"),
        ("confidence", "certain"),
        ("status", "someday"),
    ] {
        let mut value = full_route();
        value[key] = json!(bad);
        assert_eq!(
            route_from_json(&value).err(),
            Some(RouteError::BadValue(key.into())),
            "{key}"
        );
    }
    let mut official = full_route();
    official["official"] = json!("yes");
    assert_eq!(
        route_from_json(&official).err(),
        Some(RouteError::BadValue("official".into()))
    );
}

#[test]
fn the_best_value_of_every_scale_comes_first() {
    assert!(Effort::A < Effort::B && Effort::B < Effort::C && Effort::C < Effort::D);
    assert!(Effort::D < Effort::E);
    assert!(TermsRisk::NoRisk < TermsRisk::Low && TermsRisk::Low < TermsRisk::Medium);
    assert!(TermsRisk::Medium < TermsRisk::High && TermsRisk::High < TermsRisk::Unknown);
    assert!(Provenance::Measured < Provenance::Estimated);
    assert!(Provenance::Estimated < Provenance::Absent);
    assert!(Confidence::High < Confidence::Medium && Confidence::Medium < Confidence::Low);
    assert!(Confidence::Low < Confidence::Unverified);
}

#[test]
fn every_value_the_catalog_validator_allows_is_understood() {
    let cases = [
        ("effort", vec!["A", "B", "C", "D", "E"]),
        (
            "auth",
            vec!["none", "api_key", "admin_key", "session", "oauth"],
        ),
        ("source_level", vec!["L1", "L2", "L3"]),
        (
            "terms_risk",
            vec!["none", "low", "medium", "high", "unknown"],
        ),
        ("provenance", vec!["measured", "estimated", "absent"]),
        ("confidence", vec!["high", "medium", "low", "unverified"]),
        ("status", vec!["first_round", "later", "excluded"]),
    ];
    for (key, values) in cases {
        for value in values {
            let mut route = full_route();
            route[key] = json!(value);
            assert!(route_from_json(&route).is_ok(), "{key}={value}");
        }
    }
}

#[test]
fn a_refused_endpoint_is_never_repeated_in_diagnostics() {
    for endpoint in ["GET /x?key=SENTINEL-7f3a", "GET /SENTINEL-7f3a"] {
        let error = route_from_json(&json!({
            "id": "a", "effort": "A", "auth": "none", "consent_required": false,
            "hosts": ["127.0.0.1"], "endpoints": [],
            "reads": [{"endpoint": endpoint, "recipe": {"id": "r", "fields": []}}]
        }))
        .unwrap_err();
        let text = format!("{error:?}");
        assert!(!text.contains("SENTINEL-7f3a"), "{text}");
        assert!(text.contains("Endpoint"), "{text}");
    }
}

#[test]
fn a_route_has_a_limited_number_of_reads() {
    let with_reads = |count: usize| {
        let read = json!({"endpoint": "GET /x", "recipe": {"id": "r", "fields": []}});
        route_from_json(&json!({
            "id": "a", "effort": "A", "auth": "none", "consent_required": false,
            "hosts": ["127.0.0.1"], "endpoints": ["GET /x"], "reads": vec![read; count]
        }))
    };
    assert_eq!(with_reads(16).unwrap().reads.len(), 16);
    assert_eq!(
        with_reads(17).err(),
        Some(RouteError::BadValue("reads".into()))
    );
}
