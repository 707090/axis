//! Load `components/`, `profiles/`, and `strings/` into a [`ComponentLibrary`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::ComposeError;
use super::profile;
use crate::domain::api::openapi_gen::GameConfigProfile;
use crate::domain::catalog::CatalogStrings;

/// In-memory component / profile / strings library loaded from a config directory.
#[derive(Clone, Debug, Default)]
pub struct ComponentLibrary {
    pub(crate) config_dir: PathBuf,
    pub(crate) components: BTreeMap<String, Value>,
    pub(crate) profiles: BTreeMap<String, GameConfigProfile>,
    pub(crate) strings: BTreeMap<String, CatalogStrings>,
}

impl ComponentLibrary {
    /// Profiles loaded from `profiles/*.json`, in arbitrary map order.
    pub fn profiles(&self) -> impl Iterator<Item = &GameConfigProfile> {
        self.profiles.values()
    }

    /// Look up one profile by id.
    pub fn profile(&self, id: &str) -> Option<&GameConfigProfile> {
        self.profiles.get(id)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl ComponentLibrary {
    /// Register a component document for tests (id without `.json`, e.g. `tiny/base`).
    pub fn insert_component(&mut self, id: impl Into<String>, document: Value) -> Result<(), ComposeError> {
        let id = id.into();
        validate_component_id(&id)?;
        if document.get("overlays").is_some() || document.get("optional_rules").is_some() {
            return Err(ComposeError::Invalid(format!("component `{id}` must not contain overlays or optional_rules")));
        }
        if let Some(ruleset) = document.get("ruleset") {
            if ruleset.get("overlays").is_some() || ruleset.get("optional_rules").is_some() {
                return Err(ComposeError::Invalid(format!(
                    "component `{id}` ruleset must not contain overlays or optional_rules"
                )));
            }
        }
        self.components.insert(id, document);
        Ok(())
    }

    /// Register a strings pack for tests (id without `.json`, e.g. `tiny.en`).
    pub fn insert_strings(&mut self, id: impl Into<String>, strings: CatalogStrings) {
        self.strings.insert(id.into(), strings);
    }
}

/// Load `components/`, `profiles/`, and `strings/` under `config_dir`.
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    let components_dir = config_dir.join("components");
    let strings_dir = config_dir.join("strings");

    let mut components = BTreeMap::new();
    if components_dir.is_dir() {
        load_components_dir(&components_dir, &components_dir, &mut components)?;
    }

    let profiles = profile::load_profiles(&config_dir.join("profiles"))?;

    let mut strings = BTreeMap::new();
    if strings_dir.is_dir() {
        for entry in fs::read_dir(&strings_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| ComposeError::Invalid(format!("invalid strings file name: {}", path.display())))?
                .to_string();
            let pack = CatalogStrings::from_json_path(&path).map_err(|err| ComposeError::Invalid(err.to_string()))?;
            if strings.insert(id, pack).is_some() {
                return Err(ComposeError::Invalid(format!("duplicate strings id in {}", path.display())));
            }
        }
    }

    Ok(ComponentLibrary {
        config_dir: config_dir.to_path_buf(),
        components,
        profiles,
        strings,
    })
}

fn load_components_dir(root: &Path, dir: &Path, out: &mut BTreeMap<String, Value>) -> Result<(), ComposeError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            load_components_dir(root, &path, out)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let rel = path.strip_prefix(root).map_err(|_| ComposeError::Invalid(format!("component path escapes root: {}", path.display())))?;
        let id =
            rel.with_extension("").to_str().ok_or_else(|| ComposeError::Invalid(format!("non-utf8 component path: {}", path.display())))?.replace('\\', "/");
        validate_component_id(&id)?;
        let text = fs::read_to_string(&path)?;
        let value: Value = serde_json::from_str(&text)?;
        if out.insert(id.clone(), value).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate component id `{id}`")));
        }
    }
    Ok(())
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
}
