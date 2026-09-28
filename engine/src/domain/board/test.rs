use super::CanalSpec;
use crate::domain::catalog::TerritoryId;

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
