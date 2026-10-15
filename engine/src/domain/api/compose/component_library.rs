//! In-memory component / profile library for [`compose_derivation`](super::compose_derivation).
//!
//! Callers (typically the HTTP server) build a [`ComponentLibrary`] however they like — filesystem
//! scan, embedded JSON, tests — then pass it into compose. The engine never loads config from disk.

use std::collections::BTreeMap;

use serde_json::Value;

use super::ComposeError;
use crate::domain::api::openapi_gen::{GameConfigLayer, GameConfigProfile};

/// In-memory component / profile library keyed by component id and profile id.
#[derive(Clone, Debug, Default)]
pub struct ComponentLibrary {
    pub(crate) components: BTreeMap<String, GameConfigLayer>,
    pub(crate) profiles: BTreeMap<String, GameConfigProfile>,
}

impl ComponentLibrary {
    /// Profiles in arbitrary map order.
    pub fn profiles(&self) -> impl Iterator<Item = &GameConfigProfile> {
        self.profiles.values()
    }

    /// Look up one profile by id.
    pub fn profile(&self, id: &str) -> Option<&GameConfigProfile> {
        self.profiles.get(id)
    }

    /// Register a component document (id without `.json`, e.g. `1942/base`).
    ///
    /// Accepts a typed [`GameConfigLayer`] or a JSON [`Value`] (deserialized as a layer).
    pub fn insert_component(&mut self, id: impl Into<String>, document: impl IntoComponentLayer) -> Result<(), ComposeError> {
        let id = id.into();
        validate_component_id(&id)?;
        let layer = document.into_component_layer()?;
        if self.components.insert(id.clone(), layer).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate component id `{id}`")));
        }
        Ok(())
    }

    /// Register a profile menu.
    pub fn insert_profile(&mut self, profile: GameConfigProfile) -> Result<(), ComposeError> {
        let id = profile.id.clone();
        if id.is_empty() {
            return Err(ComposeError::Invalid("profile id must not be empty".into()));
        }
        if self.profiles.insert(id.clone(), profile).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate profile id `{id}`")));
        }
        Ok(())
    }
}

/// Accept typed layers or JSON values when registering components.
pub trait IntoComponentLayer {
    fn into_component_layer(self) -> Result<GameConfigLayer, ComposeError>;
}

impl IntoComponentLayer for GameConfigLayer {
    fn into_component_layer(self) -> Result<GameConfigLayer, ComposeError> {
        Ok(self)
    }
}

impl IntoComponentLayer for Value {
    fn into_component_layer(self) -> Result<GameConfigLayer, ComposeError> {
        Ok(serde_json::from_value(self)?)
    }
}

pub(crate) fn validate_component_id(id: &str) -> Result<(), ComposeError> {
    if id.is_empty() {
        return Err(ComposeError::Invalid("component id must not be empty".into()));
    }
    if id.contains("..") || id.starts_with('/') || id.contains('\\') || id.ends_with(".json") {
        return Err(ComposeError::Invalid(format!("invalid component id `{id}`")));
    }
    if id.split('/').any(|part| part.is_empty()) {
        return Err(ComposeError::Invalid(format!("invalid component id `{id}`")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_component_id_escape() {
        assert!(validate_component_id("../secret").is_err());
        assert!(validate_component_id("1942/base.json").is_err());
        assert!(validate_component_id("1942/base").is_ok());
    }

    #[test]
    fn rejects_duplicate_component_id() {
        let mut library = ComponentLibrary::default();
        library.insert_component("a/b", GameConfigLayer::default()).expect("first");
        let err = library.insert_component("a/b", GameConfigLayer::default()).expect_err("dup");
        assert!(err.to_string().contains("duplicate component id"), "{err}");
    }
}
