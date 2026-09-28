//! Expand on-disk [`GameConfigProfile`] menus into [`GameConfigDerivation`] recipes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::ComposeError;
use super::component_library::{ComponentLibrary, validate_component_id};
use crate::domain::api::openapi_gen::{GameConfigDerivation, GameConfigLayer, GameConfigProfile, GameConfigProfileLayer, GameConfigProfileOptionChoice};

pub(crate) fn load_profiles(profiles_dir: &Path) -> Result<BTreeMap<String, GameConfigProfile>, ComposeError> {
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

/// Expand a profile plus choice map into a [`GameConfigDerivation`].
///
/// Missing selections use each option's `default`. A null choice appends nothing.
pub fn expand_profile(library: &ComponentLibrary, profile_id: &str, selections: &BTreeMap<String, String>) -> Result<GameConfigDerivation, ComposeError> {
    let profile = library
        .profiles
        .get(profile_id)
        .ok_or_else(|| ComposeError::Invalid(format!("unknown profile `{profile_id}` (config dir {})", library.config_dir.display())))?;

    let mut layers = Vec::new();
    for layer in &profile.layers {
        match layer {
            GameConfigProfileLayer::GameConfigLayerComponent(step) => {
                validate_component_id(&step.component)?;
                layers.push(GameConfigLayer::GameConfigLayerComponent(step.clone()));
            }
            GameConfigProfileLayer::GameConfigLayerOptionalRules(step) => {
                layers.push(GameConfigLayer::GameConfigLayerOptionalRules(step.clone()));
            }
            GameConfigProfileLayer::GameConfigProfileLayerSlot(step) => {
                let option = profile
                    .options
                    .additional_properties
                    .get(&step.slot)
                    .ok_or_else(|| ComposeError::Invalid(format!("unknown profile slot `{}` in profile `{profile_id}`", step.slot)))?;
                let choice_id = selections.get(&step.slot).cloned().unwrap_or_else(|| option.default.clone());
                let Some(choice) = option.choices.additional_properties.get(&choice_id) else {
                    return Err(ComposeError::Invalid(format!(
                        "unknown choice `{choice_id}` for slot `{}` in profile `{profile_id}`",
                        step.slot
                    )));
                };
                if let Some(choice) = choice {
                    match choice {
                        GameConfigProfileOptionChoice::GameConfigLayerComponent(step) => {
                            validate_component_id(&step.component)?;
                            layers.push(GameConfigLayer::GameConfigLayerComponent(step.clone()));
                        }
                        GameConfigProfileOptionChoice::GameConfigLayerOptionalRules(step) => {
                            layers.push(GameConfigLayer::GameConfigLayerOptionalRules(step.clone()));
                        }
                    }
                }
            }
        }
    }

    Ok(GameConfigDerivation {
        strings: profile.strings.clone(),
        layers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use serde_json::Value;

    use super::super::{compose_derivation, compose_derivation_layers, load_library};
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::{AllianceId, TerritoryId};

    fn config_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    #[test]
    fn default_1942_profile_matches_monolith_without_overlay_tables() {
        let library = load_library(&config_dir()).expect("load library");
        let derivation = expand_profile(&library, "1942", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.strings, "aa_1942.en");
        assert_eq!(derivation.layers.len(), 1);
        assert!(matches!(
            &derivation.layers[0],
            GameConfigLayer::GameConfigLayerComponent(c) if c.component == "1942/base"
        ));

        let (doc, dice_mode, sbr) = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert_eq!(dice_mode, DiceMode::Normal);
        assert!(!sbr);

        let monolith_text = fs::read_to_string(config_dir().join("aa_1942.json")).expect("read monolith");
        let mut expected: Value = serde_json::from_str(&monolith_text).expect("parse monolith");
        expected["ruleset"].as_object_mut().expect("ruleset").remove("overlays");
        expected["ruleset"].as_object_mut().expect("ruleset").remove("optional_rules");
        assert_eq!(doc, expected);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        let monolith = LoadedRuleset::from_json_path(config_dir().join("aa_1942.json")).expect("load monolith");
        let composed_json = serde_json::to_value(composed.loaded.to_file()).expect("serialize composed");
        let monolith_json = serde_json::to_value(monolith.to_file()).expect("serialize monolith");
        assert_eq!(composed_json, monolith_json);
        assert_eq!(composed.dice_mode, DiceMode::Normal);
        assert!(!composed.sbr_escorts_interceptors);
    }

    #[test]
    fn compose_larry_harris_and_turkish_straits() {
        let library = load_library(&config_dir()).expect("load library");
        let selections = BTreeMap::from([
            ("initial_setup".to_string(), "larry_harris".to_string()),
            ("turkish_straits".to_string(), "on".to_string()),
        ]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        assert_eq!(derivation.layers.len(), 3);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.loaded.name, "Axis & Allies 1942 Second Edition (Turkish Straits)");
        assert!(composed.loaded.canals().iter().any(|c| c.id == "turkish_straits"));

        // Larry Harris clears territory 13 in the overlay.
        assert!(!composed.loaded.unit_setup.contains_key(&TerritoryId::new(13)));

        // Spot-check a replaced sea-zone stack from larry_harris (territory 4).
        let stacks = composed.loaded.unit_setup.get(&TerritoryId::new(4)).expect("territory 4 setup");
        assert!(!stacks.is_empty());
    }

    #[test]
    fn expand_low_luck_and_sbr_flags() {
        let library = load_library(&config_dir()).expect("load library");
        let selections = BTreeMap::from([("dice_mode".to_string(), "LowLuck".to_string()), ("sbr_escorts".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "1942", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.dice_mode, DiceMode::LowLuck);
        assert!(composed.sbr_escorts_interceptors);
        assert_eq!(composed.loaded.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
    }

    #[test]
    fn rejects_unknown_profile_slot_and_choice() {
        let library = load_library(&config_dir()).expect("load library");
        let err = expand_profile(&library, "missing", &BTreeMap::new()).expect_err("unknown profile");
        assert!(err.to_string().contains("unknown profile"));

        let err = expand_profile(&library, "1942", &BTreeMap::from([("initial_setup".to_string(), "nope".to_string())])).expect_err("unknown choice");
        assert!(err.to_string().contains("unknown choice"));
    }
}
