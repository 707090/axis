//! OpenAPI wire action resolve and GameState encoding checks.

use axis::api_convert::game_state_to_openapi;
use axis::openapi_gen;
use axis::test_support::{
    combat_move, mobilization, press, purchase, resolve_combat, retreat, select_aaa_casualties,
};
use axis::{
    GameState, PhaseAction, Ruleset, TerritoryId, TurnPhase, UnitId, UnitMovementIds, UnitStackIds,
    UnitStacksIds,
};
use std::collections::BTreeMap;

#[test]
fn purchase_action_resolves() {
    let ruleset = Ruleset::example_tiny();
    let wire = purchase(UnitStacksIds::from_vec(vec![
        UnitStackIds::new(0u16, 0u16, 2),
        UnitStackIds::new(0u16, 1u16, 1),
    ]));
    let action = PhaseAction::resolve(&ruleset, &wire).unwrap();
    assert!(matches!(action, PhaseAction::Purchase(_)));
}

#[test]
fn combat_and_decision_actions_resolve() {
    let ruleset = Ruleset::example_tiny();
    let cases = [
        resolve_combat(TerritoryId::new(0)),
        select_aaa_casualties(UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 2))),
        press(UnitStacksIds::new()),
        retreat(UnitStacksIds::new(), TerritoryId::new(1)),
        combat_move(UnitMovementIds::default()),
        mobilization(BTreeMap::from([(
            TerritoryId::new(0),
            UnitStacksIds::single(UnitStackIds::new(0u16, UnitId::new(0), 2)),
        )])),
    ];
    for wire in cases {
        PhaseAction::resolve(&ruleset, &wire).expect("wire resolves");
    }
}

#[test]
fn invalid_mobilization_territory_key_is_rejected() {
    let ruleset = Ruleset::example_tiny();
    let mut additional_properties = BTreeMap::new();
    additional_properties.insert("not-a-number".to_string(), Box::new(Vec::new()));
    let wire =
        openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
            placements: openapi_gen::MobilizationActionPlacements {
                additional_properties,
            },
        });
    let err = PhaseAction::resolve(&ruleset, &wire).unwrap_err();
    assert!(matches!(err, axis::NextPhaseError::InvalidWire(_)));
}

#[test]
fn game_state_with_null_control_converts_to_openapi() {
    let ruleset = Ruleset::example_tiny();
    let mut state = GameState::from_ruleset_with_seed(&ruleset, 42);
    state.control = vec![Some(&ruleset.powers[0]), None, Some(&ruleset.powers[1])];
    state.phase = TurnPhase::Purchase;
    state.pending_purchases = ruleset
        .resolve_stacks(&UnitStacksIds::single(UnitStackIds::new(0u16, 1u16, 3)))
        .unwrap();

    let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.rng_seed, 42u64);
    assert_eq!(openapi.control, vec![Some(0), None, Some(1)]);
    assert_eq!(openapi.pending_purchases.len(), 1);
    assert!(openapi.active_battle.is_none());
}

#[test]
fn tiny_ruleset_json_deserializes_as_openapi_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/tiny.json");
    let json = std::fs::read_to_string(&path).unwrap();
    let file: openapi_gen::RulesetFile = serde_json::from_str(&json).unwrap();
    assert_eq!(file.name, "tiny");
    assert_eq!(file.alliances.len(), 2);
    assert_eq!(file.powers.len(), 2);
    assert_eq!(file.units.len(), 3);
    assert_eq!(file.territories.len(), 3);
    assert_eq!(file.setup.len(), 4);
}

#[test]
fn aa_1942_ruleset_json_deserializes_as_openapi_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
    let json = std::fs::read_to_string(&path).unwrap();
    let file: openapi_gen::RulesetFile = serde_json::from_str(&json).unwrap();
    assert_eq!(file.name, "Axis & Allies 1942 Second Edition");
    assert_eq!(file.powers.len(), 5);
    assert_eq!(file.units.len(), 12);
    assert_eq!(file.territories.len(), 161);
    assert!(file.geometry.is_some());
}
