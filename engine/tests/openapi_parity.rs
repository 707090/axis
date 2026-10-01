//! OpenAPI wire action resolve and GameState encoding checks.

use axis_engine::action::PhaseAction;
use axis_engine::domain::api::convert::test::{
    combat_move, mobilization_on, press, purchase_stacks, resolve_combat, retreat, select_aaa_casualty, select_bombard_casualty, select_bombardment,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use axis_engine::domain::api::convert::{
    ConvertError, TerritoryKeyContext, game_state_from_openapi, game_state_to_openapi, phase_action_from_openapi, turn_history_from_openapi,
};
use axis_engine::domain::api::openapi_gen;
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::purchases::Purchases;
use axis_engine::domain::stack::UnitStack;
use axis_engine::domain::stack::UnitStacks;
use axis_engine::domain::stack::test::combat_unload_announce;
use axis_engine::domain::state::GameState;
use axis_engine::domain::turn_history::TurnHistory;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn purchase_action_resolves() {
    let game_config = GameConfig::example_tiny();
    let wire = purchase_stacks([wire_stack_new(0u16, 0u16, 2), wire_stack_new(0u16, 1u16, 1)]);
    let action = phase_action_from_openapi(&game_config.try_catalogs().expect("validated"), &game_config.ruleset(), &wire).unwrap();
    assert!(matches!(action, PhaseAction::Purchase(_)));
}

#[test]
fn combat_and_decision_actions_resolve() {
    let game_config = GameConfig::example_tiny();
    let cases = [
        resolve_combat(TerritoryId::new(0)),
        select_bombardment(Vec::new()),
        select_bombard_casualty(0u16, 1u16, 2),
        select_aaa_casualty(0u16, 1u16, 2),
        press(),
        retreat(TerritoryId::new(1)),
        combat_move(Vec::new()),
        mobilization_on(TerritoryId::new(0), unit_stacks_single(wire_stack_new(0u16, UnitId::new(0), 2))),
    ];
    for wire in cases {
        phase_action_from_openapi(&game_config.try_catalogs().expect("validated"), &game_config.ruleset(), &wire).expect("wire resolves");
    }
}

#[test]
fn invalid_mobilization_territory_key_is_rejected() {
    let game_config = GameConfig::example_tiny();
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
    let err = phase_action_from_openapi(&game_config.try_catalogs().expect("validated"), &game_config.ruleset(), &wire).unwrap_err();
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
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
    state.control = BTreeMap::new();
    state.control.insert(
        TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0))),
        PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(0))),
    );
    state.control.insert(
        TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(2))),
        PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(1))),
    );
    state.phase = TurnPhase::Purchase;
    state.pending_purchases = Purchases {
        units: UnitStacks::from_wire(&catalogs, &unit_stacks_single(wire_stack_new(0u16, 1u16, 3))).unwrap(),
        ..Purchases::new()
    };

    let openapi = game_state_to_openapi(&catalogs, &state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
    assert!(!openapi.control.additional_properties.contains_key("1"));
    assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
    assert_eq!(openapi.pending_purchases.units.len(), 1);
    assert!(openapi.active_battle.is_none());
    // turn_history keeps the begin-turn snapshot from from_game_config, not the mutated control map.
    assert!(!openapi.turn_history.control_at_turn_start.additional_properties.is_empty());
    assert!(openapi.turn_history.combat_unloads.is_empty());
    assert!(openapi.turn_history.combat_attack_sources.additional_properties.is_empty());
}

#[test]
fn turn_history_wire_round_trips() {
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));
    let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(1)));
    let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(2)));
    let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(0)));
    let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(1)));

    let mut control = BTreeMap::new();
    control.insert(east, red);
    control.insert(west, blue);

    let mut sources = BTreeMap::new();
    sources.insert(west.id, BTreeSet::from([east.id, sea.id]));

    let transport = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(2)));
    let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
    let unload = combat_unload_announce(sea, west, red, transport, UnitStack::new(red, infantry, 2));
    let history = TurnHistory {
        control_at_turn_start: control,
        sea_friendly_at_turn_start: BTreeSet::from([sea.id]),
        combat_unloads: vec![unload.clone()],
        materialized_combat_unload_lands: BTreeSet::new(),
        combat_attack_sources: sources,
        concluded_combats: BTreeSet::from([sea.id]),
        disengaged_territories: BTreeSet::new(),
    };
    let wire = game_state_to_openapi(&catalogs, &{
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        state.turn_history = history.clone();
        state
    })
    .unwrap()
    .turn_history;

    assert_eq!(wire.combat_unloads.len(), 1);
    assert_eq!(wire.combat_unloads[0].origin, sea.id.get());
    assert_eq!(wire.combat_unloads[0].path.len(), 1);
    assert_eq!(wire.sea_friendly_at_turn_start, vec![sea.id.get()]);
    assert_eq!(
        wire.combat_attack_sources.additional_properties.get(&west.id.get().to_string()),
        Some(&vec![east.id.get(), sea.id.get()])
    );
    assert_eq!(wire.concluded_combats, vec![sea.id.get()]);

    let restored = turn_history_from_openapi(&catalogs, &wire).unwrap();
    assert_eq!(restored, history);
}

#[test]
fn turn_history_rejects_unknown_control_territory_key() {
    let game_config = GameConfig::example_tiny();
    let wire = openapi_gen::TurnHistory {
        control_at_turn_start: openapi_gen::TurnHistoryControlAtTurnStart {
            additional_properties: BTreeMap::from([("nope".to_string(), 0u16)]),
        },
        sea_friendly_at_turn_start: Vec::new(),
        combat_unloads: Vec::new(),
        materialized_combat_unload_lands: Vec::new(),
        combat_attack_sources: openapi_gen::TurnHistoryCombatAttackSources {
            additional_properties: BTreeMap::new(),
        },
        concluded_combats: Vec::new(),
        disengaged_territories: Vec::new(),
    };
    let err = turn_history_from_openapi(&game_config.try_catalogs().expect("validated"), &wire).unwrap_err();
    assert!(matches!(
        err,
        ConvertError::InvalidTerritoryKey {
            context: TerritoryKeyContext::TurnHistoryControl,
            ..
        }
    ));
}

#[test]
fn game_state_wire_round_trips() {
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
    state.phase = TurnPhase::CombatSelectBattle;
    state.pending_purchases = Purchases {
        units: UnitStacks::from_wire(&catalogs, &unit_stacks_single(wire_stack_new(0u16, 0u16, 1))).unwrap(),
        ..Purchases::new()
    };

    let wire = game_state_to_openapi(&catalogs, &state).unwrap();
    let restored = game_state_from_openapi(&catalogs, &wire).unwrap();
    assert_eq!(restored, state);
    assert_eq!(
        restored.pending_battles(&game_config.ruleset().board),
        state.pending_battles(&game_config.ruleset().board)
    );
}

#[test]
fn game_state_from_openapi_rejects_bad_ipc_len() {
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let state = GameState::from_game_config(&catalogs, &game_config.ruleset());
    let mut wire = game_state_to_openapi(&catalogs, &state).unwrap();
    wire.ipc.push(1);
    let err = game_state_from_openapi(&catalogs, &wire).unwrap_err();
    assert!(matches!(err, ConvertError::InvalidWire(_)));
}

#[test]
fn tiny_ruleset_json_deserializes_as_openapi_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test_config/tiny.json");
    let json = std::fs::read_to_string(&path).unwrap();
    let file: openapi_gen::GameConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(file.ruleset.name, "tiny");
    assert_eq!(file.catalogs.alliances.additional_properties.len(), 2);
    assert_eq!(file.catalogs.powers.additional_properties.len(), 2);
    assert_eq!(file.catalogs.units.additional_properties.len(), 4);
    assert_eq!(file.catalogs.territories.additional_properties.len(), 3);
    assert_eq!(file.ruleset.unit_setup.additional_properties.len(), 3);
    let stack_count: usize = file.ruleset.unit_setup.additional_properties.values().map(|stacks| stacks.len()).sum();
    assert_eq!(stack_count, 4);
}
