//! OpenAPI wire action resolve and GameState encoding checks.

use axis_engine::action::{PhaseAction, TurnPhase};
use axis_engine::domain::api::convert::{
    ConvertError, TerritoryKeyContext, game_state_to_openapi, phase_action_from_openapi, unit_stacks_single, wire_stack_new,
};
use axis_engine::domain::api::openapi_gen;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::purchases::Purchases;
use axis_engine::domain::state::GameState;
use axis_engine::test_support::{combat_move, mobilization_on, press, purchase_stacks, resolve_combat, retreat, select_aaa_casualty};
use std::collections::BTreeMap;

#[test]
fn purchase_action_resolves() {
    let loaded = LoadedRuleset::example_tiny();
    let wire = purchase_stacks([wire_stack_new(0u16, 0u16, 2), wire_stack_new(0u16, 1u16, 1)]);
    let action = phase_action_from_openapi(&loaded.catalogs, &loaded.ruleset, &wire).unwrap();
    assert!(matches!(action, PhaseAction::Purchase(_)));
}

#[test]
fn combat_and_decision_actions_resolve() {
    let loaded = LoadedRuleset::example_tiny();
    let cases = [
        resolve_combat(TerritoryId::new(0)),
        select_aaa_casualty(0u16, 1u16, 2),
        press(Vec::new()),
        retreat(Vec::new(), TerritoryId::new(1)),
        combat_move(Vec::new()),
        mobilization_on(TerritoryId::new(0), unit_stacks_single(wire_stack_new(0u16, UnitId::new(0), 2))),
    ];
    for wire in cases {
        phase_action_from_openapi(&loaded.catalogs, &loaded.ruleset, &wire).expect("wire resolves");
    }
}

#[test]
fn invalid_mobilization_territory_key_is_rejected() {
    let loaded = LoadedRuleset::example_tiny();
    let mut additional_properties = BTreeMap::new();
    additional_properties.insert(
        "not-a-number".to_string(),
        openapi_gen::PlacedUnitStacks {
            additional_properties: BTreeMap::new(),
        },
    );
    let wire = openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: openapi_gen::MobilizationActionPlacements { additional_properties },
        structure_placements: openapi_gen::MobilizationActionStructurePlacements {
            additional_properties: BTreeMap::new(),
        },
    });
    let err = phase_action_from_openapi(&loaded.catalogs, &loaded.ruleset, &wire).unwrap_err();
    assert!(matches!(
        err,
        ConvertError::InvalidTerritoryKey {
            key: _,
            context: TerritoryKeyContext::UnitStackPlacements,
        }
    ));
    assert_eq!(err.to_string(), "invalid territory id key `not-a-number` in unit stack placements");
}

#[test]
fn game_state_with_null_control_converts_to_openapi() {
    let loaded = LoadedRuleset::example_tiny();
    let catalogs = &loaded.catalogs;
    let mut state = GameState::from_loaded_with_seed(catalogs, &loaded.ruleset, 42);
    state.control = BTreeMap::new();
    state.control.insert(catalogs.territory_at(TerritoryId::new(0)), catalogs.power_at(PowerId::from_index(0)));
    state.control.insert(catalogs.territory_at(TerritoryId::new(2)), catalogs.power_at(PowerId::from_index(1)));
    state.phase = TurnPhase::Purchase;
    state.pending_purchases = Purchases {
        units: catalogs.resolve_stacks(&unit_stacks_single(wire_stack_new(0u16, 1u16, 3))).unwrap(),
        ..Purchases::new()
    };

    let openapi = game_state_to_openapi(catalogs, &loaded.ruleset.board, &state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.rng_seed, 42u64);
    assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
    assert!(!openapi.control.additional_properties.contains_key("1"));
    assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
    assert_eq!(openapi.pending_purchases.units.len(), 1);
    assert!(openapi.active_battle.is_none());
}

#[test]
fn tiny_ruleset_json_deserializes_as_openapi_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/tiny.json");
    let json = std::fs::read_to_string(&path).unwrap();
    let file: openapi_gen::RulesetFile = serde_json::from_str(&json).unwrap();
    assert_eq!(file.ruleset.name, "tiny");
    assert_eq!(file.catalogs.alliances.len(), 2);
    assert_eq!(file.catalogs.powers.len(), 2);
    assert_eq!(file.catalogs.units.len(), 4);
    assert_eq!(file.catalogs.territories.len(), 3);
    assert_eq!(file.ruleset.unit_setup.additional_properties.len(), 3);
    let stack_count: usize = file.ruleset.unit_setup.additional_properties.values().map(|stacks| stacks.len()).sum();
    assert_eq!(stack_count, 4);
}

#[test]
fn aa_1942_ruleset_json_deserializes_as_openapi_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
    let json = std::fs::read_to_string(&path).unwrap();
    let file: openapi_gen::RulesetFile = serde_json::from_str(&json).unwrap();
    assert_eq!(file.ruleset.name, "Axis & Allies 1942 Second Edition");
    assert_eq!(file.catalogs.powers.len(), 5);
    assert_eq!(file.catalogs.units.len(), 12);
    assert_eq!(file.catalogs.territories.len(), 161);
    assert!(file.ruleset.geometry.is_some());
}
