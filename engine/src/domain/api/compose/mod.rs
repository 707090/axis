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

use serde_json::{Map, Value};

use crate::domain::api::openapi_gen::{self, GameConfig, GameConfigDerivation, GameConfigLayer, GameConfigStrings};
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

/// Merge one component document into a composed GameConfig root.
///
/// Allowed top-level keys: `catalogs`, `ruleset`, `geometry`, `optional_rules`, `strings`.
pub fn merge_component_json(doc: &mut Value, component: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(component_obj) = component.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("component must be an object".into())]);
    };
    for key in component_obj.keys() {
        if key != "catalogs" && key != "ruleset" && key != "geometry" && key != "optional_rules" && key != "strings" {
            return Err(vec![ValidateError::InvalidOptionalRulesJson(format!(
                "component has unsupported top-level key `{key}` (expected catalogs, ruleset, geometry, optional_rules, and/or strings)"
            ))]);
        }
    }

    let root = match doc {
        Value::Object(map) => map,
        _ => {
            *doc = Value::Object(Map::new());
            doc.as_object_mut().expect("object")
        }
    };

    if let Some(catalogs) = component_obj.get("catalogs") {
        let target = root.entry("catalogs".to_string()).or_insert_with(|| Value::Object(Map::new()));
        deep_merge_objects(target, &catalogs)?;
    }

    if let Some(ruleset_patch) = component_obj.get("ruleset") {
        if !ruleset_patch.is_object() {
            return Err(vec![ValidateError::InvalidOptionalRulesJson("component.ruleset must be an object".into())]);
        }
        let mut catalogs = root.remove("catalogs");
        if !root.contains_key("ruleset") {
            root.insert("ruleset".to_string(), Value::Object(Map::new()));
        }
        let result = {
            let Some(ruleset_obj) = root.get_mut("ruleset").and_then(Value::as_object_mut) else {
                return Err(vec![ValidateError::InvalidOptionalRulesJson("composed ruleset must be an object".into())]);
            };
            merge_ruleset_json(ruleset_obj, ruleset_patch, &mut catalogs)
        };
        if let Some(catalogs) = catalogs {
            root.insert("catalogs".to_string(), catalogs);
        }
        result?;
    }

    if let Some(geometry) = component_obj.get("geometry") {
        let target = root.entry("geometry".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_geometry_json(target, geometry)?;
    }

    if let Some(optional_rules) = component_obj.get("optional_rules") {
        let target = root.entry("optional_rules".to_string()).or_insert_with(|| Value::Object(Map::new()));
        deep_merge_objects(target, optional_rules)?;
    }

    if let Some(strings) = component_obj.get("strings") {
        let target = root.entry("strings".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_strings_json(target, strings)?;
    }

    Ok(())
}

/// Merge locale → CatalogStrings maps: each locale deep-merges catalog id maps.
fn merge_strings_json(strings: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson(
            "strings must be an object keyed by locale".into(),
        )]);
    };
    let strings_obj = match strings {
        Value::Object(map) => map,
        _ => {
            *strings = Value::Object(Map::new());
            strings.as_object_mut().expect("object")
        }
    };
    for (locale, value) in patch_obj {
        if locale.is_empty() {
            return Err(vec![ValidateError::InvalidOptionalRulesJson("strings locale key must not be empty".into())]);
        }
        let target = strings_obj.entry(locale.clone()).or_insert_with(|| Value::Object(Map::new()));
        deep_merge_objects(target, value)?;
    }
    Ok(())
}

/// Deep-merge one component `ruleset` patch into the composed `ruleset` object.
fn merge_ruleset_json(ruleset: &mut Map<String, Value>, patch: &Value, catalogs: &mut Option<Value>) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("ruleset patch must be an object".into())]);
    };

    for (key, value) in patch_obj {
        match key.as_str() {
            "catalogs" => {
                let target = catalogs.get_or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(target, value)?;
            }
            "victory_cities_to_win" => {
                let target = ruleset.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(target, value)?;
            }
            "board" => {
                let board = ruleset.entry("board".to_string()).or_insert_with(|| Value::Object(Map::new()));
                merge_board_json(board, value)?;
            }
            "unit_setup" | "structure_setup" => {
                let target = ruleset.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_setup(target, value)?;
            }
            _ => {
                if value.is_object() {
                    let entry = ruleset.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    ruleset.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(())
}

fn merge_geometry_json(geometry: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("geometry must be an object".into())]);
    };
    let geometry_obj = match geometry {
        Value::Object(map) => map,
        _ => {
            *geometry = Value::Object(Map::new());
            geometry.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        match key.as_str() {
            "width" | "height" => {
                geometry_obj.insert(key.clone(), value.clone());
            }
            "powers" | "units" | "territories" | "structures" => {
                let target = geometry_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(target, value)?;
            }
            _ => {
                if value.is_object() {
                    let entry = geometry_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    geometry_obj.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(())
}

fn merge_board_json(board: &mut Value, patch_board: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch_board.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("board patch must be an object".into())]);
    };
    let board_obj = match board {
        Value::Object(map) => map,
        _ => {
            *board = Value::Object(Map::new());
            board.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        match key.as_str() {
            "edges" => {
                board_obj.insert(key.clone(), value.clone());
            }
            "canals" => {
                let canals = board_obj.entry("canals".to_string()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(canals, value)?;
            }
            _ => {
                if value.is_object() {
                    let entry = board_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    board_obj.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(())
}

fn deep_merge_setup(target: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("setup patch must be an object".into())]);
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        if value.as_array().is_some_and(|a| a.is_empty()) {
            target_obj.remove(key);
        } else {
            target_obj.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

fn deep_merge_objects(target: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        *target = patch.clone();
        return Ok(());
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        if value.is_object() {
            let entry = target_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
            deep_merge_objects(entry, value)?;
        } else {
            target_obj.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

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

    #[test]
    fn merges_canal_and_unit_setup() {
        let mut doc = json!({
            "catalogs": { "alliances": { "0": { "name": "Axis" } } },
            "ruleset": {
                "name": "Base",
                "board": {
                    "edges": [[0, 1]],
                    "canals": { "panama": { "name": "Panama Canal", "endpoints": [17, 18], "controllers": [82] } }
                },
                "unit_setup": { "4": [{ "power": 0, "unit": 1, "count": 1, "abilities": {} }] },
                "structure_setup": {},
                "victory_cities_to_win": { "0": 9 }
            }
        });

        merge_component_json(
            &mut doc,
            &json!({
                "ruleset": {
                    "board": {
                        "canals": {
                            "turkish_straits": {
                                "name": "Turkish Straits",
                                "endpoints": [14, 15],
                                "controllers": [147]
                            }
                        }
                    },
                    "unit_setup": {
                        "4": [{ "power": 0, "unit": 1, "count": 2, "abilities": {} }],
                        "13": []
                    }
                }
            }),
        )
        .expect("merge");

        let ruleset = doc.get("ruleset").unwrap().as_object().unwrap();
        let canals = ruleset["board"]["canals"].as_object().unwrap();
        assert!(canals.contains_key("panama"));
        assert!(canals.contains_key("turkish_straits"));
        assert_eq!(ruleset["unit_setup"]["4"][0]["count"], 2);
        assert!(ruleset["unit_setup"].get("13").is_none());
    }

    #[test]
    fn victory_cities_to_win_merges_by_alliance_id() {
        let mut doc = json!({
            "catalogs": {},
            "ruleset": {
                "victory_cities_to_win": { "0": 9, "1": 9 }
            }
        });
        merge_component_json(
            &mut doc,
            &json!({
                "ruleset": { "victory_cities_to_win": { "0": 13 } }
            }),
        )
        .expect("merge");
        assert_eq!(doc["ruleset"]["victory_cities_to_win"]["0"], 13);
        assert_eq!(doc["ruleset"]["victory_cities_to_win"]["1"], 9);
    }

    #[test]
    fn merges_geometry_and_optional_rules() {
        let mut doc = json!({});
        merge_component_json(
            &mut doc,
            &json!({
                "geometry": {
                    "width": 200,
                    "height": 100,
                    "powers": { "0": { "base": "#fff" } },
                    "units": {},
                    "territories": { "0": { "label": [1.0, 2.0] } },
                    "structures": {}
                },
                "optional_rules": { "dice_mode": "Normal" }
            }),
        )
        .expect("merge");
        merge_component_json(
            &mut doc,
            &json!({
                "geometry": {
                    "width": 210,
                    "powers": { "1": { "base": "#000" } },
                    "territories": { "1": { "label": [3.0, 4.0] } }
                },
                "optional_rules": { "dice_mode": "LowLuck", "sbr_escorts_interceptors": true }
            }),
        )
        .expect("merge");

        assert_eq!(doc["geometry"]["width"], 210);
        assert_eq!(doc["geometry"]["height"], 100);
        assert!(doc["geometry"]["powers"].get("0").is_some());
        assert!(doc["geometry"]["powers"].get("1").is_some());
        assert!(doc["geometry"]["territories"].get("0").is_some());
        assert!(doc["geometry"]["territories"].get("1").is_some());
        assert_eq!(doc["optional_rules"]["dice_mode"], "LowLuck");
        assert_eq!(doc["optional_rules"]["sbr_escorts_interceptors"], true);
    }

    #[test]
    fn merges_strings_by_locale() {
        let mut doc = json!({});
        merge_component_json(
            &mut doc,
            &json!({
                "strings": {
                    "en": { "catalogs": { "units": { "0": { "name": "Infantry" } } } },
                    "fr": { "catalogs": { "units": { "0": { "name": "Infanterie" } } } }
                }
            }),
        )
        .expect("merge");
        merge_component_json(
            &mut doc,
            &json!({
                "strings": {
                    "en": { "catalogs": { "units": { "1": { "name": "Tank" } } } },
                    "de": { "catalogs": { "units": { "0": { "name": "Infanterie" } } } }
                }
            }),
        )
        .expect("merge");
        assert_eq!(doc["strings"]["en"]["catalogs"]["units"]["0"]["name"], "Infantry");
        assert_eq!(doc["strings"]["en"]["catalogs"]["units"]["1"]["name"], "Tank");
        assert_eq!(doc["strings"]["fr"]["catalogs"]["units"]["0"]["name"], "Infanterie");
        assert_eq!(doc["strings"]["de"]["catalogs"]["units"]["0"]["name"], "Infanterie");
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
