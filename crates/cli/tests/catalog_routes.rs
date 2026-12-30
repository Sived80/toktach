//! The real catalog, read by the same parser the engine uses: the Rust code is the one source of
//! truth for what a route and a recipe may contain.

use monitor_core::recipe::Transform;
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn catalog_files() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            name.ends_with(".json") && !name.starts_with('_')
        })
        .collect();
    files.sort();
    files
}

fn all_routes() -> Vec<(String, RouteSpec)> {
    let mut routes = Vec::new();
    for file in catalog_files() {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let entry: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        for route in entry["routes"].as_array().unwrap() {
            let spec = route_from_json(route).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            routes.push((name.clone(), spec));
        }
    }
    routes
}

#[test]
fn every_route_of_the_catalog_is_readable_by_the_engine() {
    let routes = all_routes();
    assert!(routes.len() >= 13, "only {} routes found", routes.len());
}

#[test]
fn the_local_server_route_declares_how_to_read_its_version() {
    let routes = all_routes();
    let (_, route) = routes
        .iter()
        .find(|(_, route)| route.id == "ollama-local")
        .expect("the local route is in the catalog");
    assert!(route.automatic());
    assert_eq!(route.port, Some(11434));
    let read = route
        .reads
        .iter()
        .find(|read| read.path == "/api/version")
        .expect("the version is read");
    assert!(read
        .recipe
        .fields
        .iter()
        .any(|field| field.name == "version"));
}

#[test]
fn the_local_server_route_also_reads_its_lists_of_models() {
    let routes = all_routes();
    let (_, route) = routes
        .iter()
        .find(|(_, route)| route.id == "ollama-local")
        .expect("the local route is in the catalog");
    let transforms = |path: &str| -> Vec<(String, Transform)> {
        route
            .reads
            .iter()
            .find(|read| read.path == path)
            .unwrap_or_else(|| panic!("{path} is read"))
            .recipe
            .fields
            .iter()
            .map(|field| (field.name.clone(), field.transform))
            .collect()
    };
    assert_eq!(
        transforms("/api/tags"),
        vec![
            ("installed".to_string(), Transform::Count),
            ("installed_bytes".to_string(), Transform::Sum)
        ]
    );
    assert_eq!(
        transforms("/api/ps"),
        vec![
            ("loaded".to_string(), Transform::Count),
            ("loaded_bytes".to_string(), Transform::Sum),
            ("model_names".to_string(), Transform::Texts),
            ("model_bytes".to_string(), Transform::Numbers),
            ("model_gpu_bytes".to_string(), Transform::Numbers),
            ("model_unloads_at".to_string(), Transform::Instants)
        ]
    );
}

#[test]
fn only_automatic_routes_declare_reads_for_now() {
    // Reads of a route that needs a key or a consent are not run without the user's help.
    for (file, route) in all_routes() {
        assert!(
            !route.has_reads() || route.automatic(),
            "{file}: {} declares reads but is not automatic",
            route.id
        );
    }
}
