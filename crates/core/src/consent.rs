//! The consents the user has given, one per route. This is the port the planner asks; keeping
//! them on disk comes with the interface, so that the user sees what is being agreed to.

use crate::plan::Consents;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsentSet {
    routes: BTreeSet<String>,
}

impl ConsentSet {
    pub fn from_routes<I, S>(routes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            routes: routes.into_iter().map(Into::into).collect(),
        }
    }

    pub fn grant(&mut self, route_id: &str) {
        self.routes.insert(route_id.to_string());
    }

    pub fn revoke(&mut self, route_id: &str) {
        self.routes.remove(route_id);
    }

    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    /// The routes agreed to, in alphabetical order.
    pub fn routes(&self) -> Vec<&str> {
        self.routes.iter().map(String::as_str).collect()
    }
}

impl Consents for ConsentSet {
    fn granted(&self, route_id: &str) -> bool {
        self.routes.contains(route_id)
    }
}
