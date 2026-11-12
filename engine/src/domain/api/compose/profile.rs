//! Expand on-disk [`GameConfigProfile`] menus into [`GameConfigDerivation`] recipes.

use std::collections::BTreeMap;

use super::ComposeError;
use super::component_library::{ComponentLibrary, validate_component_id};
use crate::domain::api::openapi_gen::{GameConfigDerivation, GameConfigDerivationLayer, GameConfigProfileLayer, GameConfigProfileOptionChoice};

/// Expand a profile plus choice map into a [`GameConfigDerivation`].
///
/// Missing selections use each option's `default`. A null choice appends nothing.
pub fn expand_profile(library: &ComponentLibrary, profile_id: &str, selections: &BTreeMap<String, String>) -> Result<GameConfigDerivation, ComposeError> {
    let profile = library.profiles.get(profile_id).ok_or_else(|| ComposeError::Invalid(format!("unknown profile `{profile_id}`")))?;

    let mut layers = Vec::new();
    for layer in &profile.layers {
        match layer {
            GameConfigProfileLayer::GameConfigLayerReference(step) => {
                validate_component_id(&step.component)?;
                layers.push(GameConfigDerivationLayer::GameConfigLayerReference(step.clone()));
            }
            GameConfigProfileLayer::GameConfigLayer(step) => {
                layers.push(GameConfigDerivationLayer::GameConfigLayer(step.clone()));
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
                        GameConfigProfileOptionChoice::GameConfigLayerReference(step) => {
                            validate_component_id(&step.component)?;
                            layers.push(GameConfigDerivationLayer::GameConfigLayerReference(step.clone()));
                        }
                        GameConfigProfileOptionChoice::GameConfigLayer(step) => {
                            layers.push(GameConfigDerivationLayer::GameConfigLayer(step.clone()));
                        }
                    }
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

    use super::super::compose_derivation;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::{AllianceId, TerritoryId};
    use crate::domain::rules::test::{edition_fixture_library, tiny_profile_library};
    use crate::domain::rules::{Rules, VictoryRequirement};

    fn control_at_least(rules: &Rules, alliance: AllianceId) -> u16 {
        match &rules.victory.alliances.get(&alliance).expect("goal").any[0].all[0] {
            VictoryRequirement::Control { at_least, .. } => *at_least,
        }
    }

    fn layer_component(layer: &GameConfigDerivationLayer) -> Option<&str> {
        match layer {
            GameConfigDerivationLayer::GameConfigLayerReference(step) => Some(step.component.as_str()),
            GameConfigDerivationLayer::GameConfigLayer(_) => None,
        }
    }

    #[test]
    fn default_edition_profile_includes_base_and_geometry() {
        let library = edition_fixture_library();
        let derivation = expand_profile(&library, "edition", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.layers.len(), 2);
        assert_eq!(layer_component(&derivation.layers[0]), Some("edition/base"));
        assert_eq!(layer_component(&derivation.layers[1]), Some("edition/geometry"));

        let file = compose_derivation(&library, &derivation).expect("compose");
        assert!(file.geometry.is_some());
        assert!(file.rules.options.as_ref().and_then(|r| r.dice_mode.clone()).is_none_or(|m| m == DiceMode::Normal));
        assert!(!file.rules.options.as_ref().is_some_and(|r| r.sbr_escorts_interceptors));

        assert_eq!(file.name, "Edition Fixture");
        let rules = file.try_rules().expect("validated");
        assert_eq!(control_at_least(&rules, AllianceId::from_index(0)), 1);
        assert_eq!(control_at_least(&rules, AllianceId::from_index(1)), 1);
        assert!(file.rules.board.canals.as_ref().map(|c| c.additional_properties.is_empty()).unwrap_or(true));
        assert!(file.setup.units.additional_properties.contains_key("0"));
    }

    #[test]
    fn victory_layer_raises_thresholds() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("victory".to_string(), "total".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        let rules = file.try_rules().expect("validated");
        assert_eq!(control_at_least(&rules, AllianceId::from_index(0)), 2);
        assert_eq!(control_at_least(&rules, AllianceId::from_index(1)), 2);
    }

    #[test]
    fn canal_layer_adds_straits() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("straits".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.name, "Edition Fixture (Straits)");
        let canals = file.try_rules().expect("validated").board.canals().to_vec();
        assert_eq!(canals.len(), 1);
        assert_eq!(canals[0].id, "fixture_straits");
        assert_eq!(canals[0].name, "Fixture Straits");
        let (a, b) = canals[0].endpoints();
        assert_eq!(a, TerritoryId::new(2));
        assert_eq!(b, TerritoryId::new(3));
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

        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.name, "Edition Fixture (Straits)");
        let canals = file.rules.board.canals.as_ref().expect("canals");
        assert!(canals.additional_properties.contains_key("fixture_straits"));
        assert!(!file.setup.units.additional_properties.contains_key("0"));
        let stacks = file.setup.units.additional_properties.get("2").expect("narrow sea setup");
        assert!(!stacks.is_empty());
    }

    #[test]
    fn expand_low_luck_and_sbr_flags() {
        let library = edition_fixture_library();
        let selections = BTreeMap::from([("dice_mode".to_string(), "LowLuck".to_string()), ("sbr_escorts".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "edition", &selections).expect("expand");
        let file = compose_derivation(&library, &derivation).expect("compose");
        assert_eq!(file.rules.options.as_ref().and_then(|r| r.dice_mode.clone()), Some(DiceMode::LowLuck));
        assert!(file.rules.options.as_ref().is_some_and(|r| r.sbr_escorts_interceptors));
        assert_eq!(control_at_least(&file.try_rules().expect("validated"), AllianceId::from_index(0)), 1);
    }

    #[test]
    fn rejects_unknown_profile_slot_and_choice() {
        let library = edition_fixture_library();
        let err = expand_profile(&library, "missing", &BTreeMap::new()).expect_err("unknown profile");
        assert!(err.to_string().contains("unknown profile"));

        let err = expand_profile(&library, "edition", &BTreeMap::from([("initial_setup".to_string(), "nope".to_string())])).expect_err("unknown choice");
        assert!(err.to_string().contains("unknown choice"));
    }

    #[test]
    fn tiny_research_off_by_default() {
        let library = tiny_profile_library();
        let derivation = expand_profile(&library, "tiny", &BTreeMap::new()).expect("expand");
        assert_eq!(derivation.layers.len(), 1);
        assert_eq!(layer_component(&derivation.layers[0]), Some("tiny/base"));

        let file = compose_derivation(&library, &derivation).expect("compose");
        assert!(file.rules.options.as_ref().and_then(|r| r.research.as_ref()).is_none());
        assert_eq!(file.rules.techs.additional_properties.len(), 7);
        assert!(file.rules.units.additional_properties.contains_key("4"));
        assert!(file.rules.units.additional_properties.contains_key("5"));
        let rules = file.try_rules().expect("validated catalogs");
        let fighter = rules.expect_unit(crate::domain::catalog::UnitId::new(1));
        assert!(
            fighter
                .abilities
                .iter()
                .any(|a| { matches!(a.base(), crate::domain::api::openapi_gen::UnitAbilityBase::UnitAbilityStatAdjustment(_)) && a.requires_tech == Some(0) })
        );
    }

    #[test]
    fn tiny_research_on_composes_rules_and_charts() {
        let library = tiny_profile_library();
        let selections = BTreeMap::from([("research".to_string(), "on".to_string())]);
        let derivation = expand_profile(&library, "tiny", &selections).expect("expand");
        assert_eq!(derivation.layers.len(), 2);
        assert_eq!(layer_component(&derivation.layers[1]), Some("tiny/research_and_development"));

        let file = compose_derivation(&library, &derivation).expect("compose");
        let research = file.rules.options.as_ref().and_then(|r| r.research.as_ref()).expect("research on");
        assert_eq!(research.dice_cost, 5);
        assert_eq!(research.success_threshold, 1);
        assert_eq!(research.charts, vec![vec![0, 1, 2, 3, 4, 8]]);
        let destroyer = file.rules.units.additional_properties.get("3").expect("destroyer");
        assert!(
            destroyer
                .abilities
                .iter()
                .any(|a| { matches!(a.ability, crate::domain::api::openapi_gen::UnitAbilityBase::UnitAbilityStatAdjustment(_)) && a.requires_tech == Some(3) })
        );
        file.validate().expect("tiny+research validates");
    }
}
