//! Compose a [`GameConfigDerivation`] into a full [`GameConfig`] document plus engine view.

mod component_library;
mod profile;

pub use component_library::{ComponentLibrary, load_library};
pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use crate::domain::api::game_config::{EngineGameConfig, GameConfigLoadError};
use crate::domain::api::openapi_gen::{DiceMode, GameConfigDerivation, GameConfigLayer};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::ruleset::ValidateError;

use self::component_library::validate_component_id;

/// Result of composing a [`GameConfigDerivation`].
#[derive(Clone, Debug)]
pub struct ComposedConfig {
    pub game_config: EngineGameConfig,
    /// Locale display names for the composed catalogs (not part of the engine config).
    pub strings: crate::domain::catalog::CatalogStrings,
    /// Full composed GameConfig document (catalogs, ruleset, geometry, optional_rules).
    pub document: Value,
    pub dice_mode: DiceMode,
    pub sbr_escorts_interceptors: bool,
}

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Load(GameConfigLoadError),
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

impl From<GameConfigLoadError> for ComposeError {
    fn from(err: GameConfigLoadError) -> Self {
        Self::Load(err)
    }
}

/// Walk derivation layers left to right, then project an [`EngineGameConfig`] plus strings.
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<ComposedConfig, ComposeError> {
    let (doc, dice_mode, sbr_escorts_interceptors) = compose_derivation_layers(&library.components, &derivation.layers)?;
    let mut strings =
        library.strings.get(&derivation.strings).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{}`", derivation.strings)))?;
    // Components may shrink catalogs relative to a shared strings pack; drop orphan names.
    if let Some(catalogs) = doc.get("catalogs") {
        retain_strings_for_catalogs_json(&mut strings, catalogs);
    }
    let game_config = EngineGameConfig::from_composed_document(&doc)?;
    if let Err(errors) = strings.validate_against(&game_config.catalogs) {
        return Err(ComposeError::Validate(errors));
    }
    Ok(ComposedConfig {
        game_config,
        strings,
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

fn flags_from_optional_rules(doc: &Value) -> (DiceMode, bool) {
    let mut dice_mode = DiceMode::Normal;
    let mut sbr_escorts_interceptors = false;
    if let Some(rules) = doc.get("optional_rules") {
        if let Some(mode) = rules.get("dice_mode").and_then(Value::as_str) {
            match mode {
                "LowLuck" => dice_mode = DiceMode::LowLuck,
                "Normal" => dice_mode = DiceMode::Normal,
                _ => {}
            }
        }
        if let Some(flag) = rules.get("sbr_escorts_interceptors").and_then(Value::as_bool) {
            sbr_escorts_interceptors = flag;
        }
    }
    (dice_mode, sbr_escorts_interceptors)
}

/// Merge ordered derivation layers into a full GameConfig document plus behavioral flags.
pub(crate) fn compose_derivation_layers(components: &BTreeMap<String, Value>, layers: &[GameConfigLayer]) -> Result<(Value, DiceMode, bool), ComposeError> {
    let mut doc = Value::Object(serde_json::Map::new());

    for layer in layers {
        validate_component_id(&layer.component)?;
        let component = components.get(&layer.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", layer.component)))?;
        merge_component_json(&mut doc, component).map_err(ComposeError::Validate)?;
    }

    let (dice_mode, sbr_escorts_interceptors) = flags_from_optional_rules(&doc);
    Ok((doc, dice_mode, sbr_escorts_interceptors))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::api::openapi_gen::GameConfigLayer;
    use crate::domain::ruleset::test::edition_fixture_library;

    #[test]
    fn compose_merges_component_layers_and_flags() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            strings: "edition.en".into(),
            layers: vec![
                GameConfigLayer {
                    component: "edition/base".into(),
                },
                GameConfigLayer {
                    component: "edition/low_luck".into(),
                },
                GameConfigLayer {
                    component: "edition/sbr_escorts_on".into(),
                },
            ],
        };
        let (doc, dice_mode, sbr) = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert_eq!(dice_mode, DiceMode::LowLuck);
        assert!(sbr);
        assert_eq!(doc["ruleset"]["name"], "Edition Fixture");
        assert_eq!(doc["optional_rules"]["dice_mode"], "LowLuck");
        assert_eq!(doc["optional_rules"]["sbr_escorts_interceptors"], true);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::LowLuck);
        assert!(composed.sbr_escorts_interceptors);
    }
}
