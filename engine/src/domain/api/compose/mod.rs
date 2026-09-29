//! Compose a [`GameConfigDerivation`] into a full [`openapi_gen::GameConfig`] document.
//!
//! Locale display strings and optional-rule flags merge into the document like other layer fields.
//! [`project_composed`] validates string packs and returns the play document used to build a
//! [`Game`](crate::domain::game::Game) (which projects [`GameOptions`](crate::domain::GameOptions)
//! from `optional_rules` itself).

mod component_library;
mod profile;

pub use component_library::{ComponentLibrary, load_library};
pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use crate::domain::api::openapi_gen::{self, GameConfig, GameConfigDerivation, GameConfigLayer, GameConfigStrings};
use crate::domain::api::overlay::merge_component_json;
use crate::domain::catalog::Catalogs;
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
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<openapi_gen::GameConfig, ComposeError> {
    let doc = compose_derivation_layers(&library.components, &derivation.layers)?;
    Ok(serde_json::from_value(doc)?)
}

/// Validate catalogs/ruleset and locale string packs on a composed GameConfig document.
///
/// Ensures `required_locale` is present and complete. Trimmed packs are written back to
/// `file.strings`. Behavioral flags stay on `file.optional_rules` for [`Game`](crate::domain::game::Game).
pub fn project_composed(mut file: openapi_gen::GameConfig, required_locale: &str) -> Result<GameConfig, ComposeError> {
    file.validate().map_err(ComposeError::Validate)?;
    let packs = file.strings.take().unwrap_or_default();
    let packs = {
        let catalogs = file.try_catalogs().map_err(ComposeError::Validate)?;
        validate_composed_strings(packs, &catalogs, required_locale)?
    };
    file.strings = Some(packs);
    Ok(file)
}

/// Trim packs to `catalogs` and ensure `required_locale` is present and complete.
pub fn validate_composed_strings(mut packs: GameConfigStrings, catalogs: &Catalogs<'_>, required_locale: &str) -> Result<GameConfigStrings, ComposeError> {
    for pack in packs.additional_properties.values_mut() {
        pack.retain_for_catalogs(catalogs);
    }
    let Some(required) = packs.additional_properties.get(required_locale) else {
        return Err(ComposeError::Invalid(format!(
            "composed game config missing strings locale `{required_locale}`"
        )));
    };
    if let Err(errors) = required.validate_against(catalogs) {
        return Err(ComposeError::Validate(errors));
    }
    Ok(packs)
}

/// Keep only `locale` in `file.strings` (serve-one). Missing locale is an error — no fallback.
pub fn project_strings_locale(mut file: openapi_gen::GameConfig, locale: &str) -> Result<openapi_gen::GameConfig, ComposeError> {
    let packs = file.strings.take().unwrap_or_default();
    let Some(pack) = packs.additional_properties.get(locale).cloned() else {
        return Err(ComposeError::Invalid(format!("composed game config missing strings locale `{locale}`")));
    };
    file.strings = Some(GameConfigStrings {
        additional_properties: BTreeMap::from([(locale.to_string(), pack)]),
    });
    Ok(file)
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

    use crate::domain::GameOptions;
    use crate::domain::api::openapi_gen::{DiceMode, GameConfigLayer};
    use crate::domain::ruleset::test::edition_fixture_library;

    #[test]
    fn compose_merges_component_layers_and_flags() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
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
        assert_eq!(doc["strings"]["en"]["catalogs"]["powers"]["0"]["name"], "Red Empire");

        let file = compose_derivation(&library, &derivation).expect("compose");
        let options = GameOptions::from_optional_rules(file.optional_rules.as_ref());
        assert_eq!(options.dice_mode, DiceMode::LowLuck);
        assert!(options.sbr_escorts_interceptors);

        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        let projected_options = GameOptions::from_optional_rules(game_config.optional_rules.as_ref());
        assert_eq!(projected_options.dice_mode, DiceMode::LowLuck);
        assert!(projected_options.sbr_escorts_interceptors);
        assert_eq!(
            game_config.strings.as_ref().expect("strings").additional_properties.get("en").expect("en").power_name(crate::domain::catalog::PowerId::new(0)),
            "Red Empire"
        );
    }

    #[test]
    fn project_rejects_missing_required_locale() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            layers: vec![GameConfigLayer {
                component: "edition/base".into(),
            }],
        };
        let file = compose_derivation(&library, &derivation).expect("compose");
        let err = project_composed(file, "fr").expect_err("missing fr");
        assert!(err.to_string().contains("missing strings locale `fr`"));
    }

    #[test]
    fn project_strings_locale_keeps_only_requested_key() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            layers: vec![GameConfigLayer {
                component: "edition/base".into(),
            }],
        };
        let file = compose_derivation(&library, &derivation).expect("compose");
        let projected = project_strings_locale(file, "en").expect("project");
        let packs = projected.strings.expect("strings");
        assert_eq!(packs.additional_properties.len(), 1);
        assert!(packs.additional_properties.contains_key("en"));
    }
}
