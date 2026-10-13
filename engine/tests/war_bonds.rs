//! Chart-1 War Bonds Collect Income bonus (G40 optional R&D).

use std::collections::BTreeSet;

use axis_engine::domain::api::convert::test::{empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{Catalogs, PowerId, Resolve};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::state::GameState;
use axis_engine::domain::tech::ids;
use axis_engine::random::test::TestGameRng;

/// Sum of `ipc_value` for territories controlled by `power`.
fn territory_income(state: &GameState, power: PowerId) -> u16 {
    state.control.iter().filter(|(_, owner)| **owner == power).map(|(territory, _)| territory.resolve(&state.catalogs).ipc_value).sum()
}

fn finish_empty_turn(state: &mut GameState, catalogs: &Catalogs, ruleset: &Ruleset, rng: &mut TestGameRng) {
    let optional = GameConfigOptionalRules::default();
    state.play_wire(catalogs, ruleset, &optional, &empty_purchase(), rng).unwrap();
    state.play_wire(catalogs, ruleset, &optional, &empty_combat_move(), rng).unwrap();
    state.play_wire(catalogs, ruleset, &optional, &empty_noncombat_move(), rng).unwrap();
    state.play_wire(catalogs, ruleset, &optional, &empty_mobilization(), rng).unwrap();
}

#[test]
fn war_bonds_adds_forced_die_to_collect_income() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    let red = PowerId::new(RED);
    let territory = territory_income(&state, red);
    assert_eq!(territory, 3, "example_tiny Red owns Eastland (3 IPC)");
    let before = state.ipc_of(red);

    state.techs.insert(red, BTreeSet::from([ids::WAR_BONDS]));
    let face = 5u16;
    rng.constant(u8::try_from(face).unwrap());
    finish_empty_turn(&mut state, &catalogs, &ruleset, &mut rng);

    assert_eq!(state.current_power().id, PowerId::new(BLUE));
    assert_eq!(state.phase, TurnPhase::Purchase);
    assert_eq!(state.ipc_of(red), before.saturating_add(territory).saturating_add(face));
}

#[test]
fn without_war_bonds_income_is_territory_sum_only() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    let red = PowerId::new(RED);
    let territory = territory_income(&state, red);
    let before = state.ipc_of(red);

    // Forced faces must not affect income when War Bonds is not owned.
    rng.constant(6);
    finish_empty_turn(&mut state, &catalogs, &ruleset, &mut rng);

    assert_eq!(state.ipc_of(red), before.saturating_add(territory));
    assert_ne!(state.ipc_of(red), before.saturating_add(territory).saturating_add(6));
}
