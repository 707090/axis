//! Live vs wire-reconstructed `pending_battles` parity.
//!
//! `game_state_from_openapi` must recompute the same pending battles as the
//! live state (derived field is not on the wire snapshot).

use axis_engine::domain::PendingBattle;
use axis_engine::domain::api::convert::test::{combat_move, combat_move_with_sbr, empty_combat_move};
use axis_engine::domain::api::convert::test::{wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload};
use axis_engine::domain::api::convert::{game_state_from_openapi, game_state_to_openapi};
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{Catalogs, TerritoryId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::ruleset::test::{contested_land_config, sbr_config, split_bomber_config};
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestCombatRng;

fn assert_pending_battles_parity(catalogs: &Catalogs<'_>, ruleset: &Ruleset<'_>, state: &GameState<'_>) {
    let live = state.pending_battles(&ruleset.board);
    let wire = game_state_to_openapi(&catalogs, state).expect("encode");
    let restored = game_state_from_openapi(&catalogs, &wire).expect("decode");
    assert_eq!(
        restored.pending_battles(&ruleset.board),
        live,
        "reconstructed state must recompute the same pending_battles"
    );
    assert_eq!(
        restored.resolvable_battles(&ruleset.board),
        state.resolvable_battles(&ruleset.board),
        "reconstructed state must recompute the same resolvable_battles"
    );
}

#[test]
fn regular_contested_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let game_config = contested_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(HOME_A, BattleKind::Regular)]);
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}

#[test]
fn amphibious_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let game_config = GameConfigBuilder::new("amphibious-parity")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE), Territory::sea()])
        .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 3u16), (3u16, 1u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (3u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (1u16, wire_stack_new(BLUE, 2u16, 1)),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ])
        .expect_build("amphibious ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(2) && b.kind == BattleKind::Amphibious),
        "amphibious assault is keyed by the land territory being invaded, not the sea zone"
    );
    assert!(
        !pending.iter().any(|b| b.territory == TerritoryId::new(1)),
        "the invading sea zone is subsumed into the land's pending battle, not listed separately"
    );
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}

#[test]
fn sbr_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let game_config = sbr_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_with_sbr(Vec::new(), vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, BOMBER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing)]
    );
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}

#[test]
fn split_sbr_and_regular_pending_survives_wire_round_trip() {
    let mut rng = TestCombatRng::new();
    let game_config = split_bomber_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    let path = [HOME_A, HOME_B];
    let stack = wire_stack_new(RED, BOMBER, 1);
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move_with_sbr(vec![wire_move_new(path, stack.clone())], vec![wire_move_new(path, stack)]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert_eq!(
        pending,
        vec![
            PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            PendingBattle::new(TerritoryId::new(HOME_B), BattleKind::Regular),
        ]
    );
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}

/// A land battle unrelated to an amphibious assault must not be deferred just because it shares a
/// neighboring sea zone with that assault's (unrelated) `Amphibious` sea battle.
///
/// Regression test for `is_deferred_amphibious_land_battle` incorrectly using
/// `is_amphibious_assault_sea_zone` (which only checks "did this sea unload into *some* land"),
/// rather than the specific (sea, land) pairing — see `docs/backlog/backend/amphibious-assault-sequence.md`
/// history. Blue Beach has no combat-unload edge at all (it's invaded overland from Red Shore);
/// it merely neighbors Channel, which is separately, genuinely amphibious against Green Isle.
#[test]
fn unrelated_land_battle_is_not_deferred_by_neighboring_amphibious_sea_zone() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const CHANNEL: u16 = 1;
    const GREEN_ISLE: u16 = 2;
    const BLUE_BEACH: u16 = 3;
    const PICKUP: u16 = 4;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    const DESTROYER: u16 = 2;

    let game_config = GameConfigBuilder::new("cross-contamination-parity")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::land(1, BLUE),
            Territory::sea(),
        ])
        .edges([
            (RED_SHORE, CHANNEL),
            (CHANNEL, GREEN_ISLE),
            (CHANNEL, BLUE_BEACH),
            (RED_SHORE, BLUE_BEACH),
            (RED_SHORE, PICKUP),
            (PICKUP, CHANNEL),
        ])
        .stacks([
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 4)),
            (PICKUP, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (CHANNEL, wire_stack_new(BLUE, DESTROYER, 1)),
            (GREEN_ISLE, wire_stack_new(BLUE, INFANTRY, 1)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("cross-contamination ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![
                // Genuine amphibious assault: Channel -> Green Isle, contested by the Blue destroyer.
                wire_move_with_actions(
                    PICKUP,
                    [
                        wire_load(RED_SHORE, wire_stack_new(RED, INFANTRY, 2)),
                        wire_travel(CHANNEL),
                        wire_unload(GREEN_ISLE),
                    ],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                // Unrelated ordinary overland attack: Red Shore -> Blue Beach (no sea zone involved).
                wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2)),
            ]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(GREEN_ISLE) && b.kind == BattleKind::Amphibious),
        "Green Isle must be the genuinely amphibious battle, keyed by the invaded land"
    );
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(BLUE_BEACH) && b.kind == BattleKind::Regular),
        "Blue Beach's own ordinary battle must not be deferred by Green Isle's unrelated amphibious assault"
    );
    assert!(
        !pending.iter().any(|b| b.territory == TerritoryId::new(CHANNEL)),
        "Channel is subsumed into Green Isle's pending battle, not listed separately"
    );
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}

#[test]
fn land_assault_without_combat_unload_is_regular_not_amphibious_after_round_trip() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const BLUE_BEACH: u16 = 1;
    const CHANNEL: u16 = 2;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;

    let game_config = GameConfigBuilder::new("land-not-amphibious-parity")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE), Territory::sea()])
        .edges([(RED_SHORE, BLUE_BEACH), (BLUE_BEACH, CHANNEL)])
        .stacks([
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 2)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
        ])
        .expect_build("ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.iter().any(|b| b.territory == TerritoryId::new(BLUE_BEACH) && b.kind == BattleKind::Regular));
    assert!(!pending.iter().any(|b| b.kind == BattleKind::Amphibious));
    assert_pending_battles_parity(&catalogs, &ruleset, &state);
}
