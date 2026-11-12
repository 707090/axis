//! OpenAPI wire action resolve and GameState encoding checks.

use axis_engine::action::PhaseAction;
use axis_engine::domain::api::convert::test::{
    combat_move, mobilization_on, press, purchase_stacks, resign, resolve_combat, retreat, select_aaa_casualty, select_bombard_casualty, select_bombardment,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, unload_tail_move, wire_stack_carrier, wire_stack_new};
use axis_engine::domain::api::convert::{
    ConvertError, TerritoryKeyContext, game_state_from_openapi, game_state_to_openapi, phase_action_from_openapi, turn_history_from_openapi,
};
use axis_engine::domain::api::openapi_gen;
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::catalog::{CatalogResolved, PowerId, Resolve, TerritoryId, UnitId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::purchases::Purchases;
use axis_engine::domain::stack::{UnitMoves, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::domain::turn_history::TurnHistory;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn purchase_action_resolves() {
    let game_config = GameConfig::example_tiny();
    let wire = purchase_stacks([wire_stack_new(0u16, 0u16, 2), wire_stack_new(0u16, 1u16, 1)]);
    let action = phase_action_from_openapi(&game_config.try_rules().expect("validated"), &wire).unwrap();
    assert!(matches!(action, PhaseAction::Purchase(_)));
}

#[test]
fn resign_action_resolves() {
    let game_config = GameConfig::example_tiny();
    let action = phase_action_from_openapi(&game_config.try_rules().expect("validated"), &resign()).unwrap();
    assert_eq!(action, PhaseAction::Resign);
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
        phase_action_from_openapi(&game_config.try_rules().expect("validated"), &wire).expect("wire resolves");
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
    let err = phase_action_from_openapi(&game_config.try_rules().expect("validated"), &wire).unwrap_err();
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
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.control = BTreeMap::new();
    state.control.insert(TerritoryId::new(0), PowerId::from_index(0));
    state.control.insert(TerritoryId::new(2), PowerId::from_index(1));
    state.phase = TurnPhase::Purchase;
    state.mobilization_zone = Purchases {
        units: UnitStacks::from_wire(&rules, &unit_stacks_single(wire_stack_new(0u16, 1u16, 3))).unwrap(),
        ..Purchases::new()
    };

    let openapi = game_state_to_openapi(&rules, &state).unwrap();
    assert_eq!(openapi.current_power, 0);
    assert_eq!(openapi.control.additional_properties.get("0"), Some(&0));
    assert!(!openapi.control.additional_properties.contains_key("1"));
    assert_eq!(openapi.control.additional_properties.get("2"), Some(&1));
    assert_eq!(openapi.mobilization_zone.units.len(), 1);
    assert!(openapi.active_battle.is_none());
    // turn_history keeps the begin-turn snapshot from from_game_config, not the mutated control map.
    assert!(!openapi.turn_history.control_at_turn_start.additional_properties.is_empty());
    assert!(openapi.turn_history.combat_unloads.moves.is_empty());
    assert!(openapi.turn_history.combat_attack_sources.additional_properties.is_empty());
}

#[test]
fn turn_history_wire_round_trips() {
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let east = TerritoryId::new(0).resolve(&rules).clone();
    let west = TerritoryId::new(1).resolve(&rules).clone();
    let sea = TerritoryId::new(2).resolve(&rules).clone();
    let red = *PowerId::from_index(0).resolve(&rules);
    let blue = *PowerId::from_index(1).resolve(&rules);

    let mut control = BTreeMap::new();
    control.insert(east.id, red.id);
    control.insert(west.id, blue.id);

    let mut sources = BTreeMap::new();
    sources.insert(west.id, BTreeSet::from([east.id, sea.id]));

    // A transport (unit id 2 in `example_tiny`) carrying 2 infantry, resting at `sea` as combat
    // begins, unloading into `west` — the abbreviated "tail" move `combat_unloads` now stores.
    let carrier = wire_stack_carrier(red.id, UnitId::new(2), unit_stacks_single(wire_stack_new(red.id, UnitId::new(0), 2)));
    let tail = unload_tail_move(&rules, sea.id, west.id, carrier);

    let history = TurnHistory {
        control_at_turn_start: control,
        sea_friendly_at_turn_start: BTreeSet::from([sea.id]),
        combat_unloads: UnitMoves::new(vec![tail]),
        combat_attack_sources: sources,
        concluded_combats: BTreeSet::from([sea.id]),
        disengaged_territories: BTreeSet::new(),
        rockets_resolved: BTreeSet::new(),
    };
    let wire = game_state_to_openapi(&rules, &{
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.turn_history = history.clone();
        state
    })
    .unwrap()
    .turn_history;

    assert_eq!(wire.combat_unloads.moves.len(), 1);
    assert_eq!(wire.combat_unloads.moves[0].origin, sea.id.get());
    assert_eq!(wire.sea_friendly_at_turn_start, vec![sea.id.get()]);
    assert_eq!(
        wire.combat_attack_sources.additional_properties.get(&west.id.get().to_string()),
        Some(&vec![east.id.get(), sea.id.get()])
    );
    assert_eq!(wire.concluded_combats, vec![sea.id.get()]);

    let restored = turn_history_from_openapi(&rules, &wire).unwrap();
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
        combat_unloads: openapi_gen::UnitMoves { moves: Vec::new() },
        combat_attack_sources: openapi_gen::TurnHistoryCombatAttackSources {
            additional_properties: BTreeMap::new(),
        },
        concluded_combats: Vec::new(),
        disengaged_territories: Vec::new(),
        rockets_resolved: Vec::new(),
    };
    let err = turn_history_from_openapi(&game_config.try_rules().expect("validated"), &wire).unwrap_err();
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
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatSelectBattle;
    state.mobilization_zone = Purchases {
        units: UnitStacks::from_wire(&rules, &unit_stacks_single(wire_stack_new(0u16, 0u16, 1))).unwrap(),
        ..Purchases::new()
    };

    let wire = game_state_to_openapi(&rules, &state).unwrap();
    let restored = game_state_from_openapi(&rules, &wire).unwrap();
    assert_eq!(restored, state);
    assert_eq!(restored.pending_battles(), state.pending_battles());
}

#[test]
fn game_state_from_openapi_rejects_missing_ipc_power() {
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let state = GameState::from_game_config(rules.clone(), &game_config.setup);
    let mut wire = game_state_to_openapi(&rules, &state).unwrap();
    let removed = wire.ipc.additional_properties.pop_first();
    assert!(removed.is_some(), "tiny has ipc entries to remove");
    let err = game_state_from_openapi(&rules, &wire).unwrap_err();
    assert!(matches!(err, ConvertError::InvalidWire(_)));
}

#[test]
fn game_state_ipc_wire_is_power_keyed_object() {
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let state = GameState::from_game_config(rules.clone(), &game_config.setup);
    let wire = game_state_to_openapi(&rules, &state).unwrap();
    let json = serde_json::to_value(&wire).unwrap();
    let ipc = json.get("ipc").expect("ipc field");
    assert!(ipc.is_object(), "ipc must serialize as a JSON object, got {ipc}");
    assert_eq!(ipc.as_object().unwrap().len(), rules.iter_powers().count());
    for power_id in rules.iter_powers() {
        let key = power_id.get().to_string();
        let wallet = ipc.get(&key).unwrap_or_else(|| panic!("missing ipc key {key}"));
        assert_eq!(wallet.as_u64().unwrap() as u16, state.ipc_of(power_id));
    }
}

#[test]
fn tiny_ruleset_json_deserializes_as_openapi_file() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../test_config/tiny.json");
    let json = std::fs::read_to_string(path).expect("read tiny.json");
    let file: openapi_gen::GameConfig = serde_json::from_str(&json).expect("deserialize tiny.json");
    assert_eq!(file.name, "tiny");
    assert_eq!(file.rules.alliances.additional_properties.len(), 2);
    assert_eq!(file.rules.powers.additional_properties.len(), 2);
    assert_eq!(file.rules.units.additional_properties.len(), 6);
    assert_eq!(file.rules.techs.additional_properties.len(), 7);
    assert_eq!(file.rules.board.territories.additional_properties.len(), 3);
    assert_eq!(file.setup.units.additional_properties.len(), 3);
    let stack_count: usize = file.setup.units.additional_properties.values().map(|stacks| stacks.len()).sum();
    assert_eq!(stack_count, 4);
    let rules = file.try_rules().expect("project rules");
    assert_eq!(rules.board.territory_count(), 3);
}
