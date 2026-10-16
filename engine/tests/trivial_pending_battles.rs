//! Trivial pending battles: empty/AAA-only land takeovers and transport-only seas auto-resolve
//! without player ResolveCombat, respecting battle order.

use axis_engine::domain::api::convert::test::{combat_move, empty_combat_move, resolve_combat_kind, select_defender_casualties};
use axis_engine::domain::api::convert::test::{
    unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload,
};
use axis_engine::domain::api::convert::{game_state_from_openapi, game_state_to_openapi};
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;

const AAA: u16 = 1;
const TRANSPORT: u16 = 1;
const DESTROYER: u16 = 2;

#[test]
fn empty_hostile_land_auto_captures_and_skips_to_noncombat() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-empty-land")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 1))])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles().is_empty());
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).map(|p| p.id.get()), Some(RED));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(HOME_B)));
}

#[test]
fn aaa_only_without_air_auto_captures_and_destroys_aaa() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-aaa-land")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_AAA])
        .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 1)), (HOME_B, wire_stack_new(BLUE, AAA, 1))])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).map(|p| p.id.get()), Some(RED));
    assert!(
        state.board.stacks_in(TerritoryId::new(HOME_B)).iter().all(|s| s.unit != UnitId::new(AAA)),
        "1942 2e: AAA guns are destroyed on capture, not transferred"
    );
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(HOME_B)));
}

#[test]
fn transport_only_sea_auto_sinks_transports_and_cargo() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-transport-sea")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::sea(), Territory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (1u16, wire_stack_carrier(BLUE, TRANSPORT, vec![Box::new(wire_stack_new(BLUE, INFANTRY, 1))])),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles().is_empty());
    let sea_b = state.board.stacks_in(TerritoryId::new(1));
    assert_eq!(sea_b.len(), 1);
    assert_eq!(sea_b[0].unit, UnitId::new(DESTROYER));
    assert_eq!(sea_b[0].power, PowerId::new(RED));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(1)));
}

#[test]
fn staying_warships_that_sink_transports_are_marked_moved() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-stay-sink")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::sea(), Territory::sea()])
        .edges([(0u16, 1u16)])
        .stacks([
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (0u16, wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state.play_wire(&rules, &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let sea_a = state.board.stacks_in(TerritoryId::new(0));
    assert_eq!(sea_a.len(), 1);
    assert_eq!(sea_a[0].unit, UnitId::new(DESTROYER));
    assert!(sea_a[0].moved);
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(0)));
}

#[test]
fn amphibious_trivial_invading_sea_still_marks_its_warship_moved() {
    // The invading sea (Channel) is trivial -- Blue's lone transport is defenseless against Red's
    // destroyer -- and the beach is undefended, so the whole assault resolves in one action with
    // no intermediate ResolveCombat/casualty steps. The destroyer still fought (and auto-won) a
    // battle there, so it must come out marked moved just like a standalone trivial sea sink does.
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-amphib-sea-moved")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16)])
        .stacks([
            (0u16, wire_stack_new(RED, DESTROYER, 1)),
            (0u16, wire_stack_carrier(RED, TRANSPORT, vec![Box::new(wire_stack_new(RED, INFANTRY, 2))])),
            (0u16, wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                0u16,
                [wire_unload(1u16)],
                wire_stack_carrier(RED, TRANSPORT, vec![Box::new(wire_stack_new(RED, INFANTRY, 2))]),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::NoncombatMove,
        "fully trivial amphibious assault (trivial sea + undefended beach) resolves in one action"
    );
    let channel = state.board.stacks_in(TerritoryId::new(0));
    let destroyer = channel.iter().find(|s| s.unit == UnitId::new(DESTROYER)).expect("destroyer remains in the channel");
    assert_eq!(destroyer.power, PowerId::new(RED));
    assert!(
        destroyer.moved,
        "the warship that fought (and auto-won) the trivial sea battle must be marked moved"
    );
    assert!(!channel.iter().any(|s| s.power.get() == BLUE), "Blue's defenseless transport was destroyed");
    assert_eq!(
        state.owner(TerritoryId::new(1)).map(|p| p.id.get()),
        Some(RED),
        "Red captures the now-undefended beach"
    );
}

#[test]
fn amphibious_empty_beach_with_clear_seas_auto_captures() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-amphib-empty")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1)), (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new()))])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(2)));
    assert!(!state.turn_history.has_combat_concluded(TerritoryId::new(1)));
}

#[test]
fn amphibious_transport_only_sea_auto_sinks_and_marks_concluded() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-amphib-transport-sea")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, INFANTRY, 1)),
            (1u16, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1u16, wire_stack_new(RED, DESTROYER, 1)),
            (1u16, wire_stack_carrier(BLUE, TRANSPORT, Vec::new())),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
    assert!(
        !state.board.stacks_in(TerritoryId::new(1)).iter().any(|s| s.power == PowerId::new(BLUE)),
        "enemy transport was trivially sunk"
    );
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(1)));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(2)));
}

#[test]
fn amphibious_with_contested_sea_is_not_trivial_until_sea_clears() {
    let mut rng = TestGameRng::new();
    // Transport (atk 0, no dice) + destroyer (atk 2) vs destroyer (def 2).
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = GameConfigBuilder::new("trivial-amphib-sea-first")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT, &UNIT_DESTROYER])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE), Territory::sea()])
        .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 3u16), (3u16, 1u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 1)),
            (3u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (1u16, wire_stack_new(RED, 2u16, 1)),
            (1u16, wire_stack_new(BLUE, 2u16, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(),
        vec![PendingBattle::new(2u16, BattleKind::Amphibious)],
        "contested sea keeps the assault non-trivial"
    );
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(BLUE));

    state.play_wire(&rules, &resolve_combat_kind(2u16, BattleKind::Amphibious), &mut rng).unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        }
    );
    state.play_wire(&rules, &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, 2u16, 1))), &mut rng).unwrap();

    // Sea cleared; empty beach is trivial and auto-captures via amphibious chain short-circuit.
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(1)));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(2)));
}

#[test]
fn amphibious_blocks_trivial_regular_until_resolved_then_auto_drains() {
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = GameConfigBuilder::new("trivial-behind-amphib")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::land(1, BLUE),
        ])
        .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 3u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([0u16, 3u16], wire_stack_new(RED, 0u16, 1)),
            ]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    let pending = state.pending_battles();
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(2) && b.kind == BattleKind::Amphibious && !b.trivial),
        "contested beach amphibious is non-trivial: {pending:?}"
    );
    assert!(
        pending.iter().any(|b| b.territory == TerritoryId::new(3) && b.kind == BattleKind::Regular && b.trivial),
        "empty land waits behind amphibious: {pending:?}"
    );
    assert_eq!(state.owner(TerritoryId::new(3)).map(|p| p.id.get()), Some(BLUE));

    state.play_wire(&rules, &resolve_combat_kind(2u16, BattleKind::Amphibious), &mut rng).unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        }
    );
    state.play_wire(&rules, &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, 0u16, 1))), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.owner(TerritoryId::new(2)).map(|p| p.id.get()), Some(RED));
    assert_eq!(state.owner(TerritoryId::new(3)).map(|p| p.id.get()), Some(RED));
    assert!(state.pending_battles().is_empty());
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(2)));
    assert!(state.turn_history.has_combat_concluded(TerritoryId::new(3)));
}

#[test]
fn trivial_flag_survives_wire_round_trip_when_blocked_by_amphibious() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("trivial-parity")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::land(1, BLUE),
        ])
        .edges([(0u16, 1u16), (1u16, 2u16), (0u16, 3u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ])
        .expect_build("ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([0u16, 3u16], wire_stack_new(RED, 0u16, 1)),
            ]),
            &mut rng,
        )
        .unwrap();

    let live = state.pending_battles();
    assert!(live.iter().any(|b| b.trivial));
    let wire = game_state_to_openapi(&rules, &state).expect("encode");
    let restored = game_state_from_openapi(&rules, &wire).expect("decode");
    assert_eq!(restored.pending_battles(), live);
}
