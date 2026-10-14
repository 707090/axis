//! Liberation vs conquest of land territories (1942 2e p.19).

use axis_engine::action::combat::decision::capture_territory;
use axis_engine::domain::api::convert::test::{combat_move, empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::convert::test::{wire_move_new, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::Options;
use axis_engine::domain::api::openapi_gen::{Power as ApiPower, Territory as ApiTerritory, TerritoryTrait};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, Resolve, TerritoryId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::rules::Rules;
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::state::GameState;
use axis_engine::domain::state::test::begin_as_power;
use axis_engine::domain::tech::ids;
use axis_engine::random::test::TestGameRng;
use std::collections::{BTreeMap, BTreeSet};

const GERMANY: u16 = 0;
const UK: u16 = 1;
const SOVIET: u16 = 2;

const MOSCOW: u16 = 0;
const UKRAINE: u16 = 1;
const BRITAIN: u16 = 2;

const TANK: u16 = 1;

fn power_soviet(starting_ipc: u16) -> ApiPower {
    ApiPower::new(ALLIES, starting_ipc)
}

fn powers_germany_uk_soviet() -> BTreeMap<PowerId, ApiPower> {
    BTreeMap::from([
        (PowerId::new(GERMANY), power_red(20)),
        (PowerId::new(UK), power_blue(20)),
        (PowerId::new(SOVIET), power_soviet(15)),
    ])
}

fn set_control(state: &mut GameState, territory: u16, power: u16) {
    state.control.insert(TerritoryId::new(territory), PowerId::new(power));
}

fn ipc(state: &GameState, _catalogs: &Rules, power: u16) -> u16 {
    state.ipc_of(PowerId::new(power))
}

/// Moscow (Soviet capital), Ukraine (Soviet original), Britain (UK home / capital). Britain–Ukraine adjacent.
fn liberation_board(units: Vec<(u16, axis_engine::domain::api::openapi_gen::UnitStack)>) -> GameConfig {
    GameConfigBuilder::new("liberation")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY, &UNIT_TANK])
        .catalog_territories(vec![
            ApiTerritory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(3, SOVIET),
            ApiTerritory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .edges([(UKRAINE, BRITAIN)])
        .stacks(units)
        .expect_build("liberation ruleset")
}

fn uk_takes_ukraine_trivial<'a>(state: &mut GameState, rules: &Rules) {
    let mut rng = TestGameRng::new();
    begin_as_power(state, &rules, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_new([BRITAIN, UKRAINE], wire_stack_new(UK, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn ally_original_capital_free_liberates_to_original_owner() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    set_control(&mut state, UKRAINE, GERMANY);
    let soviet_ipc_before = ipc(&state, &rules, SOVIET);
    let uk_ipc_before = ipc(&state, &rules, UK);

    uk_takes_ukraine_trivial(&mut state, &rules);

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(ipc(&state, &rules, SOVIET), soviet_ipc_before);
    assert_eq!(ipc(&state, &rules, UK), uk_ipc_before);
}

#[test]
fn ally_original_capital_enemy_held_captures_for_liberator() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    set_control(&mut state, MOSCOW, GERMANY);
    set_control(&mut state, UKRAINE, GERMANY);

    uk_takes_ukraine_trivial(&mut state, &rules);

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(UK));
}

#[test]
fn liberating_capital_reverts_friendly_held_originals_without_ipc_theft() {
    let game_config = liberation_board(vec![(BRITAIN, wire_stack_new(UK, INFANTRY, 1))]);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    set_control(&mut state, MOSCOW, GERMANY);
    // Prior "capture instead" while capital was down.
    set_control(&mut state, UKRAINE, UK);
    let germany_ipc = ipc(&state, &rules, GERMANY);
    let soviet_ipc = ipc(&state, &rules, SOVIET);
    let uk_ipc = ipc(&state, &rules, UK);

    begin_as_power(&mut state, &rules, UK);
    let moscow = TerritoryId::new(MOSCOW).resolve(&rules).clone();
    let current = state.current_power();
    capture_territory(&mut state.control, &mut state.ipc, current, moscow, &rules).unwrap();

    assert_eq!(state.owner(TerritoryId::new(MOSCOW)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(SOVIET));
    assert_eq!(ipc(&state, &rules, GERMANY), germany_ipc, "liberator does not take holder IPCs");
    assert_eq!(ipc(&state, &rules, SOVIET), soviet_ipc);
    assert_eq!(ipc(&state, &rules, UK), uk_ipc);
}

#[test]
fn conquering_enemy_capital_steals_ipc() {
    let game_config = liberation_board(vec![]);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    assert_eq!(ipc(&state, &rules, SOVIET), 15);

    begin_as_power(&mut state, &rules, GERMANY);
    let moscow = TerritoryId::new(MOSCOW).resolve(&rules).clone();
    let current = state.current_power();
    capture_territory(&mut state.control, &mut state.ipc, current, moscow, &rules).unwrap();

    assert_eq!(state.owner(TerritoryId::new(MOSCOW)).unwrap().id, PowerId::new(GERMANY));
    assert_eq!(ipc(&state, &rules, SOVIET), 0);
    assert_eq!(ipc(&state, &rules, GERMANY), 35);
    assert!(!state.capital_controlled_by_original_owner(*PowerId::new(SOVIET).resolve(&rules)));
}

#[test]
fn enemy_non_capital_conquest_assigns_current_power() {
    let game_config = GameConfigBuilder::new("enemy-non-capital")
        .alliances(alliances_axis_allies())
        .powers(powers_germany_uk_soviet())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![
            ApiTerritory::land(10, GERMANY).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(6, GERMANY),
            ApiTerritory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .edges([(1u16, 2u16)])
        .stacks([(2u16, wire_stack_new(UK, INFANTRY, 1))])
        .expect_build("enemy-non-capital");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

    let mut rng = TestGameRng::new();
    begin_as_power(&mut state, &rules, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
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
            ApiTerritory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(3, SOVIET),
            ApiTerritory::land(8, UK).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(2, UK),
        ])
        .edges([(BRITAIN, UKRAINE), (UKRAINE, 3u16)])
        .stacks([(BRITAIN, wire_stack_new(UK, TANK, 1))])
        .expect_build("blitz-liberate");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    set_control(&mut state, UKRAINE, GERMANY);

    let mut rng = TestGameRng::new();
    begin_as_power(&mut state, &rules, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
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
            ApiTerritory::land(8, SOVIET).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(3, SOVIET),
            ApiTerritory::land(8, UK).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(2, UK),
        ])
        .edges([(BRITAIN, UKRAINE), (UKRAINE, 3u16)])
        .stacks([(BRITAIN, wire_stack_new(UK, TANK, 1))])
        .expect_build("blitz-capture");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    set_control(&mut state, MOSCOW, GERMANY);
    set_control(&mut state, UKRAINE, GERMANY);

    let mut rng = TestGameRng::new();
    begin_as_power(&mut state, &rules, UK);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_new([BRITAIN, UKRAINE, 3u16], wire_stack_new(UK, TANK, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.owner(TerritoryId::new(UKRAINE)).unwrap().id, PowerId::new(UK));
}

#[test]
fn capital_held_skips_purchase_mobilization_and_income() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("capital-held-skip")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![
            ApiTerritory::land(10, GERMANY).with_trait(TerritoryTrait::Capital),
            ApiTerritory::land(6, GERMANY),
            ApiTerritory::land(8, UK).with_trait(TerritoryTrait::Capital),
        ])
        .stacks([(1u16, wire_stack_new(GERMANY, INFANTRY, 1)), (2u16, wire_stack_new(UK, INFANTRY, 1))])
        .expect_build("capital-held-skip");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    // UK holds Berlin; Germany still controls Western Europe but cannot collect.
    set_control(&mut state, 0, UK);
    assert!(!state.capital_controlled_by_original_owner(*PowerId::new(GERMANY).resolve(&rules)));

    // Finish UK's turn so Germany becomes active with capital held → skip Purchase.
    begin_as_power(&mut state, &rules, UK);
    state.phase = TurnPhase::Purchase;
    state.play_wire(&rules, &empty_purchase(), &mut rng).unwrap();
    state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(&rules, &empty_noncombat_move(), &mut rng).unwrap();
    state.play_wire(&rules, &empty_mobilization(), &mut rng).unwrap();

    assert_eq!(state.current_power().id, PowerId::new(GERMANY));
    assert_eq!(state.phase, TurnPhase::CombatMove, "capital held skips Purchase");

    // War Bonds must not roll / add IPCs when Collect Income is skipped (capital held).
    state.techs.insert(PowerId::new(GERMANY), BTreeSet::from([ids::WAR_BONDS]));
    rng.constant(6);

    let germany_ipc_before = ipc(&state, &rules, GERMANY);
    state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(&rules, &empty_noncombat_move(), &mut rng).unwrap();

    assert_eq!(state.current_power().id, PowerId::new(UK));
    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(ipc(&state, &rules, GERMANY), germany_ipc_before, "no income (or War Bonds) while capital held");
}
