//! Apply optional-rule overlays to a ruleset file **as JSON**, then parse.
//!
//! Flow: inspect `ruleset.optional_rules` + `ruleset.overlays` on a
//! [`serde_json::Value`], deep-merge selected overlay objects into the base
//! `ruleset` (and `catalogs` when present), strip overlay tables, then
//! deserialize the result with the normal OpenAPI loader.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::domain::ruleset::ValidateError;

/// Apply optional-rule choices to a full RulesetFile JSON document in place.
///
/// After success, `ruleset.overlays` and `ruleset.optional_rules` are removed so
/// the value is ready for ordinary OpenAPI deserialization.
pub fn apply_optional_rules_json(doc: &mut Value, choices: &BTreeMap<String, String>) -> Result<(), Vec<ValidateError>> {
    let Some(root) = doc.as_object_mut() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("ruleset file must be an object".into())]);
    };
    // Temporarily lift catalogs so we can mutably borrow ruleset and catalogs together.
    let mut catalogs = root.remove("catalogs");

    let Some(ruleset) = root.get_mut("ruleset") else {
        if let Some(catalogs) = catalogs {
            root.insert("catalogs".to_string(), catalogs);
        }
        return Ok(());
    };
    let Some(ruleset_obj) = ruleset.as_object_mut() else {
        if let Some(catalogs) = catalogs {
            root.insert("catalogs".to_string(), catalogs);
        }
        return Err(vec![ValidateError::InvalidOptionalRulesJson("ruleset must be an object".into())]);
    };

    let optional_rules = ruleset_obj.get("optional_rules").cloned().unwrap_or(Value::Object(Map::new()));
    let overlays = ruleset_obj.get("overlays").cloned().unwrap_or(Value::Object(Map::new()));

    let selected = match resolve_overlay_ids_json(&optional_rules, &overlays, choices) {
        Ok(selected) => selected,
        Err(errors) => {
            if let Some(catalogs) = catalogs {
                root.insert("catalogs".to_string(), catalogs);
            }
            return Err(errors);
        }
    };
    for overlay_id in selected {
        let Some(overlay) = overlays.get(&overlay_id) else {
            if let Some(catalogs) = catalogs {
                root.insert("catalogs".to_string(), catalogs);
            }
            return Err(vec![ValidateError::UnknownOverlayId(overlay_id)]);
        };
        if let Err(errors) = merge_overlay_json(ruleset_obj, overlay, &mut catalogs) {
            if let Some(catalogs) = catalogs {
                root.insert("catalogs".to_string(), catalogs);
            }
            return Err(errors);
        }
    }

    ruleset_obj.remove("overlays");
    ruleset_obj.remove("optional_rules");
    if let Some(catalogs) = catalogs {
        root.insert("catalogs".to_string(), catalogs);
    }
    Ok(())
}

/// Resolve overlay ids for each category in stable (sorted) category order.
///
/// Empty-string overlay refs mean “keep base”. Missing choices default to
/// `standard` or `off` when those choice ids exist.
fn resolve_overlay_ids_json(optional_rules: &Value, overlays: &Value, choices: &BTreeMap<String, String>) -> Result<Vec<String>, Vec<ValidateError>> {
    let Some(categories) = optional_rules.as_object() else {
        if optional_rules.is_null() {
            return Ok(Vec::new());
        }
        return Err(vec![ValidateError::InvalidOptionalRulesJson("optional_rules must be an object".into())]);
    };
    let overlay_map = overlays.as_object();
    let mut errors = Vec::new();
    let mut selected = Vec::new();

    let mut category_keys: Vec<&String> = categories.keys().collect();
    category_keys.sort();

    for category in category_keys {
        let Some(choice_map) = categories.get(category).and_then(Value::as_object) else {
            errors.push(ValidateError::InvalidOptionalRulesJson(format!("optional_rules.{category} must be an object")));
            continue;
        };
        let choice_id = choices.get(category).cloned().or_else(|| default_choice_id(choice_map));
        let Some(choice_id) = choice_id else {
            continue;
        };
        let Some(overlay_ref) = choice_map.get(&choice_id) else {
            errors.push(ValidateError::UnknownOptionalRuleChoice {
                category: category.clone(),
                choice: choice_id,
            });
            continue;
        };
        let overlay_id = match overlay_ref {
            Value::String(s) => s.as_str(),
            Value::Null => "",
            other => {
                errors.push(ValidateError::InvalidOptionalRulesJson(format!(
                    "optional_rules.{category}.{choice_id} must be a string or null, got {other}"
                )));
                continue;
            }
        };
        if overlay_id.is_empty() {
            continue;
        }
        if overlay_map.is_none_or(|m| !m.contains_key(overlay_id)) {
            errors.push(ValidateError::OptionalRuleOverlayMissing {
                category: category.clone(),
                choice: choice_id,
                overlay: overlay_id.to_string(),
            });
            continue;
        }
        selected.push(overlay_id.to_string());
    }

    if errors.is_empty() { Ok(selected) } else { Err(errors) }
}

fn default_choice_id(choice_map: &Map<String, Value>) -> Option<String> {
    for preferred in ["standard", "off"] {
        if choice_map.contains_key(preferred) {
            return Some(preferred.to_string());
        }
    }
    None
}

/// Deep-merge one overlay / component ruleset patch into the base `ruleset` object.
///
/// - Object fields deep-merge (including `board.canals`, `unit_setup`, `structure_setup`).
/// - `victory_cities_to_win` deep-merges by alliance id.
/// - `board.edges` replaces wholesale when present.
/// - Empty JSON arrays under `unit_setup` clear that territory key.
/// - If the overlay contains `catalogs`, deep-merge into the document root `catalogs`.
pub(crate) fn merge_overlay_json(ruleset: &mut Map<String, Value>, overlay: &Value, catalogs: &mut Option<Value>) -> Result<(), Vec<ValidateError>> {
    let Some(overlay_obj) = overlay.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("overlay must be an object".into())]);
    };

    for (key, value) in overlay_obj {
        match key.as_str() {
            "overlays" | "optional_rules" => continue,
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
                // name, geometry_url, and any future scalar/object fields: replace or deep-merge.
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

/// Deep-merge a partial game-config document (`catalogs` and/or `ruleset`) into `doc`.
///
/// Rejects `overlays` / `optional_rules` on the component root or under `ruleset`.
pub(crate) fn merge_component_json(doc: &mut Value, component: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(component_obj) = component.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("component must be an object".into())]);
    };
    for key in component_obj.keys() {
        if key != "catalogs" && key != "ruleset" {
            return Err(vec![ValidateError::InvalidOptionalRulesJson(format!(
                "component must only contain catalogs and/or ruleset, found `{key}`"
            ))]);
        }
    }
    if component_obj.contains_key("overlays") || component_obj.contains_key("optional_rules") {
        return Err(vec![ValidateError::InvalidOptionalRulesJson(
            "component must not contain overlays or optional_rules".into(),
        )]);
    }

    let root = match doc {
        Value::Object(map) => map,
        _ => {
            *doc = Value::Object(Map::new());
            doc.as_object_mut().expect("object")
        }
    };

    if let Some(catalogs_patch) = component_obj.get("catalogs") {
        let catalogs = root.entry("catalogs".to_string()).or_insert_with(|| Value::Object(Map::new()));
        deep_merge_objects(catalogs, catalogs_patch)?;
    }

    if let Some(ruleset_patch) = component_obj.get("ruleset") {
        let Some(ruleset_obj) = ruleset_patch.as_object() else {
            return Err(vec![ValidateError::InvalidOptionalRulesJson("component.ruleset must be an object".into())]);
        };
        if ruleset_obj.contains_key("overlays") || ruleset_obj.contains_key("optional_rules") {
            return Err(vec![ValidateError::InvalidOptionalRulesJson(
                "component.ruleset must not contain overlays or optional_rules".into(),
            )]);
        }
        let mut catalogs = root.remove("catalogs");
        let ruleset = root.entry("ruleset".to_string()).or_insert_with(|| Value::Object(Map::new()));
        let ruleset_map = match ruleset {
            Value::Object(map) => map,
            _ => {
                *ruleset = Value::Object(Map::new());
                ruleset.as_object_mut().expect("object")
            }
        };
        let merge_result = merge_overlay_json(ruleset_map, ruleset_patch, &mut catalogs);
        if let Some(catalogs) = catalogs {
            root.insert("catalogs".to_string(), catalogs);
        }
        merge_result?;
    }
    Ok(())
}

fn merge_board_json(board: &mut Value, overlay_board: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(overlay_obj) = overlay_board.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("board overlay must be an object".into())]);
    };
    let board_obj = match board {
        Value::Object(map) => map,
        _ => {
            *board = Value::Object(Map::new());
            board.as_object_mut().expect("object")
        }
    };
    for (key, value) in overlay_obj {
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

fn deep_merge_setup(target: &mut Value, overlay: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(overlay_obj) = overlay.as_object() else {
        return Err(vec![ValidateError::InvalidOptionalRulesJson("setup overlay must be an object".into())]);
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in overlay_obj {
        if value.as_array().is_some_and(|a| a.is_empty()) {
            target_obj.remove(key);
        } else {
            target_obj.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

fn deep_merge_objects(target: &mut Value, overlay: &Value) -> Result<(), Vec<ValidateError>> {
    let Some(overlay_obj) = overlay.as_object() else {
        *target = overlay.clone();
        return Ok(());
    };
    let target_obj = match target {
        Value::Object(map) => map,
        _ => {
            *target = Value::Object(Map::new());
            target.as_object_mut().expect("object")
        }
    };
    for (key, value) in overlay_obj {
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
    fn merges_canal_and_unit_setup_then_strips_tables() {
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
                "victory_cities_to_win": { "0": 9 },
                "overlays": {
                    "turkish_straits": {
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
                    "larry_harris": {
                        "unit_setup": {
                            "4": [{ "power": 0, "unit": 1, "count": 2, "abilities": {} }],
                            "13": []
                        }
                    }
                },
                "optional_rules": {
                    "turkish_straits": { "off": "", "on": "turkish_straits" },
                    "initial_setup": { "standard": "", "larry_harris": "larry_harris" }
                }
            }
        });

        let choices = BTreeMap::from([
            ("turkish_straits".to_string(), "on".to_string()),
            ("initial_setup".to_string(), "larry_harris".to_string()),
        ]);
        apply_optional_rules_json(&mut doc, &choices).expect("apply");

        let ruleset = doc.get("ruleset").unwrap().as_object().unwrap();
        assert!(!ruleset.contains_key("overlays"));
        assert!(!ruleset.contains_key("optional_rules"));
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
                "name": "Base",
                "board": { "edges": [] },
                "unit_setup": {},
                "structure_setup": {},
                "victory_cities_to_win": { "0": 9, "1": 10 },
                "overlays": {
                    "partial_victory": {
                        "victory_cities_to_win": { "0": 13 }
                    }
                },
                "optional_rules": {
                    "victory": { "standard": "", "partial": "partial_victory" }
                }
            }
        });
        let choices = BTreeMap::from([("victory".to_string(), "partial".to_string())]);
        apply_optional_rules_json(&mut doc, &choices).expect("apply");
        assert_eq!(doc["ruleset"]["victory_cities_to_win"]["0"], 13);
        assert_eq!(doc["ruleset"]["victory_cities_to_win"]["1"], 10);
    }

    #[test]
    fn defaults_to_standard_and_off() {
        let mut doc = json!({
            "catalogs": {},
            "ruleset": {
                "name": "Base",
                "board": { "edges": [] },
                "unit_setup": {},
                "structure_setup": {},
                "victory_cities_to_win": { "0": 9 },
                "overlays": {
                    "larry_harris": { "name": "LH" }
                },
                "optional_rules": {
                    "initial_setup": { "standard": "", "larry_harris": "larry_harris" }
                }
            }
        });
        apply_optional_rules_json(&mut doc, &BTreeMap::new()).expect("apply");
        assert_eq!(doc["ruleset"]["name"], "Base");
    }
}
