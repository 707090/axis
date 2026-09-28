//! Compose a [`GameConfigDerivation`] into a [`LoadedRuleset`] plus behavioral flags.
//!
//! Library layout under a config dir:
//! - `components/**/*.json` — partial game-config documents (optional `catalogs` / `ruleset`)
//! - `profiles/*.json` — named menus that expand into derivations
//! - `strings/*.json` — catalog string packs selected by derivation `strings` id

mod profile;

pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::domain::api::loaded::{LoadedRuleset, RulesetLoadError};
use crate::domain::api::openapi_gen::{DiceMode, GameConfigDerivation, GameConfigLayer, GameConfigProfile};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::catalog::CatalogStrings;
use crate::domain::ruleset::ValidateError;

/// Result of composing a [`GameConfigDerivation`].
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub loaded: LoadedRuleset,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

/// In-memory component / profile / strings library loaded from a config directory.
#[derive(Clone, Debug)]
pub struct ComponentLibrary {
    pub(crate) config_dir: PathBuf,
    pub(crate) components: BTreeMap<String, Value>,
    pub(crate) profiles: BTreeMap<String, GameConfigProfile>,
    pub(crate) strings: BTreeMap<String, CatalogStrings>,
}

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Load(RulesetLoadError),
    Validate(Vec<ValidateError>),
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComposeError::Io(err) => write!(f, "failed to read game config: {err}"),
            ComposeError::Json(err) => write!(f, "failed to parse game config JSON: {err}"),
            ComposeError::Invalid(msg) => write!(f, "{msg}"),
            ComposeError::Load(err) => write!(f, "{err}"),
            ComposeError::Validate(errors) => {
                write!(f, "composed game config failed validation ({} errors)", errors.len())?;
                for err in errors {
                    write!(f, "\n  - {err}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ComposeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ComposeError::Io(err) => Some(err),
            ComposeError::Json(err) => Some(err),
            ComposeError::Load(err) => Some(err),
            ComposeError::Invalid(_) | ComposeError::Validate(_) => None,
        }
    }
}

impl From<std::io::Error> for ComposeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for ComposeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<RulesetLoadError> for ComposeError {
    fn from(err: RulesetLoadError) -> Self {
        Self::Load(err)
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

/// Walk derivation layers left to right, then parse/validate via [`LoadedRuleset`].
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let (doc, dice_mode, sbr_escorts_interceptors) = merge_derivation_document(library, derivation)?;
    let strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{}`", derivation.strings)))?;
    let json = serde_json::to_vec(&doc)?;
    let loaded = LoadedRuleset::from_json_slice_with_strings_and_choices(&json, strings, &BTreeMap::new())?;
    Ok(ComposedConfig {
        loaded,
        dice_mode,
        sbr_escorts_interceptors,
    })
}

pub(crate) fn merge_derivation_document(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<(Value, DiceMode, bool), ComposeError> {
    let mut doc = Value::Object(serde_json::Map::new());
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;

    for layer in &derivation.layers {
        match layer {
            GameConfigLayer::GameConfigLayerComponent(step) => {
                validate_component_id(&step.component)?;
                let component =
                    library.components.get(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", step.component)))?;
                merge_component_json(&mut doc, component).map_err(ComposeError::Validate)?;
            }
            GameConfigLayer::GameConfigLayerOptionalRules(step) => {
                if let Some(mode) = step.optional_rules.dice_mode.clone() {
                    dice_mode = mode;
                }
                if let Some(flag) = step.optional_rules.sbr_escorts_interceptors {
                    sbr_escorts_interceptors = flag;
                }
            }
        }
    }

    Ok((doc, dice_mode, sbr_escorts_interceptors))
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
    fn compose_merges_component_layers_and_flags() {
        let library = load_library(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")).expect("load library");
        let derivation = GameConfigDerivation {
            strings: "aa_1942.en".into(),
            layers: vec![
                GameConfigLayer::GameConfigLayerComponent(crate::domain::api::openapi_gen::GameConfigLayerComponent { component: "1942/base".into() }),
                GameConfigLayer::GameConfigLayerOptionalRules(crate::domain::api::openapi_gen::GameConfigLayerOptionalRules {
                    optional_rules: crate::domain::api::openapi_gen::GameConfigOptionalRules {
                        dice_mode: Some(DiceMode::LowLuck),
                        sbr_escorts_interceptors: Some(true),
                    },
                }),
            ],
        };
        let (doc, dice_mode, sbr) = merge_derivation_document(&library, &derivation).expect("merge");
        assert_eq!(dice_mode, DiceMode::LowLuck);
        assert!(sbr);
        assert_eq!(doc["ruleset"]["name"], "Axis & Allies 1942 Second Edition");

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::LowLuck);
        assert!(composed.sbr_escorts_interceptors);
    }
}
