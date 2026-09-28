//! Expand on-disk [`GameConfigProfile`] menus into [`GameConfigDerivation`] recipes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::ComposeError;
use super::component_library::{ComponentLibrary, validate_component_id};
use crate::domain::api::openapi_gen::{GameConfigDerivation, GameConfigProfile, GameConfigProfileLayer};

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
            GameConfigProfileLayer::GameConfigLayer(step) => {
                validate_component_id(&step.component)?;
                layers.push(step.clone());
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
                    validate_component_id(&choice.component)?;
                    layers.push(choice.clone());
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
    use std::collections::BTreeMap;

    use super::super::{compose_derivation, compose_derivation_layers};
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::{AllianceId, TerritoryId};
    use crate::domain::ruleset::test::edition_fixture_library;

    #[test]
    fn default_edition_profile_includes_base_and_geometry() {
        let library = edition_fixture_library();
        let derivation = expand_profile(&library, "edition", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.strings, "edition.en");
        assert_eq!(derivation.layers.len(), 2);
        assert_eq!(derivation.layers[0].component, "edition/base");
        assert_eq!(derivation.layers[1].component, "edition/geometry");

        let (doc, options) = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert_eq!(options.dice_mode, DiceMode::Normal);
        assert!(!options.sbr_escorts_interceptors);
        assert!(doc.get("geometry").is_some());

        let composed = compose_derivation(&library, &derivation).expect("compose");
        composed.game_config.validate().expect("default edition validates");
        assert_eq!(composed.game_config.name, "Edition Fixture");
        assert_eq!(composed.options.dice_mode, DiceMode::Normal);
        assert!(!composed.options.sbr_escorts_interceptors);
        assert!(composed.document.get("geometry").is_some());
        assert_eq!(composed.game_config.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
        assert_eq!(composed.game_config.victory_cities_to_win.get(&AllianceId::from_index(1)).copied(), Some(10));
        assert!(composed.game_config.canals.is_empty());
        assert!(composed.game_config.unit_setup.contains_key(&TerritoryId::new(0)));
    }

    #[test]
    fn victory_layer_raises_thresholds() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("victory".to_string(), "total".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        composed.game_config.validate().expect("total victory validates");
        assert_eq!(composed.game_config.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(13));
        assert_eq!(composed.game_config.victory_cities_to_win.get(&AllianceId::from_index(1)).copied(), Some(13));
    }

    #[test]
    fn canal_layer_adds_straits() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("straits".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        composed.game_config.validate().expect("straits validates");
        assert_eq!(composed.game_config.name, "Edition Fixture (Straits)");
        let canals = &composed.game_config.canals;
        assert_eq!(canals.len(), 1);
        assert_eq!(canals[0].id, "fixture_straits");
        assert_eq!(canals[0].name, "Fixture Straits");
        assert_eq!(canals[0].a, TerritoryId::new(2));
        assert_eq!(canals[0].b, TerritoryId::new(3));
        assert_eq!(canals[0].controllers, vec![TerritoryId::new(0)]);
    }

    #[test]
    fn compose_larry_harris_and_straits() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([
            ("initial_setup".to_string(), "larry_harris".to_string()),
            ("straits".to_string(), "on".to_string()),
        ]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        assert_eq!(derivation.layers.len(), 4);

        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.game_config.name, "Edition Fixture (Straits)");
        assert!(composed.game_config.canals.iter().any(|c| c.id == "fixture_straits"));
        assert!(!composed.game_config.unit_setup.contains_key(&TerritoryId::new(0)));
        let stacks = composed.game_config.unit_setup.get(&TerritoryId::new(2)).expect("narrow sea setup");
        assert!(!stacks.is_empty());
    }

    #[test]
    fn expand_low_luck_and_sbr_flags() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("dice_mode".to_string(), "LowLuck".to_string()), ("sbr_escorts".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let composed = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(composed.options.dice_mode, DiceMode::LowLuck);
        assert!(composed.options.sbr_escorts_interceptors);
        assert_eq!(composed.document["optional_rules"]["dice_mode"], "LowLuck");
        assert_eq!(composed.document["optional_rules"]["sbr_escorts_interceptors"], true);
        assert_eq!(composed.game_config.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
    }

    #[test]
    fn rejects_unknown_profile_slot_and_choice() {
        let library = edition_fixture_library();
        let err = expand_profile(&library, "missing", &BTreeMap::new()).expect_err("unknown profile");
        assert!(err.to_string().contains("unknown profile"));

        let err = expand_profile(&library, "edition", &BTreeMap::from([("initial_setup".to_string(), "nope".to_string())])).expect_err("unknown choice");
        assert!(err.to_string().contains("unknown choice"));
    }
}
