use monitor_core::detect::{Evidence, EvidenceKind, Presence};
use monitor_core::plan::{
    plan, plan_ai, AiInput, AiPlan, Choice, Consents, Context, Health, Note, Reason, State,
};
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// A fully documented, ready-to-use route; `extra` overrides keys.
fn route(id: &str, effort: &str, extra: Value) -> RouteSpec {
    let mut value = json!({
        "id": id, "effort": effort, "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 1, "endpoints": ["GET /x"],
        "reads": [{"endpoint": "GET /x", "recipe": {"id": "r", "fields": [
            {"name": "n", "json": "/n", "transform": "number"}]}}],
        "source_level": "L2", "terms_risk": "none", "official": true,
        "provenance": "measured", "confidence": "high", "status": "first_round"
    });
    for (key, item) in extra.as_object().unwrap() {
        if item.is_null() {
            value.as_object_mut().unwrap().remove(key);
        } else {
            value[key] = item.clone();
        }
    }
    route_from_json(&value).unwrap()
}

/// A route with only the keys the catalog always has: every ranking fact is missing.
fn bare(id: &str, effort: &str) -> RouteSpec {
    route_from_json(&json!({
        "id": id, "effort": effort, "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 1, "endpoints": ["GET /x"],
        "reads": [{"endpoint": "GET /x", "recipe": {"id": "r", "fields": [
            {"name": "n", "json": "/n", "transform": "number"}]}}]
    }))
    .unwrap()
}

fn seen(kinds: &[EvidenceKind]) -> Presence {
    Presence {
        evidence: kinds
            .iter()
            .map(|kind| Evidence {
                kind: *kind,
                label: "x".into(),
            })
            .collect(),
    }
}

fn running() -> Presence {
    seen(&[EvidenceKind::Process])
}

struct Granted(HashSet<String>);

impl Consents for Granted {
    fn granted(&self, route_id: &str) -> bool {
        self.0.contains(route_id)
    }
}

struct Down(HashSet<String>);

impl Health for Down {
    fn usable(&self, route_id: &str) -> bool {
        !self.0.contains(route_id)
    }
}

#[derive(Default)]
struct World {
    consents: HashSet<String>,
    down: HashSet<String>,
    choices: HashMap<String, Choice>,
}

impl World {
    fn plan(&self, routes: &[RouteSpec], presence: &Presence) -> AiPlan {
        let consents = Granted(self.consents.clone());
        let health = Down(self.down.clone());
        let context = Context {
            consents: &consents,
            health: &health,
            choices: &self.choices,
        };
        plan_ai(
            &AiInput {
                id: "demo",
                routes,
                presence,
            },
            &context,
        )
    }
}

fn names(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

fn note(route: &str, reason: Reason) -> Note {
    Note {
        route: route.into(),
        reason,
    }
}

#[test]
fn the_route_with_the_least_effort_is_chosen_and_the_others_follow_in_order() {
    let routes = [
        route("c", "C", json!({})),
        route("a", "A", json!({})),
        route("b", "B", json!({})),
    ];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.state, State::Chosen);
    assert_eq!(result.chosen.as_deref(), Some("a"));
    assert_eq!(names(&result.fallbacks), vec!["b", "c"]);
}

#[test]
fn ties_are_broken_by_risk_then_official_then_provenance_then_confidence_then_name() {
    let routes = [
        route("x_terms", "A", json!({"terms_risk": "low"})),
        route("x_off", "A", json!({"official": false})),
        route("x_prov", "A", json!({"provenance": "estimated"})),
        route("x_conf", "A", json!({"confidence": "medium"})),
        route("best", "A", json!({})),
    ];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.chosen.as_deref(), Some("best"));
    assert_eq!(
        names(&result.fallbacks),
        vec!["x_conf", "x_prov", "x_off", "x_terms"]
    );
    let same = [route("b", "A", json!({})), route("a", "A", json!({}))];
    assert_eq!(
        World::default().plan(&same, &running()).chosen.as_deref(),
        Some("a")
    );
}

#[test]
fn an_undocumented_route_never_beats_a_documented_one() {
    let routes = [bare("aaa", "A"), route("zzz", "A", json!({}))];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.chosen.as_deref(), Some("zzz"));
}

fn session_route() -> RouteSpec {
    route(
        "x-session",
        "B",
        json!({"auth": "session", "consent_required": true, "source_level": "L3",
               "terms_risk": "high"}),
    )
}

#[test]
fn a_route_that_needs_consent_waits_for_it() {
    let routes = [
        session_route(),
        route("x-key", "C", json!({"auth": "api_key"})),
    ];
    let with_key = seen(&[EvidenceKind::Process, EvidenceKind::EnvName]);
    let mut world = World::default();
    let before = world.plan(&routes, &with_key);
    assert_eq!(before.chosen.as_deref(), Some("x-key"));
    assert!(before
        .notes
        .contains(&note("x-session", Reason::NeedsConsent)));
    world.consents.insert("x-session".into());
    let after = world.plan(&routes, &with_key);
    assert_eq!(after.chosen.as_deref(), Some("x-session"));
    assert_eq!(names(&after.fallbacks), vec!["x-key"]);
}

#[test]
fn a_session_route_is_never_used_without_consent_even_if_nothing_else_exists() {
    let routes = [session_route()];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.state, State::NeedsConsent);
    assert_eq!(result.chosen, None);
}

#[test]
fn level_three_needs_consent_even_if_the_flag_was_forgotten() {
    let routes = [route("x", "A", json!({"source_level": "L3"}))];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.state, State::NeedsConsent);
}

#[test]
fn a_key_route_needs_the_name_of_its_variable_to_be_present() {
    let routes = [route("x-key", "C", json!({"auth": "api_key"}))];
    let without = World::default().plan(&routes, &running());
    assert_eq!(without.state, State::NeedsKey);
    assert_eq!(without.chosen, None);
    let with = seen(&[EvidenceKind::Process, EvidenceKind::EnvName]);
    assert_eq!(World::default().plan(&routes, &with).state, State::Chosen);
}

#[test]
fn an_unhealthy_route_gives_way_to_the_next_one_and_says_why() {
    let routes = [route("a", "A", json!({})), route("c", "C", json!({}))];
    let mut world = World::default();
    world.down.insert("a".into());
    let result = world.plan(&routes, &running());
    assert_eq!(result.chosen.as_deref(), Some("c"));
    assert!(result.notes.contains(&note("a", Reason::Unhealthy)));
    let alone = world.plan(&routes[..1], &running());
    assert_eq!(alone.state, State::NoRoute);
    assert_eq!(alone.chosen, None);
}

#[test]
fn excluded_routes_and_routes_without_reads_are_never_chosen() {
    let routes = [
        route("ex", "A", json!({"status": "excluded"})),
        route("nr", "A", json!({"reads": null})),
        route("ok", "E", json!({})),
    ];
    let result = World::default().plan(&routes, &running());
    assert_eq!(result.chosen.as_deref(), Some("ok"));
    assert!(result.notes.contains(&note("ex", Reason::Excluded)));
    assert!(result.notes.contains(&note("nr", Reason::NoReads)));
}

#[test]
fn an_ai_that_is_not_on_this_machine_is_left_alone() {
    let routes = [route("a", "A", json!({}))];
    let result = World::default().plan(&routes, &Presence::default());
    assert_eq!(result.state, State::NotPresent);
    assert_eq!(result.chosen, None);
}

#[test]
fn the_user_can_switch_an_ai_off() {
    let routes = [route("a", "A", json!({}))];
    let mut world = World::default();
    world.choices.insert("demo".into(), Choice::Disable);
    let result = world.plan(&routes, &running());
    assert_eq!(result.state, State::Disabled);
    assert_eq!(result.chosen, None);
}

#[test]
fn a_route_pinned_by_the_user_wins_over_a_better_one() {
    let routes = [route("a", "A", json!({})), route("c", "C", json!({}))];
    let mut world = World::default();
    world.choices.insert("demo".into(), Choice::Pin("c".into()));
    let result = world.plan(&routes, &running());
    assert_eq!(result.chosen.as_deref(), Some("c"));
    assert!(result.fallbacks.is_empty());
    assert!(result.notes.contains(&note("c", Reason::PinnedByUser)));
}

#[test]
fn a_pinned_route_that_cannot_run_is_not_silently_replaced() {
    let routes = [
        route("a", "A", json!({})),
        route("c", "C", json!({"auth": "api_key"})),
    ];
    let mut world = World::default();
    world.choices.insert("demo".into(), Choice::Pin("c".into()));
    let result = world.plan(&routes, &running());
    assert_eq!(result.state, State::NeedsKey);
    assert_eq!(result.chosen, None);
    assert!(result.fallbacks.is_empty());
}

#[test]
fn an_unknown_pin_reports_no_route_instead_of_selecting_an_alternative() {
    let routes = [route("a", "A", json!({}))];
    let mut world = World::default();
    world
        .choices
        .insert("demo".into(), Choice::Pin("zz".into()));
    let result = world.plan(&routes, &running());
    assert_eq!(result.state, State::NoRoute);
    assert_eq!(result.chosen, None);
    assert!(result.fallbacks.is_empty());
    assert!(result.notes.contains(&note("zz", Reason::UnknownPin)));
}

#[test]
fn blocked_pins_keep_their_reason_without_falling_back() {
    for (extra, reason, state) in [
        (
            json!({"effort": "C", "auth": "api_key"}),
            Reason::NeedsKey,
            State::NeedsKey,
        ),
        (
            json!({"effort": "B", "auth": "session", "consent_required": true,
                "source_level": "L3", "terms_risk": "high"}),
            Reason::NeedsConsent,
            State::NeedsConsent,
        ),
        (
            json!({"status": "excluded"}),
            Reason::Excluded,
            State::NoRoute,
        ),
        (json!({"reads": null}), Reason::NoReads, State::NoRoute),
    ] {
        let routes = [
            route("automatic", "A", json!({})),
            route("pinned", "A", extra),
        ];
        let mut world = World::default();
        world
            .choices
            .insert("demo".into(), Choice::Pin("pinned".into()));
        let result = world.plan(&routes, &running());
        assert_eq!(result.state, state);
        assert_eq!(result.chosen, None);
        assert!(result.fallbacks.is_empty());
        assert!(result.notes.contains(&note("pinned", reason)));
    }
}

#[test]
fn an_unhealthy_pin_does_not_select_a_healthy_alternative() {
    let routes = [route("a", "A", json!({})), route("pinned", "A", json!({}))];
    let mut world = World::default();
    world.down.insert("pinned".into());
    world
        .choices
        .insert("demo".into(), Choice::Pin("pinned".into()));
    let result = world.plan(&routes, &running());
    assert_eq!(result.state, State::NoRoute);
    assert_eq!(result.chosen, None);
    assert!(result.fallbacks.is_empty());
    assert!(result.notes.contains(&note("pinned", Reason::Unhealthy)));
}

#[test]
fn removing_a_pin_restores_automatic_selection_and_ordered_fallbacks() {
    let routes = [route("a", "A", json!({})), route("b", "B", json!({}))];
    let mut world = World::default();
    world.choices.insert("demo".into(), Choice::Pin("b".into()));
    let pinned = world.plan(&routes, &running());
    assert_eq!(pinned.chosen.as_deref(), Some("b"));
    assert!(pinned.fallbacks.is_empty());
    world.choices.remove("demo");
    let automatic = world.plan(&routes, &running());
    assert_eq!(automatic.chosen.as_deref(), Some("a"));
    assert_eq!(names(&automatic.fallbacks), vec!["b"]);
}

#[test]
fn the_order_of_the_input_never_changes_the_plan() {
    let routes = vec![
        route("c", "C", json!({})),
        route("b", "B", json!({"terms_risk": "low"})),
        route("a", "A", json!({"official": false})),
        route("d", "B", json!({})),
    ];
    let mut reversed = routes.clone();
    reversed.reverse();
    let world = World::default();
    assert_eq!(
        world.plan(&routes, &running()),
        world.plan(&reversed, &running())
    );
}

#[test]
fn several_ais_are_planned_in_the_order_given() {
    let first = [route("a", "A", json!({}))];
    let second = [route("b", "B", json!({}))];
    let presence = running();
    let inputs = [
        AiInput {
            id: "one",
            routes: &first,
            presence: &presence,
        },
        AiInput {
            id: "two",
            routes: &second,
            presence: &presence,
        },
    ];
    let consents = Granted(HashSet::new());
    let health = Down(HashSet::new());
    let choices = HashMap::new();
    let context = Context {
        consents: &consents,
        health: &health,
        choices: &choices,
    };
    let plans = plan(&inputs, &context);
    let ais: Vec<&str> = plans.iter().map(|p| p.ai.as_str()).collect();
    assert_eq!(ais, vec!["one", "two"]);
    assert_eq!(plans[1].chosen.as_deref(), Some("b"));
}
