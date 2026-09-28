//! Compose a [`GameConfigDerivation`] into a [`EngineGameConfig`] plus behavioral flags.
//!
//! Library layout under a config dir:
//! - `components/**/*.json` — partial game-config documents (optional `catalogs` / `ruleset`)
//! - `profiles/*.json` — named menus that expand into derivations
//! - `strings/*.json` — catalog string packs selected by derivation `strings` id

mod component_library;
mod profile;

pub use component_library::{ComponentLibrary, load_library};
pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use crate::domain::api::loaded::{EngineGameConfig, RulesetLoadError};
use crate::domain::api::openapi_gen::{DiceMode, GameConfigDerivation, GameConfigLayer};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::ruleset::ValidateError;

use self::component_library::validate_component_id;

/// Result of composing a [`GameConfigDerivation`].
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub loaded: EngineGameConfig,
    /// Composed catalogs + ruleset document (no layers, flags, overlays, or optional_rules).
    pub document: Value,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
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

/// Walk derivation layers left to right, then parse/validate via [`EngineGameConfig`].
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let (doc, dice_mode, sbr_escorts_interceptors) = compose_derivation_layers(&library.components, &derivation.layers)?;
    let mut strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{}`", derivation.strings)))?;
    // Components may shrink catalogs relative to a shared strings pack; drop orphan names.
    if let Some(catalogs) = doc.get("catalogs") {
        retain_strings_for_catalogs_json(&mut strings, catalogs);
    }
    let json = serde_json::to_vec(&doc)?;
    let loaded = EngineGameConfig::from_json_slice_with_strings(&json, strings)?;
    Ok(ComposedConfig {
        loaded,
        document: doc,
        dice_mode,
        sbr_escorts_interceptors,
    })
}

fn retain_strings_for_catalogs_json(strings: &mut crate::domain::catalog::CatalogStrings, catalogs: &Value) {
    let Some(catalogs) = catalogs.as_object() else {
        return;
    };
    let retain = |map: &mut BTreeMap<String, _>, key: &str| {
        let Some(obj) = catalogs.get(key).and_then(Value::as_object) else {
            return;
        };
        let keys: std::collections::BTreeSet<_> = obj.keys().cloned().collect();
        map.retain(|k, _| keys.contains(k));
    };
    retain(&mut strings.catalogs.alliances.additional_properties, "alliances");
    retain(&mut strings.catalogs.powers.additional_properties, "powers");
    retain(&mut strings.catalogs.units.additional_properties, "units");
    retain(&mut strings.catalogs.territories.additional_properties, "territories");
    retain(&mut strings.catalogs.structures.additional_properties, "structures");
}

/// Merge ordered derivation layers into a ruleset document plus behavioral flags.
pub(crate) fn compose_derivation_layers(components: &BTreeMap<String, Value>, layers: &[GameConfigLayer]) -> Result<(Value, DiceMode, bool), ComposeError> {
    let mut doc = Value::Object(serde_json::Map::new());
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;

    for layer in layers {
        match layer {
            GameConfigLayer::GameConfigLayerComponent(step) => {
                validate_component_id(&step.component)?;
                let component = components.get(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", step.component)))?;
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
    use std::path::PathBuf;

    use crate::domain::api::openapi_gen::{GameConfigLayerComponent, GameConfigLayerOptionalRules, GameConfigOptionalRules};

    #[test]
    fn compose_merges_component_layers_and_flags() {
        let library = load_library(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")).expect("load library");
        let derivation = GameConfigDerivation {
            strings: "aa_1942.en".into(),
            layers: vec![
                GameConfigLayer::GameConfigLayerComponent(GameConfigLayerComponent { component: "1942/base".into() }),
                GameConfigLayer::GameConfigLayerOptionalRules(GameConfigLayerOptionalRules {
                    optional_rules: GameConfigOptionalRules {
                        dice_mode: Some(DiceMode::LowLuck),
                        sbr_escorts_interceptors: Some(true),
                    },
                }),
            ],
        };
        let (doc, dice_mode, sbr) = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert_eq!(dice_mode, DiceMode::LowLuck);
        assert!(sbr);
        assert_eq!(doc["ruleset"]["name"], "Axis & Allies 1942 Second Edition");

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::LowLuck);
        assert!(composed.sbr_escorts_interceptors);
    }
}
