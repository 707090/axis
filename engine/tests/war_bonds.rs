//! Chart-1 War Bonds Collect Income bonus (G40 optional R&D).

use std::collections::BTreeSet;

use axis_engine::domain::api::convert::test::{empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, Resolve};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::rules::Rules;
use axis_engine::domain::state::GameState;
use axis_engine::domain::tech::ids;
use axis_engine::random::test::TestGameRng;

/// Sum of `ipc_value` for territories controlled by `power`.
fn territory_income(state: &GameState, power: PowerId) -> u16 {
    state.control.iter().filter(|(_, owner)| **owner == power).map(|(territory, _)| territory.resolve(&state.rules).ipc_value).sum()
}

fn finish_empty_turn(state: &mut GameState, rules: &Rules, rng: &mut TestGameRng) {
    state.play_wire(rules, &empty_purchase(), rng).unwrap();
    state.play_wire(rules, &empty_combat_move(), rng).unwrap();
    state.play_wire(rules, &empty_noncombat_move(), rng).unwrap();
    state.play_wire(rules, &empty_mobilization(), rng).unwrap();
}

#[test]
fn war_bonds_adds_forced_die_to_collect_income() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

    let red = PowerId::new(RED);
    let territory = territory_income(&state, red);
    assert_eq!(territory, 3, "example_tiny Red owns Eastland (3 IPC)");
    let before = state.ipc_of(red);

    state.techs.insert(red, BTreeSet::from([ids::WAR_BONDS]));
    let face = 5u16;
    rng.constant(u8::try_from(face).unwrap());
    finish_empty_turn(&mut state, &rules, &mut rng);

    assert_eq!(state.current_power().id, PowerId::new(BLUE));
    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(state.ipc_of(red), before.saturating_add(territory).saturating_add(face));
}

#[test]
fn without_war_bonds_income_is_territory_sum_only() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

    let red = PowerId::new(RED);
    let territory = territory_income(&state, red);
    let before = state.ipc_of(red);

    // Forced faces must not affect income when War Bonds is not owned.
    rng.constant(6);
    finish_empty_turn(&mut state, &rules, &mut rng);

    assert_eq!(state.ipc_of(red), before.saturating_add(territory));
    assert_ne!(state.ipc_of(red), before.saturating_add(territory).saturating_add(6));
}
