//! Live vs wire-reconstructed `pending_battles` parity.
//!
//! Encoded `GameState.pending_battles` must match the live derivation, and
//! `game_state_from_openapi` must recompute the same list even when the wire
//! field is cleared (it is derived, not stored).

use axis_engine::action::{BattleKind, PendingBattle, TurnPhase};
use axis_engine::domain::api::convert::{
    game_state_from_openapi, game_state_to_openapi, wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterInclude, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag,
    UnitDomain,
};
use axis_engine::domain::catalog::{Catalogs, TerritoryId};
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::state::GameState;
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{combat_move, combat_move_with_sbr, contested_land_loaded, empty_combat_move, sbr_ruleset, split_bomber_ruleset};

fn wire_pending_to_live(battle: &axis_engine::domain::api::openapi_gen::PendingBattle) -> PendingBattle {
    PendingBattle::new(
        TerritoryId::new(battle.territory),
        match battle.kind {
            axis_engine::domain::api::openapi_gen::BattleKind::Amphibious => BattleKind::Amphibious,
            axis_engine::domain::api::openapi_gen::BattleKind::StrategicBombing => BattleKind::StrategicBombing,
            axis_engine::domain::api::openapi_gen::BattleKind::Regular => BattleKind::Regular,
        },
    )
}

fn assert_pending_battles_parity(catalogs: &Catalogs, ruleset: &Ruleset, state: &GameState<'_>) {
    let live = state.pending_battles(&ruleset.board);
    let wire = game_state_to_openapi(catalogs, &ruleset.board, state).expect("encode");

    let encoded: Vec<PendingBattle> = wire.pending_battles.iter().map(wire_pending_to_live).collect();
    assert_eq!(encoded, live, "encoded pending_battles must match live derivation");

    let mut mangled = wire;
    mangled.pending_battles.clear();
    let restored = game_state_from_openapi(catalogs, &mangled).expect("decode");
    assert_eq!(
        restored.pending_battles(&ruleset.board),
        live,
        "reconstructed state must recompute the same pending_battles"
    );
}

#[test]
fn regular_contested_pending_survives_wire_round_trip() {
    let loaded = contested_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap();

    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(HOME_A, BattleKind::Regular)]);
    assert_pending_battles_parity(catalogs, ruleset, &state);
}

#[test]
fn amphibious_pending_survives_wire_round_trip() {
    let loaded = LoadedRuleset::from_parts(
        "amphibious-parity",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::MoveLoading),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::cargo([CargoLayout {
                        slots: vec![CargoSlot {
                            min: 0,
                            max: 2,
                            filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![0] }),
                        }],
                    }]),
                ],
            ),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::sea("Channel"),
            Territory::land("Blue Beach", 1, BLUE),
        ],
        vec![],
        vec![(0u16, 1u16), (1u16, 2u16)],
        vec![
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("amphibious ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.iter().any(|b| b.territory == TerritoryId::new(1) && b.kind == BattleKind::Amphibious));
    assert_pending_battles_parity(catalogs, ruleset, &state);
}

#[test]
fn sbr_pending_survives_wire_round_trip() {
    let loaded = sbr_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)]
    );
    assert_pending_battles_parity(catalogs, ruleset, &state);
}

#[test]
fn split_sbr_and_regular_pending_survives_wire_round_trip() {
    let loaded = split_bomber_ruleset();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.contains(&PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)));
    assert!(pending.contains(&PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::Regular)));
    assert_pending_battles_parity(catalogs, ruleset, &state);
}

#[test]
fn land_assault_without_combat_unload_is_regular_not_amphibious_after_round_trip() {
    const RED_SHORE: u16 = 0;
    const BLUE_BEACH: u16 = 1;
    const CHANNEL: u16 = 2;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;

    let loaded = LoadedRuleset::from_parts(
        "land-not-amphibious-parity",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
            Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::MoveLoading),
                    UnitAbility::named(UnitAbilityTag::Passive),
                    UnitAbility::cargo([CargoLayout {
                        slots: vec![CargoSlot {
                            min: 0,
                            max: 2,
                            filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude { include: vec![INFANTRY] }),
                        }],
                    }]),
                ],
            ),
        ],
        vec![
            Territory::land("Red Shore", 1, RED),
            Territory::land("Blue Beach", 1, BLUE),
            Territory::sea("Channel"),
        ],
        vec![],
        vec![(RED_SHORE, BLUE_BEACH), (BLUE_BEACH, CHANNEL)],
        vec![
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 2)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2))]),
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.iter().any(|b| b.territory == TerritoryId::new(BLUE_BEACH) && b.kind == BattleKind::Regular));
    assert!(!pending.iter().any(|b| b.kind == BattleKind::Amphibious));
    assert_pending_battles_parity(catalogs, ruleset, &state);
}
