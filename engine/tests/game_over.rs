//! Victory-city game over: a complete round wrapping to catalog power 0 concludes
//! when an alliance meets its own `victory_cities_to_win` threshold.

use axis_engine::action::NextPhaseError;
use axis_engine::domain::Game;
use axis_engine::domain::api::convert::test::{empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::convert::{game_state_from_openapi, game_state_to_openapi};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::TerritoryTrait;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{AllianceId, PowerId};
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::rules::test::GameConfigBuilder;

fn skip_turn(game: &mut Game) {
    game.play_wire(empty_purchase()).unwrap();
    game.play_wire(empty_combat_move()).unwrap();
    game.play_wire(empty_noncombat_move()).unwrap();
    game.play_wire(empty_mobilization()).unwrap();
}

fn uniform_thresholds(threshold: u16) -> [(u16, u16); 2] {
    [(AXIS, threshold), (ALLIES, threshold)]
}

/// Axis owns one VictoryCity (HOME_A); Allies own a non-city (HOME_B).
fn one_vc(threshold: u16) -> GameConfig {
    GameConfigBuilder::new("one-vc")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land_with_trait(2, RED, TerritoryTrait::VictoryCity)
        .land(2, BLUE)
        .edge(HOME_A, HOME_B)
        .unit(&UNIT_INFANTRY)
        .victory_cities_to_win(uniform_thresholds(threshold))
        .expect_build("one-vc")
}

/// Each alliance owns one VictoryCity.
fn tied_vc(threshold: u16) -> GameConfig {
    GameConfigBuilder::new("tied-vc")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land_with_trait(2, RED, TerritoryTrait::VictoryCity)
        .land_with_trait(2, BLUE, TerritoryTrait::VictoryCity)
        .edge(HOME_A, HOME_B)
        .unit(&UNIT_INFANTRY)
        .victory_cities_to_win(uniform_thresholds(threshold))
        .expect_build("tied-vc")
}

/// Allies hold two VictoryCities, Axis holds one.
fn allies_lead_vc(threshold: u16) -> GameConfig {
    GameConfigBuilder::new("allies-lead-vc")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .land_with_trait(2, RED, TerritoryTrait::VictoryCity)
        .land_with_trait(2, BLUE, TerritoryTrait::VictoryCity)
        .land_with_trait(2, BLUE, TerritoryTrait::VictoryCity)
        .edges([(HOME_A, HOME_B), (HOME_B, HOME_C)])
        .unit(&UNIT_INFANTRY)
        .victory_cities_to_win(uniform_thresholds(threshold))
        .expect_build("allies-lead-vc")
}

/// 1942 Standard thresholds (Axis 9 / Allies 10) with the given VictoryCity counts.
fn asymmetric_1942(axis_vcs: u16, allies_vcs: u16) -> GameConfig {
    let mut builder = GameConfigBuilder::new("asymmetric-1942")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .unit(&UNIT_INFANTRY)
        .victory_cities_to_win([(AXIS, 9), (ALLIES, 10)]);
    for _ in 0..axis_vcs {
        builder = builder.land_with_trait(1, RED, TerritoryTrait::VictoryCity);
    }
    for _ in 0..allies_vcs {
        builder = builder.land_with_trait(1, BLUE, TerritoryTrait::VictoryCity);
    }
    builder.expect_build("asymmetric-1942")
}

fn play_full_round(game: &mut Game) {
    skip_turn(game);
    skip_turn(game);
}

#[test]
fn wrap_concludes_for_the_alliance_holding_the_city() {
    let game_config = one_vc(1);
    let mut game = Game::from_game_config(&game_config);
    assert_eq!(game.state.round, 1);

    skip_turn(&mut game);
    assert_eq!(game.state.phase, TurnPhase::Purchase);
    assert_eq!(game.state.current_power().id, PowerId::new(BLUE));
    assert_eq!(game.state.round, 1);

    skip_turn(&mut game);
    assert_eq!(game.state.phase, TurnPhase::GameOver { victor: AllianceId::new(AXIS) });
    assert_eq!(game.state.round, 1, "concluded game keeps the round that just completed");
    assert_eq!(
        game.state.current_power().id,
        PowerId::new(BLUE),
        "current power stays the last power of the completed round"
    );
}

#[test]
fn impossible_threshold_keeps_wrapping_to_purchase() {
    let game_config = one_vc(u16::MAX);
    let mut game = Game::from_game_config(&game_config);
    assert_eq!(game.state.round, 1);

    play_full_round(&mut game);
    assert_eq!(game.state.phase, TurnPhase::Purchase);
    assert_eq!(game.state.current_power().id, PowerId::new(RED));
    assert_eq!(game.state.round, 2);
}

#[test]
fn enough_cities_after_first_power_does_not_conclude_until_wrap() {
    let game_config = one_vc(1);
    let mut game = Game::from_game_config(&game_config);

    skip_turn(&mut game);
    assert_eq!(game.state.phase, TurnPhase::Purchase);
    assert_eq!(game.state.current_power().id, PowerId::new(BLUE));
    assert!(!matches!(game.state.phase, TurnPhase::GameOver { .. }));
}

#[test]
fn tied_max_that_meets_threshold_awards_first_catalog_alliance() {
    let game_config = tied_vc(1);
    let mut game = Game::from_game_config(&game_config);

    play_full_round(&mut game);
    assert_eq!(game.state.phase, TurnPhase::GameOver { victor: AllianceId::new(AXIS) });
}

#[test]
fn unique_higher_count_wins_when_both_meet_threshold() {
    let game_config = allies_lead_vc(1);
    let mut game = Game::from_game_config(&game_config);

    play_full_round(&mut game);
    assert_eq!(
        game.state.phase,
        TurnPhase::GameOver {
            victor: AllianceId::new(ALLIES)
        }
    );
}

#[test]
fn axis_with_nine_wins_under_1942_standard_thresholds() {
    let game_config = asymmetric_1942(9, 0);
    let mut game = Game::from_game_config(&game_config);

    play_full_round(&mut game);
    assert_eq!(game.state.phase, TurnPhase::GameOver { victor: AllianceId::new(AXIS) });
}

#[test]
fn allies_with_nine_does_not_win_under_1942_standard_thresholds() {
    let game_config = asymmetric_1942(0, 9);
    let mut game = Game::from_game_config(&game_config);

    play_full_round(&mut game);
    assert_eq!(game.state.phase, TurnPhase::Purchase);
    assert_eq!(game.state.current_power().id, PowerId::new(RED));
}

#[test]
fn allies_with_ten_wins_under_1942_standard_thresholds() {
    let game_config = asymmetric_1942(0, 10);
    let mut game = Game::from_game_config(&game_config);

    play_full_round(&mut game);
    assert_eq!(
        game.state.phase,
        TurnPhase::GameOver {
            victor: AllianceId::new(ALLIES)
        }
    );
}

#[test]
fn play_after_conclusion_is_game_over() {
    let game_config = one_vc(1);
    let mut game = Game::from_game_config(&game_config);
    play_full_round(&mut game);

    let err = game.play_wire(empty_purchase()).unwrap_err();
    assert_eq!(err, NextPhaseError::GameOver { victor: AllianceId::new(AXIS) });
    assert_eq!(game.history.len(), 8, "rejected play must not append");
}

#[test]
fn concluded_game_state_round_trips_without_sibling_victor() {
    let game_config = one_vc(1);
    let mut game = Game::from_game_config(&game_config);
    play_full_round(&mut game);

    let wire = game_state_to_openapi(&game.rules, &game.state).unwrap();
    let json = serde_json::to_value(&wire).unwrap();
    assert!(json.get("victor").is_none(), "victor lives on phase, not GameState");
    assert_eq!(
        json["phase"],
        serde_json::json!({
            "kind": "GameOver",
            "victor": 0
        })
    );

    let restored = game_state_from_openapi(&game.rules, &wire).unwrap();
    assert_eq!(restored.phase, game.state.phase);
    assert_eq!(restored, game.state);
}

#[test]
fn replay_of_history_that_ends_in_game_over() {
    let game_config = one_vc(1);
    let mut live = Game::from_game_config(&game_config);
    play_full_round(&mut live);
    assert!(matches!(live.state.phase, TurnPhase::GameOver { .. }));

    let replayed = Game::replay(&game_config, live.history.clone()).unwrap();
    assert_eq!(replayed.state.phase, live.state.phase);
    assert_eq!(replayed.state, live.state);
}
