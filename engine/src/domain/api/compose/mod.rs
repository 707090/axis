//! Compose a [`GameConfigDerivation`] into a full [`openapi_gen::GameConfig`] document.
//!
//! Locale display strings and behavioral options merge into the document like other layer fields.
//! [`compose_derivation`] trims string packs to rules, validates the document (including
//! required locale strings), and returns the play document used to build a
//! [`Game`](crate::domain::game::Game).

mod component_library;
mod profile;

pub use component_library::ComponentLibrary;
pub use profile::expand_profile;

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Value};

use crate::domain::api::openapi_gen::{self, GameConfig, GameConfigDerivation, GameConfigDerivationLayer, GameConfigStrings};
use crate::domain::rules::ValidateError;

use self::component_library::validate_component_id;

#[derive(Debug)]
pub enum ComposeError {
    Json(serde_json::Error),
    Invalid(String),
    Validate(Vec<ValidateError>),
}

impl fmt::Display for ComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
            ComposeError::Json(err) => Some(err),
            ComposeError::Invalid(_) | ComposeError::Validate(_) => None,
        }
    }
}

impl From<serde_json::Error> for ComposeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// Walk derivation layers left to right into a typed, validated [`openapi_gen::GameConfig`].
pub fn compose_derivation(library: &ComponentLibrary, derivation: &GameConfigDerivation) -> Result<openapi_gen::GameConfig, ComposeError> {
    let mut doc = Value::Object(Map::new());
    for layer in &derivation.layers {
        let component = match layer {
            GameConfigDerivationLayer::GameConfigLayerReference(step) => {
                validate_component_id(&step.component)?;
                library.components.get(&step.component).ok_or_else(|| ComposeError::Invalid(format!("unknown component `{}`", step.component)))?
            }
            GameConfigDerivationLayer::GameConfigLayer(step) => step,
        };
        let component_json = serde_json::to_value(component)?;
        merge_component_json(&mut doc, &component_json).map_err(ComposeError::Validate)?;
    }
    let mut file: GameConfig = serde_json::from_value(doc)?;
    if let Some(mut packs) = file.strings.take() {
        let rules = file.try_rules().map_err(ComposeError::Validate)?;
        for pack in packs.additional_properties.values_mut() {
            pack.retain_for_catalogs(&rules);
        }
        file.strings = Some(packs);
    }
    file.validate().map_err(ComposeError::Validate)?;
    Ok(file)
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

/// Merge one component document into a composed GameConfig root.
///
/// Allowed top-level keys: `name`, `rules`, `setup`, `geometry`, `strings`.
pub fn merge_component_json(doc: &mut Value, component: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(component_obj) = component.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("component must be an object".into())]);
    };
    for key in component_obj.keys() {
        if key != "name" && key != "rules" && key != "setup" && key != "geometry" && key != "strings" {
            return Err(vec![ValidateError::InvalidOptionalRulesJson(format!(
                "component has unsupported top-level key `{key}` (expected name, rules, setup, geometry, and/or strings)"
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

    if let Some(name) = component_obj.get("name") {
        root.insert("name".to_string(), name.clone());
    }

    if let Some(rules) = component_obj.get("rules") {
        let target = root.entry("rules".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_rules_json(target, rules)?;
    }

    if let Some(setup) = component_obj.get("setup") {
        let target = root.entry("setup".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_setup_json(target, setup)?;
    }

    if let Some(geometry) = component_obj.get("geometry") {
        let target = root.entry("geometry".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_geometry_json(target, geometry)?;
    }

    if let Some(strings) = component_obj.get("strings") {
        let target = root.entry("strings".to_string()).or_insert_with(|| Value::Object(Map::new()));
        merge_strings_json(target, strings)?;
    }

    Ok(())
}

/// Deep-merge one component `rules` patch into the composed `rules` object.
fn merge_rules_json(rules: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("rules patch must be an object".into())]);
    };
    let rules_obj = match rules {
        Value::Object(map) => map,
        _ => {
            *rules = Value::Object(Map::new());
            rules.as_object_mut().expect("object")
        }
    };

    for (key, value) in patch_obj {
        match key.as_str() {
            "alliances" | "powers" | "units" | "structures" | "techs" => {
                let target = rules_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(target, value)?;
            }
            "victory" => {
                let target = rules_obj.entry("victory".to_string()).or_insert_with(|| Value::Object(Map::new()));
                merge_victory_json(target, value)?;
            }
            "board" => {
                let board = rules_obj.entry("board".to_string()).or_insert_with(|| Value::Object(Map::new()));
                merge_board_json(board, value)?;
            }
            "options" => {
                let target = rules_obj.entry("options".to_string()).or_insert_with(|| Value::Object(Map::new()));
                merge_options_json(target, value)?;
            }
            _ => {
                if value.is_object() {
                    let entry = rules_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    rules_obj.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(())
}

/// Deep-merge `setup.units` / `setup.structures` by territory id.
fn merge_setup_json(setup: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("setup patch must be an object".into())]);
    };
    let setup_obj = match setup {
        Value::Object(map) => map,
        _ => {
            *setup = Value::Object(Map::new());
            setup.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        match key.as_str() {
            "units" | "structures" => {
                let target = setup_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_setup(target, value)?;
            }
            _ => {
                if value.is_object() {
                    let entry = setup_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    setup_obj.insert(key.clone(), value.clone());
                }
            }
        }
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
            "canals" | "territories" => {
                let target = board_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(target, value)?;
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

/// Merge `rules.victory`: `when` replaces; `alliances` deep-merges by alliance id.
fn merge_victory_json(target: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("victory must be an object".into())]);
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        match key.as_str() {
            "alliances" => {
                let entry = target_obj.entry("alliances".to_string()).or_insert_with(|| Value::Object(Map::new()));
                deep_merge_objects(entry, value)?;
            }
            _ => {
                target_obj.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(())
}

/// Merge `rules.options`: scalars replace by key; `research` is replaced wholesale.
fn merge_options_json(target: &mut Value, patch: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(patch_obj) = patch.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("options must be an object".into())]);
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in patch_obj {
        match key.as_str() {
            "research" => {
                target_obj.insert(key.clone(), value.clone());
            }
            _ => {
                if value.is_object() {
                    let entry = target_obj.entry(key.clone()).or_insert_with(|| Value::Object(Map::new()));
                    deep_merge_objects(entry, value)?;
                } else {
                    target_obj.insert(key.clone(), value.clone());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    use crate::domain::api::openapi_gen::{DiceMode, GameConfigDerivationLayer, GameConfigLayer, GameConfigLayerReference, Options};
    use crate::domain::rules::test::edition_fixture_library;

    fn ref_layer(component: &str) -> GameConfigDerivationLayer {
        GameConfigDerivationLayer::GameConfigLayerReference(GameConfigLayerReference { component: component.into() })
    }

    #[test]
    fn compose_merges_component_layers_and_flags() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            layers: vec![ref_layer("edition/base"), ref_layer("edition/low_luck"), ref_layer("edition/sbr_escorts_on")],
        };
        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.name, "Edition Fixture");
        assert_eq!(file.rules.options.as_ref().and_then(|r| r.dice_mode.clone()), Some(DiceMode::LowLuck));
        assert!(file.rules.options.as_ref().is_some_and(|r| r.sbr_escorts_interceptors));
        assert_eq!(
            file.strings.as_ref().expect("strings").additional_properties.get("en").expect("en").power_name(crate::domain::catalog::PowerId::new(0)),
            "Red Empire"
        );
    }

    #[test]
    fn compose_rejects_missing_required_locale() {
        let mut library = edition_fixture_library();
        let mut base = library.components.get("edition/base").expect("base").clone();
        base.strings = None;
        library.components.insert("edition/base".into(), base);
        let derivation = GameConfigDerivation {
            layers: vec![ref_layer("edition/base")],
        };
        let err = compose_derivation(&library, &derivation).expect_err("missing en");
        assert!(err.to_string().contains("missing strings locale `en`"), "{err}");
    }

    #[test]
    fn compose_inline_layer_without_library_lookup() {
        let library = edition_fixture_library();
        let base = library.components.get("edition/base").expect("base").clone();
        let derivation = GameConfigDerivation {
            layers: vec![
                GameConfigDerivationLayer::GameConfigLayer(base),
                GameConfigDerivationLayer::GameConfigLayer(GameConfigLayer {
                    rules: Some(crate::domain::api::openapi_gen::RulesOverlay {
                        options: Some(Options {
                            dice_mode: Some(DiceMode::LowLuck),
                            sbr_escorts_interceptors: false,
                            research: None,
                        }),
                        ..Default::default()
                    }),
                    ..GameConfigLayer::default()
                }),
            ],
        };
        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.rules.options.as_ref().and_then(|r| r.dice_mode.clone()), Some(DiceMode::LowLuck));
    }

    #[test]
    fn project_strings_locale_keeps_only_requested_key() {
        let library = edition_fixture_library();
        let derivation = GameConfigDerivation {
            layers: vec![ref_layer("edition/base")],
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
            "name": "Base",
            "rules": {
                "alliances": { "0": {} },
                "board": {
                    "edges": [[0, 1]],
                    "canals": { "panama": { "name": "Panama Canal", "endpoints": [17, 18], "controllers": [82] } }
                },
                "victory": {
                    "when": "EndOfRound",
                    "alliances": {
                        "0": { "any": [{ "all": [{ "control": { "territories": [0], "at_least": 1 } }] }] }
                    }
                }
            },
            "setup": {
                "units": { "4": [{ "power": 0, "unit": 1, "count": 1, "abilities": {} }] },
                "structures": {}
            }
        });

        merge_component_json(
            &mut doc,
            &json!({
                "rules": {
                    "board": {
                        "canals": {
                            "turkish_straits": {
                                "name": "Turkish Straits",
                                "endpoints": [14, 15],
                                "controllers": [147]
                            }
                        }
                    }
                },
                "setup": {
                    "units": {
                        "4": [{ "power": 0, "unit": 1, "count": 2, "abilities": {} }],
                        "13": []
                    }
                }
            }),
        )
        .expect("merge");

        let canals = doc["rules"]["board"]["canals"].as_object().unwrap();
        assert!(canals.contains_key("panama"));
        assert!(canals.contains_key("turkish_straits"));
        assert_eq!(doc["setup"]["units"]["4"][0]["count"], 2);
        assert!(doc["setup"]["units"].get("13").is_none());
    }

    #[test]
    fn victory_alliances_merge_by_alliance_id() {
        let mut doc = json!({
            "rules": {
                "victory": {
                    "when": "EndOfRound",
                    "alliances": {
                        "0": { "any": [{ "all": [{ "control": { "territories": [1, 2, 3], "at_least": 9 } }] }] },
                        "1": { "any": [{ "all": [{ "control": { "territories": [1, 2, 3], "at_least": 9 } }] }] }
                    }
                }
            }
        });
        merge_component_json(
            &mut doc,
            &json!({
                "rules": {
                    "victory": {
                        "alliances": {
                            "0": { "any": [{ "all": [{ "control": { "territories": [1, 2, 3], "at_least": 13 } }] }] }
                        }
                    }
                }
            }),
        )
        .expect("merge");
        assert_eq!(doc["rules"]["victory"]["alliances"]["0"]["any"][0]["all"][0]["control"]["at_least"], 13);
        assert_eq!(doc["rules"]["victory"]["alliances"]["1"]["any"][0]["all"][0]["control"]["at_least"], 9);
    }

    #[test]
    fn merges_geometry_and_options() {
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
                "rules": { "options": { "dice_mode": "Normal" } }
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
                "rules": { "options": { "dice_mode": "LowLuck", "sbr_escorts_interceptors": true } }
            }),
        )
        .expect("merge");

        assert_eq!(doc["geometry"]["width"], 210);
        assert_eq!(doc["geometry"]["height"], 100);
        assert!(doc["geometry"]["powers"].get("0").is_some());
        assert!(doc["geometry"]["powers"].get("1").is_some());
        assert!(doc["geometry"]["territories"].get("0").is_some());
        assert!(doc["geometry"]["territories"].get("1").is_some());
        assert_eq!(doc["rules"]["options"]["dice_mode"], "LowLuck");
        assert_eq!(doc["rules"]["options"]["sbr_escorts_interceptors"], true);
    }

    #[test]
    fn options_research_replaces_wholesale() {
        let mut doc = json!({
            "rules": {
                "options": {
                    "research": {
                        "dice_cost": 5,
                        "success_threshold": 1,
                        "charts": [[0, 1, 2]]
                    }
                }
            }
        });
        merge_component_json(
            &mut doc,
            &json!({
                "rules": {
                    "options": {
                        "dice_mode": "LowLuck",
                        "research": {
                            "dice_cost": 4,
                            "success_threshold": 1,
                            "charts": [[5, 4]]
                        }
                    }
                }
            }),
        )
        .expect("merge");
        assert_eq!(doc["rules"]["options"]["dice_mode"], "LowLuck");
        assert_eq!(doc["rules"]["options"]["research"]["dice_cost"], 4);
        assert_eq!(doc["rules"]["options"]["research"]["success_threshold"], 1);
        assert_eq!(doc["rules"]["options"]["research"]["charts"], json!([[5, 4]]));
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

    #[test]
    fn rejects_legacy_top_level_keys() {
        let mut doc = json!({});
        let err = merge_component_json(&mut doc, &json!({ "catalogs": {} })).expect_err("legacy");
        assert!(err[0].to_string().contains("unsupported top-level key `catalogs`"), "{err:?}");
        let err = merge_component_json(&mut doc, &json!({ "ruleset": {} })).expect_err("legacy");
        assert!(err[0].to_string().contains("unsupported top-level key `ruleset`"), "{err:?}");
        let err = merge_component_json(&mut doc, &json!({ "optional_rules": {} })).expect_err("legacy");
        assert!(err[0].to_string().contains("unsupported top-level key `optional_rules`"), "{err:?}");
    }
}
