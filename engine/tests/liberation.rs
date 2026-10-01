//! Liberation vs conquest of land territories (1942 2e p.19).

use axis_engine::action::combat::decision::capture_territory;
use axis_engine::domain::api::convert::test::{combat_move, empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::convert::test::{wire_move_new, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Power, Territory, TerritoryTrait};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::state::GameState;
use axis_engine::domain::state::test::begin_as_power;
use axis_engine::random::test::TestCombatRng;
use std::collections::BTreeMap;

const GERMANY: u16 = 0;
const UK: u16 = 1;
const SOVIET: u16 = 2;

const MOSCOW: u16 = 0;
const UKRAINE: u16 = 1;
const BRITAIN: u16 = 2;

const TANK: u16 = 1;

fn power_soviet(starting_ipc: u16) -> Power {
    Power::new(ALLIES, starting_ipc)
}

fn powers_germany_uk_soviet() -> BTreeMap<PowerId, Power> {
    BTreeMap::from([
        (PowerId::new(GERMANY), power_red(20)),
        (PowerId::new(UK), power_blue(20)),
        (PowerId::new(SOVIET), power_soviet(15)),
    ])
}

fn set_control<'a>(state: &mut GameState<'a>, catalogs: &Catalogs<'a>, territory: u16, power: u16) {
    let t = TerritoryDef::expect_from_wire(&catalogs, &TerritoryId::new(territory));
    let p = PowerDef::expect_from_wire(&catalogs, &PowerId::new(power));
    state.control.insert(t, p);
}

fn ipc(state: &GameState<'_>, catalogs: &Catalogs<'_>, power: u16) -> u16 {
    state.ipc_of(PowerDef::expect_from_wire(&catalogs, &PowerId::new(power)))
}

/// Moscow (Soviet capital), Ukraine (Soviet original), Britain (UK home / capital). Britain–Ukraine adjacent.
fn liberation_board(units: Vec<(u16, axis_engine::domain::api::openapi_gen::UnitStack)>) -> GameConfig {
    GameConfigBuilder::new("liberation")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY, &UNIT_TANK])
        .catalog_territories(vec![
            Territory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            Territory::land(3, SOVIET),
            Territory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .edges([(UKRAINE, BRITAIN)])
        .stacks(units)
        .expect_build("liberation ruleset")
}

fn uk_takes_ukraine_trivial<'a>(state: &mut GameState<'a>, catalogs: &Catalogs<'a>, ruleset: &Ruleset<'a>) {
    let mut rng = TestCombatRng::new();
    begin_as_power(state, &catalogs, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([BRITAIN, UKRAINE], wire_stack_new(UK, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn ally_original_capital_free_liberates_to_original_owner() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    set_control(&mut state, &catalogs, UKRAINE, GERMANY);
    let soviet_ipc_before = ipc(&state, &catalogs, SOVIET);
    let uk_ipc_before = ipc(&state, &catalogs, UK);

    uk_takes_ukraine_trivial(&mut state, &catalogs, &ruleset);

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(ipc(&state, &catalogs, SOVIET), soviet_ipc_before);
    assert_eq!(ipc(&state, &catalogs, UK), uk_ipc_before);
}

#[test]
fn ally_original_capital_enemy_held_captures_for_liberator() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    set_control(&mut state, &catalogs, MOSCOW, GERMANY);
    set_control(&mut state, &catalogs, UKRAINE, GERMANY);

    uk_takes_ukraine_trivial(&mut state, &catalogs, &ruleset);

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(UK));
}

#[test]
fn liberating_capital_reverts_friendly_held_originals_without_ipc_theft() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    set_control(&mut state, &catalogs, MOSCOW, GERMANY);
    // Prior "capture instead" while capital was down.
    set_control(&mut state, &catalogs, UKRAINE, UK);
    let germany_ipc = ipc(&state, &catalogs, GERMANY);
    let soviet_ipc = ipc(&state, &catalogs, SOVIET);
    let uk_ipc = ipc(&state, &catalogs, UK);

    begin_as_power(&mut state, &catalogs, UK);
    let moscow = TerritoryDef::expect_from_wire(&catalogs, &TerritoryId::new(MOSCOW));
    let current = state.current_power();
    capture_territory(&mut state.control, &mut state.ipc, current, moscow).unwrap();

    assert_eq!(state.owner(TerritoryId::new(MOSCOW)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(ipc(&state, &catalogs, GERMANY), germany_ipc, "liberator does not take holder IPCs");
    assert_eq!(ipc(&state, &catalogs, SOVIET), soviet_ipc);
    assert_eq!(ipc(&state, &catalogs, UK), uk_ipc);
    let _ = ruleset;
}

#[test]
fn conquering_enemy_capital_steals_ipc() {
    let game_config = liberation_board(vec![]);
    let catalogs = game_config.try_catalogs().expect("validated");
    let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
    assert_eq!(ipc(&state, &catalogs, SOVIET), 15);

    begin_as_power(&mut state, &catalogs, GERMANY);
    let moscow = TerritoryDef::expect_from_wire(&catalogs, &TerritoryId::new(MOSCOW));
    let current = state.current_power();
    capture_territory(&mut state.control, &mut state.ipc, current, moscow).unwrap();

    assert_eq!(state.owner(TerritoryId::new(MOSCOW)).unwrap().id, PowerId::new(GERMANY));
    assert_eq!(ipc(&state, &catalogs, SOVIET), 0);
    assert_eq!(ipc(&state, &catalogs, GERMANY), 35);
    assert!(!state.capital_controlled_by_original_owner(PowerDef::expect_from_wire(&catalogs, &PowerId::new(SOVIET))));
}

#[test]
fn enemy_non_capital_conquest_assigns_current_power() {
    let game_config = GameConfigBuilder::new("enemy-non-capital")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![
            Territory::land(10, GERMANY).with_trait(TerritoryTrait::Capital),
            Territory::land(6, GERMANY),
            Territory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .edges([(1u16, 2u16)])
        .stacks([(2u16, wire_stack_new(UK, INFANTRY, 1))])
        .expect_build("enemy-non-capital");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    let mut rng = TestCombatRng::new();
    begin_as_power(&mut state, &catalogs, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([2u16, 1u16], wire_stack_new(UK, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.owner(TerritoryId::new(1)).unwrap().id, PowerId::new(UK));
}

#[test]
fn blitz_intermediate_liberates_ally_original_when_capital_free() {
    let game_config = GameConfigBuilder::new("blitz-liberate")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY, &UNIT_TANK])
        .catalog_territories(vec![
            Territory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            Territory::land(3, SOVIET),
            Territory::land(8, UK).with_trait(TerritoryTrait::Capital),
            Territory::land(2, UK),
        ])
        .edges([(BRITAIN, UKRAINE), (UKRAINE, 3u16)])
        .stacks([(BRITAIN, wire_stack_new(UK, TANK, 1))])
        .expect_build("blitz-liberate");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    set_control(&mut state, &catalogs, UKRAINE, GERMANY);

    let mut rng = TestCombatRng::new();
    begin_as_power(&mut state, &catalogs, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([BRITAIN, UKRAINE, 3u16], wire_stack_new(UK, TANK, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(SOVIET));
}

#[test]
fn blitz_intermediate_captures_ally_original_when_capital_held() {
    let game_config = GameConfigBuilder::new("blitz-capture")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY, &UNIT_TANK])
        .catalog_territories(vec![
            Territory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            Territory::land(3, SOVIET),
            Territory::land(8, UK).with_trait(TerritoryTrait::Capital),
            Territory::land(2, UK),
        ])
        .edges([(BRITAIN, UKRAINE), (UKRAINE, 3u16)])
        .stacks([(BRITAIN, wire_stack_new(UK, TANK, 1))])
        .expect_build("blitz-capture");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    set_control(&mut state, &catalogs, MOSCOW, GERMANY);
    set_control(&mut state, &catalogs, UKRAINE, GERMANY);

    let mut rng = TestCombatRng::new();
    begin_as_power(&mut state, &catalogs, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([BRITAIN, UKRAINE, 3u16], wire_stack_new(UK, TANK, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(UK));
}

#[test]
fn capital_held_skips_purchase_mobilization_and_income() {
    let mut rng = TestCombatRng::new();
    let game_config = GameConfigBuilder::new("capital-held-skip")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![
            Territory::land(10, GERMANY).with_trait(TerritoryTrait::Capital),
            Territory::land(6, GERMANY),
            Territory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .stacks([(1u16, wire_stack_new(GERMANY, INFANTRY, 1)), (2u16, wire_stack_new(UK, INFANTRY, 1))])
        .expect_build("capital-held-skip");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    // UK holds Berlin; Germany still controls Western Europe but cannot collect.
    set_control(&mut state, &catalogs, 0, UK);
    assert!(!state.capital_controlled_by_original_owner(PowerDef::expect_from_wire(&catalogs, &PowerId::new(GERMANY))));

    // Finish UK's turn so Germany becomes active with capital held → skip Purchase.
    begin_as_power(&mut state, &catalogs, UK);
    state.phase = TurnPhase::Purchase;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_purchase(), &mut rng).unwrap();
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_mobilization(), &mut rng).unwrap();

    assert_eq!(state.current_power().id, PowerId::new(GERMANY));
    assert_eq!(state.phase, TurnPhase::CombatMove, "capital held skips Purchase");

    let germany_ipc_before = ipc(&state, &catalogs, GERMANY);
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap();

    assert_eq!(state.current_power().id, PowerId::new(UK));
    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(ipc(&state, &catalogs, GERMANY), germany_ipc_before, "no income while capital held");
}
