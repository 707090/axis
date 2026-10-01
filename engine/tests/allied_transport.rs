//! 1942 2e three-step allied transport (rulebook p.19 / p.30).

use axis_engine::action::{MovementError, NextPhaseError};
use axis_engine::domain::api::convert::test::{combat_move, noncombat_move, resolve_combat_kind};
use axis_engine::domain::api::convert::test::{
    unit_stacks_from_wire, unit_stacks_single, wire_load, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload,
};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Power, Territory};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::state::GameState;
use axis_engine::domain::state::test::begin_as_power;
use axis_engine::random::test::TestCombatRng;
use std::collections::BTreeMap;

const GREEN: u16 = 2;

fn power_green(starting_ipc: u16) -> Power {
    // Same alliance as Red (Axis) — ally transport owner.
    Power::new(AXIS, starting_ipc)
}

/// Red shore + shared sea + Green beach + second sea + Blue (enemy) beach.
fn allied_transport_config() -> GameConfig {
    GameConfigBuilder::new("allied-transport")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), power_green(20)),
        ]))
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::land(1, GREEN),
            Territory::sea(),
            Territory::land(1, BLUE),
        ])
        .edges([(0u16, 1u16), (1u16, 2u16), (1u16, 3u16), (3u16, 2u16), (3u16, 4u16), (1u16, 4u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 1)),
            (1u16, wire_stack_carrier(GREEN, 1u16, Vec::new())),
            (2u16, wire_stack_new(GREEN, 0u16, 1)),
        ])
        .expect_build("allied transport ruleset")
}

#[test]
fn cargo_owner_loads_onto_ally_transport_without_moving_it() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(0)).is_empty(), "infantry leave the land");
    let transport = &state.board.stacks_in(TerritoryId::new(1))[0];
    assert_eq!(transport.power.id, PowerId::new(GREEN));
    assert!(!transport.moved, "ally Load-only must not mark the transport moved");
    let hold = transport.abilities.cargo.as_ref().expect("hold");
    assert_eq!(hold.len(), 1);
    assert_eq!(hold[0].power.id, PowerId::new(RED));
    assert_eq!(hold[0].unit.id, UnitId::new(0));
    assert_eq!(hold[0].count, 1);
}

#[test]
fn transport_owner_travels_with_guest_cargo() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    begin_as_power(&mut state, &catalogs, GREEN);
    state.phase = TurnPhase::NoncombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_travel(3u16)],
                wire_stack_carrier(GREEN, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )]),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(1)).is_empty());
    let transport = &state.board.stacks_in(TerritoryId::new(3))[0];
    assert_eq!(transport.power.id, PowerId::new(GREEN));
    let hold = transport.abilities.cargo.as_ref().expect("hold");
    assert_eq!(hold.len(), 1);
    assert_eq!(hold[0].power.id, PowerId::new(RED));
}

#[test]
fn cargo_owner_noncombat_unloads_only_own_cargo() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    begin_as_power(&mut state, &catalogs, GREEN);
    state.phase = TurnPhase::NoncombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_travel(3u16)],
                wire_stack_carrier(GREEN, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )]),
            &mut rng,
        )
        .unwrap();

    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                3u16,
                [wire_unload(2u16)],
                wire_stack_carrier(GREEN, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )]),
            &mut rng,
        )
        .unwrap();

    let beach = state.board.stacks_in(TerritoryId::new(2));
    assert!(beach.iter().any(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(0) && s.count == 1));
    let transport = &state.board.stacks_in(TerritoryId::new(3))[0];
    assert_eq!(transport.power.id, PowerId::new(GREEN));
    assert!(transport.abilities.cargo.as_ref().is_some_and(|c| c.is_empty()));
}

#[test]
fn transport_owner_amphibious_unloads_only_own_units() {
    let mut rng = TestCombatRng::new();
    let game_config = GameConfigBuilder::new("allied-amphibious-partial")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), power_green(20)),
        ]))
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, GREEN), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (
                1u16,
                wire_stack_carrier(
                    GREEN,
                    1u16,
                    unit_stacks_from_wire([wire_stack_new(RED, 0u16, 1), wire_stack_new(GREEN, 0u16, 1)]),
                ),
            ),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ])
        .expect_build("allied amphibious partial");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, GREEN);
    state.phase = TurnPhase::CombatMove;

    // Preloaded Green infantry is already aboard; unload it (and any Green loaded this path — none).
    // Red guest cargo must stay aboard (p.30).
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_unload(2u16)],
                wire_stack_carrier(
                    GREEN,
                    1u16,
                    unit_stacks_from_wire([wire_stack_new(RED, 0u16, 1), wire_stack_new(GREEN, 0u16, 1)]),
                ),
            )]),
            &mut rng,
        )
        .unwrap();

    assert!(
        state.board.stacks_in_beaches(TerritoryId::new(2)).is_empty(),
        "combat unload defers beaches until land-battle start"
    );
    let transport = &state.board.stacks_in(TerritoryId::new(1))[0];
    let hold = transport.abilities.cargo.as_ref().expect("hold");
    assert_eq!(hold.len(), 2, "own and guest cargo stay aboard during Combat Move");
    assert_eq!(state.turn_history.combat_unloads.len(), 1);

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(TerritoryId::new(2), BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();

    let beaches = state.board.stacks_in_beaches(TerritoryId::new(2));
    assert_eq!(beaches.iter().map(|s| s.count).sum::<u16>(), 1);
    assert_eq!(beaches[0].power.id, PowerId::new(GREEN));
    let transport = &state.board.stacks_in(TerritoryId::new(1))[0];
    let hold = transport.abilities.cargo.as_ref().expect("hold");
    assert_eq!(hold.len(), 1);
    assert_eq!(hold[0].power.id, PowerId::new(RED));
}

#[test]
fn transport_owner_cannot_noncombat_unload_guest_cargo() {
    let mut rng = TestCombatRng::new();
    let game_config = GameConfigBuilder::new("owner-cannot-unload-guest")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), power_green(20)),
        ]))
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, GREEN)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([(1u16, wire_stack_carrier(GREEN, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))))])
        .expect_build("owner cannot unload guest");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, GREEN);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_unload(2u16)],
                wire_stack_carrier(GREEN, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::MovementError(MovementError::ForeignCargo)));
}

#[test]
fn cannot_load_enemy_infantry_onto_own_or_ally_transport() {
    let mut rng = TestCombatRng::new();
    let game_config = GameConfigBuilder::new("enemy-cargo-load")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), power_green(20)),
        ]))
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, BLUE), Territory::sea(), Territory::land(1, RED)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(BLUE, 0u16, 1)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (1u16, wire_stack_carrier(GREEN, 1u16, Vec::new())),
        ])
        .expect_build("enemy cargo load");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    let own_err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(BLUE, 0u16, 1))],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(own_err, NextPhaseError::MovementError(MovementError::ForeignCargo)));

    let ally_err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(BLUE, 0u16, 1))],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(ally_err, NextPhaseError::MovementError(MovementError::ForeignCargo)));
}

#[test]
fn cargo_owner_cannot_travel_ally_transport() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_travel(3u16)],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::ForeignStack { unit }) if unit == UnitId::new(1)
    ));
}

#[test]
fn cannot_travel_foreign_land_stack() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    // Green infantry on Green Beach — Red must not relocate it.
    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(2u16, [wire_travel(0u16)], wire_stack_new(GREEN, 0u16, 1))]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::ForeignStack { unit }) if unit == UnitId::new(0)
    ));
}

#[test]
fn cargo_owner_cannot_load_and_travel_ally_transport() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_travel(3u16)],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::MovementError(MovementError::NotCarrierOwner)));
}

#[test]
fn cargo_owner_cannot_load_and_unload_ally_transport_same_turn() {
    let mut rng = TestCombatRng::new();
    let game_config = allied_transport_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    begin_as_power(&mut state, &catalogs, RED);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(GREEN, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::MovementError(MovementError::AllyCarrierSameTurnLoadUnload)));
}
