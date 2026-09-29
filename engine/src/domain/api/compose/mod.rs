//! Compose a [`GameConfigDerivation`] into a full [`openapi_gen::GameConfig`] document.
//!
//! Display-name packs (`derivation.strings`) are resolved separately via [`resolve_strings`] /
//! [`project_composed`] — they are not stored on [`LoadedGameConfig`].

mod component_library;
mod profile;

pub use component_library::{ComponentLibrary, load_library};
pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use crate::domain::api::game_config::LoadedGameConfig;
use crate::domain::api::openapi_gen::{self, GameConfigDerivation, GameConfigLayer};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::catalog::CatalogStrings;
use crate::domain::game_options::GameOptions;
use crate::domain::ruleset::ValidateError;

use self::component_library::validate_component_id;

#[derive(Debug)]
pub enum ComposeError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(String),
    Validate(Vec<ValidateError>),
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComposeError::Io(err) => write!(f, "failed to read game config: {err}"),
            ComposeError::Json(err) => write!(f, "failed to parse game config JSON: {err}"),
            ComposeError::Invalid(msg) => write!(f, "{msg}"),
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

/// Walk derivation layers left to right into a typed [`openapi_gen::GameConfig`].
///
/// Display strings are selected separately via [`resolve_strings`]; project
/// [`LoadedGameConfig`] with [`LoadedGameConfig::from_openapi`] and
/// [`GameOptions`] with [`GameOptions::from_optional_rules`].
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<openapi_gen::GameConfig, ComposeError> {
    let doc = compose_derivation_layers(&library.components, &derivation.layers)?;
    Ok(serde_json::from_value(doc)?)
}

/// Look up a strings pack and drop names that are not present in `catalogs`.
pub fn resolve_strings(library: &ComponentLibrary, strings_id: &str, catalogs: &openapi_gen::Catalogs) -> Result<CatalogStrings, ComposeError> {
    let mut strings = library.strings.get(strings_id).cloned().ok_or_else(|| ComposeError::Invalid(format!("unknown strings pack `{strings_id}`")))?;
    retain_strings_for_catalogs(&mut strings, catalogs);
    Ok(strings)
}

/// Project engine view + session options + display strings from a composed GameConfig document.
///
/// Strings are validated against the engine catalogs and returned separately — they are not stored
/// on [`LoadedGameConfig`].
pub fn project_composed(
    library: &ComponentLibrary,
    strings_id: &str,
    file: openapi_gen::GameConfig,
) -> Result<(LoadedGameConfig, GameOptions, CatalogStrings), ComposeError> {
    let options = GameOptions::from_optional_rules(file.optional_rules.as_ref());
    let strings = resolve_strings(library, strings_id, &file.catalogs)?;
    let game_config = LoadedGameConfig::from_openapi(file).map_err(ComposeError::Validate)?;
    if let Err(errors) = strings.validate_against(&game_config.catalogs) {
        return Err(ComposeError::Validate(errors));
    }
    Ok((game_config, options, strings))
}

fn retain_strings_for_catalogs(strings: &mut CatalogStrings, catalogs: &openapi_gen::Catalogs) {
    strings.catalogs.alliances.additional_properties.retain(|k, _| catalogs.alliances.additional_properties.contains_key(k));
    strings.catalogs.powers.additional_properties.retain(|k, _| catalogs.powers.additional_properties.contains_key(k));
    strings.catalogs.units.additional_properties.retain(|k, _| catalogs.units.additional_properties.contains_key(k));
    strings.catalogs.territories.additional_properties.retain(|k, _| catalogs.territories.additional_properties.contains_key(k));
    strings.catalogs.structures.additional_properties.retain(|k, _| catalogs.structures.additional_properties.contains_key(k));
}

/// Merge ordered derivation layers into a full GameConfig JSON document.
pub(crate) fn compose_derivation_layers(components: &BTreeMap<String, Value>, layers: &[GameConfigLayer]) -> Result<Value, ComposeError> {
    let mut doc = Value::Object(serde_json::Map::new());

    for layer in layers {
        validate_component_id(&layer.component)?;
        let component = components.get(&layer.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", layer.component)))?;
        merge_component_json(&mut doc, component).map_err(ComposeError::Validate)?;
    }

    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::domain::api::openapi_gen::{DiceMode, GameConfigLayer};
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
        let doc = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert_eq!(doc["ruleset"]["name"], "Edition Fixture");
        assert_eq!(doc["optional_rules"]["dice_mode"], "LowLuck");
        assert_eq!(doc["optional_rules"]["sbr_escorts_interceptors"], true);

        let file = compose_derivation(&library, &derivation).expect("compose");
        let options = GameOptions::from_optional_rules(file.optional_rules.as_ref());
        assert_eq!(options.dice_mode, DiceMode::LowLuck);
        assert!(options.sbr_escorts_interceptors);

        let (_game_config, projected_options, strings) = project_composed(&library, &derivation.strings, file).expect("project");
        assert_eq!(projected_options.dice_mode, DiceMode::LowLuck);
        assert!(projected_options.sbr_escorts_interceptors);
        assert_eq!(strings.power_name(crate::domain::catalog::PowerId::new(0)), "Red Empire");
    }

    #[test]
    fn compose_ignores_unknown_strings_pack_id() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            strings: "missing.pack".into(),
            layers: vec![GameConfigLayer {
                component: "edition/base".into(),
            }],
        };
        compose_derivation(&library, &derivation).expect("compose must ignore derivation.strings");
    }

    #[test]
    fn project_rejects_unknown_strings_pack_id() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            strings: "missing.pack".into(),
            layers: vec![GameConfigLayer {
                component: "edition/base".into(),
            }],
        };
        let file = compose_derivation(&library, &derivation).expect("compose");
        let err = project_composed(&library, &derivation.strings, file).expect_err("unknown strings");
        assert!(err.to_string().contains("unknown strings pack"));
    }
}
