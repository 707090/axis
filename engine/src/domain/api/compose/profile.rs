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

    Ok(GameConfigDerivation { layers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use super::super::{compose_derivation, compose_derivation_layers, project_composed};
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::{AllianceId, TerritoryId};
    use crate::domain::game_options::GameOptions;
    use crate::domain::ruleset::test::edition_fixture_library;

    #[test]
    fn default_edition_profile_includes_base_and_geometry() {
        let library = edition_fixture_library();
        let derivation = expand_profile(&library, "edition", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.layers.len(), 2);
        assert_eq!(derivation.layers[0].component, "edition/base");
        assert_eq!(derivation.layers[1].component, "edition/geometry");

        let doc = compose_derivation_layers(&library.components, &derivation.layers).expect("compose layers");
        assert!(doc.get("geometry").is_some());

        let file = compose_derivation(&library, &derivation).expect("compose");
        assert!(file.geometry.is_some());
        let options = GameOptions::from_optional_rules(file.optional_rules.as_ref());
        assert_eq!(options.dice_mode, DiceMode::Normal);
        assert!(!options.sbr_escorts_interceptors);

        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        game_config.validate().expect("default edition validates");
        assert_eq!(game_config.ruleset.name, "Edition Fixture");
        let ruleset = game_config.ruleset();
        assert_eq!(ruleset.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
        assert_eq!(ruleset.victory_cities_to_win.get(&AllianceId::from_index(1)).copied(), Some(10));
        assert!(game_config.ruleset.board.canals.as_ref().map(|c| c.additional_properties.is_empty()).unwrap_or(true));
        assert!(game_config.ruleset.unit_setup.additional_properties.contains_key("0"));
    }

    #[test]
    fn victory_layer_raises_thresholds() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("victory".to_string(), "total".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        game_config.validate().expect("total victory validates");
        let ruleset = game_config.ruleset();
        assert_eq!(ruleset.victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(13));
        assert_eq!(ruleset.victory_cities_to_win.get(&AllianceId::from_index(1)).copied(), Some(13));
    }

    #[test]
    fn canal_layer_adds_straits() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("straits".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        game_config.validate().expect("straits validates");
        assert_eq!(game_config.ruleset.name, "Edition Fixture (Straits)");
        let canals = game_config.ruleset().board.canals().to_vec();
        assert_eq!(canals.len(), 1);
        assert_eq!(canals[0].id, "fixture_straits");
        assert_eq!(canals[0].name, "Fixture Straits");
        let (a, b) = canals[0].endpoints();
        assert_eq!(a.id, TerritoryId::new(2));
        assert_eq!(b.id, TerritoryId::new(3));
        assert_eq!(
            canals[0].controllers.iter().map(|territory| territory.id).collect::<Vec<_>>(),
            vec![TerritoryId::new(0)]
        );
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

        let file = compose_derivation(&library, &derivation).expect("compose");
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        assert_eq!(game_config.ruleset.name, "Edition Fixture (Straits)");
        let canals = game_config.ruleset.board.canals.as_ref().expect("canals");
        assert!(canals.additional_properties.contains_key("fixture_straits"));
        assert!(!game_config.ruleset.unit_setup.additional_properties.contains_key("0"));
        let stacks = game_config.ruleset.unit_setup.additional_properties.get("2").expect("narrow sea setup");
        assert!(!stacks.is_empty());
    }

    #[test]
    fn expand_low_luck_and_sbr_flags() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("dice_mode".to_string(), "LowLuck".to_string()), ("sbr_escorts".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.optional_rules.as_ref().and_then(|r| r.dice_mode.clone()), Some(DiceMode::LowLuck));
        assert_eq!(file.optional_rules.as_ref().and_then(|r| r.sbr_escorts_interceptors), Some(true));
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        let game_config = project_composed(file, "en").expect("project");
        let options = GameOptions::from_optional_rules(game_config.optional_rules.as_ref());
        assert_eq!(options.dice_mode, DiceMode::LowLuck);
        assert!(options.sbr_escorts_interceptors);
        assert_eq!(game_config.ruleset().victory_cities_to_win.get(&AllianceId::from_index(0)).copied(), Some(9));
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
