use std::collections::BTreeSet;

use super::{BoardTopology, CanalSpec};
use crate::domain::catalog::{Catalogs, TerritoryId};
use crate::domain::ruleset::ValidateError;

impl CanalSpec {
    pub fn new(
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let name = name.into();
        let id = canal_slug_from_name(&name);
        Self::with_id(id, name, a, b, controllers)
    }
}

/// Derive a canal slug from a display name for test builders (`Panama Canal` → `panama_canal`).
fn canal_slug_from_name(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    while slug.ends_with('_') {
        slug.pop();
    }
    if slug.is_empty() || !slug.as_bytes()[0].is_ascii_lowercase() {
        slug.insert(0, 'c');
    }
    slug
}

impl BoardTopology<'_> {
    pub(crate) fn validate_edges(catalogs: &Catalogs, edges: &[(TerritoryId, TerritoryId)]) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen = BTreeSet::new();
        for &(a, b) in edges {
            if a == b {
                errors.push(ValidateError::SelfAdjacency(a));
                continue;
            }
            if !catalogs.territories.contains_key(&a) {
                errors.push(ValidateError::UnknownTerritory(a));
            }
            if !catalogs.territories.contains_key(&b) {
                errors.push(ValidateError::UnknownTerritory(b));
            }
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            if !seen.insert((a, b)) {
                errors.push(ValidateError::DuplicateConnection { a, b });
            }
        }
        errors
    }
}
