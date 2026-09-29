//! Load `components/` and `profiles/` into a [`ComponentLibrary`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::ComposeError;
use crate::domain::api::openapi_gen::GameConfigProfile;

/// In-memory component / profile library loaded from a config directory.
#[derive(Clone, Debug, Default)]
pub struct ComponentLibrary {
    pub(crate) config_dir: PathBuf,
    pub(crate) components: BTreeMap<String, Value>,
    pub(crate) profiles: BTreeMap<String, GameConfigProfile>,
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

/// Load `components/` and `profiles/` under `config_dir`.
pub fn load_library(config_dir: &Path) -> Result<ComponentLibrary, ComposeError> {
    let components_dir = config_dir.join("components");

    let mut components = BTreeMap::new();
    if components_dir.is_dir() {
        load_components_dir(&components_dir, &components_dir, &mut components)?;
    }

    let profiles = load_profiles(&config_dir.join("profiles"))?;

    Ok(ComponentLibrary {
        config_dir: config_dir.to_path_buf(),
        components,
        profiles,
    })
}

fn load_profiles(profiles_dir: &Path) -> Result<BTreeMap<String, GameConfigProfile>, ComposeError> {
    let mut profiles = BTreeMap::new();
    if !profiles_dir.is_dir() {
        return Ok(profiles);
    }
    for entry in fs::read_dir(profiles_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        let profile: GameConfigProfile = serde_json::from_str(&text)?;
        if profiles.insert(profile.id.clone(), profile).is_some() {
            return Err(ComposeError::Invalid(format!("duplicate profile id in {}", path.display())));
        }
    }
    Ok(profiles)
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
