//! Component JSON merge helpers used by game-config composition.

use serde_json::{Map, Value};

use crate::domain::ruleset::ValidateError;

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
