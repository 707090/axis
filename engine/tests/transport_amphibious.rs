use axis_engine::action::{MovementError, NeedsContinuation, NextPhaseError};
use axis_engine::domain::api::convert::test::{combat_move, noncombat_move, resolve_combat_kind, retreat, select_defender_casualties};
use axis_engine::domain::api::convert::test::{
    unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload,
};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::{Power, Territory};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{CatalogResolved, PowerId, Resolve, TerritoryId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::rules::Rules;
use axis_engine::domain::rules::test::GameConfigBuilder;
use axis_engine::domain::rules::test::transport_config;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::stack::{BoardLayer, UnitStack};
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;
use std::collections::BTreeMap;

#[test]
fn transport_load_and_unload_noncombat() {
    let mut rng = TestGameRng::new();
    let game_config = transport_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let beach = state.board.stacks_in(TerritoryId::new(2));
    assert_eq!(beach.len(), 1);
    assert_eq!(beach[0].count, 1);
    assert!(!beach[0].moved);
    let transport = state.board.stacks_in(TerritoryId::new(1))[0].clone();
    assert!(transport.cargo(&rules).is_ok_and(|c| c.is_empty()));
}

fn power_green(starting_ipc: u16) -> Power {
    // Same alliance as Red (Axis) so Green land is friendly for noncombat offload.
    Power::new(AXIS, starting_ipc)
}

fn set_control(state: &mut GameState, territory: u16, power: u16) {
    state.control.insert(TerritoryId::new(territory), PowerId::new(power));
}

/// Red shore + sea + Green (ally) beach + Blue (enemy) beach + unowned coast, all adjacent to the sea.
fn noncombat_unload_control_config() -> GameConfig {
    const GREEN: u16 = 2;
    GameConfigBuilder::new("noncombat-unload-control")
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
            Territory::land(1, BLUE),
            Territory::land_neutral(1),
        ])
        .edges([(0u16, 1u16), (1u16, 2u16), (1u16, 3u16), (1u16, 4u16)])
        .stacks([(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_carrier(RED, 1u16, Vec::new()))])
        .expect_build("noncombat unload control ruleset")
}

#[test]
fn noncombat_unload_onto_ally_land_succeeds() {
    let mut rng = TestGameRng::new();
    let game_config = noncombat_unload_control_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let beach = state.board.stacks_in(TerritoryId::new(2));
    assert_eq!(beach.len(), 1);
    assert_eq!(beach[0].count, 1);
    assert_eq!(beach[0].power.get(), RED);
}

#[test]
fn noncombat_unload_onto_land_captured_this_turn_succeeds() {
    let mut rng = TestGameRng::new();
    let game_config = noncombat_unload_control_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    // Simulate capture earlier this turn: Blue Beach is now Red-controlled.
    set_control(&mut state, 3, RED);
    state.phase = TurnPhase::NoncombatMove;

    state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(3u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.board.stacks_in(TerritoryId::new(3)).iter().map(|s| s.count).sum::<u16>(), 1);
}

#[test]
fn noncombat_unload_onto_neutral_land_fails() {
    let mut rng = TestGameRng::new();
    let game_config = noncombat_unload_control_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(4u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::UnloadToNonFriendlyInNoncombat { territory }) if territory == TerritoryId::new(4)
    ));
}

#[test]
fn noncombat_unload_onto_enemy_land_fails() {
    let mut rng = TestGameRng::new();
    let game_config = noncombat_unload_control_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(3u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::UnloadToNonFriendlyInNoncombat { territory }) if territory == TerritoryId::new(3)
    ));
}

#[test]
fn combat_unload_onto_friendly_land_fails() {
    let mut rng = TestGameRng::new();
    let game_config = transport_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    // Path-level combat transport gate rejects before step validation when no hostile unload.
    let err = state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::HostileUnload))
    ));

    // Step validation itself uses UnloadToNonHostileInCombat (legal_unload_destinations / commit).
    let carrier = UnitStack::from_wire(&rules, &wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)))).unwrap();
    let at = TerritoryId::new(1).resolve(&rules).clone();
    let land = TerritoryId::new(2).resolve(&rules).clone();
    let step_err = axis_engine::action::movement::load::validate_unload_step(
        &state.control,
        &state.board,
        state.current_power(),
        &rules.board,
        at,
        &carrier,
        land,
        TurnPhase::CombatMove,
        &state.rules,
    )
    .unwrap_err();
    assert_eq!(
        step_err,
        MovementError::UnloadToNonHostileInCombat {
            territory: TerritoryId::new(2)
        }
    );
}

#[test]
fn combat_unload_onto_neutral_land_fails() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("combat-unload-neutral")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land_neutral(1)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([(0u16, wire_stack_new(RED, 0u16, 1)), (1u16, wire_stack_carrier(RED, 1u16, Vec::new()))])
        .expect_build("combat unload neutral ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::HostileUnload))
    ));

    let carrier = UnitStack::from_wire(&rules, &wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1)))).unwrap();
    let at = TerritoryId::new(1).resolve(&rules).clone();
    let land = TerritoryId::new(2).resolve(&rules).clone();
    let step_err = axis_engine::action::movement::load::validate_unload_step(
        &state.control,
        &state.board,
        state.current_power(),
        &rules.board,
        at,
        &carrier,
        land,
        TurnPhase::CombatMove,
        &state.rules,
    )
    .unwrap_err();
    assert_eq!(
        step_err,
        MovementError::UnloadToNonHostileInCombat {
            territory: TerritoryId::new(2)
        }
    );
}

#[test]
fn combat_unload_places_cargo_on_beaches() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("amphibious-beaches")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)])
        .edges([(0u16, 1u16), (1u16, 2u16)])
        .stacks([
            (0u16, wire_stack_new(RED, 0u16, 2)),
            (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            (2u16, wire_stack_new(BLUE, 0u16, 1)),
        ])
        .expect_build("amphibious beaches ruleset");
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let land = TerritoryId::new(2);
    assert!(state.pending_battles().iter().any(|b| b.territory == land && b.kind == BattleKind::Amphibious));

    // Cargo stays aboard until the land step is actually entered; the uncontested invading sea
    // means that happens as soon as the amphibious assault is resolved.
    state.play_wire(&rules, &resolve_combat_kind(land, BattleKind::Amphibious), &mut rng).unwrap();

    assert!(state.board.stacks_in(land).iter().all(|s| s.power.get() == BLUE));
    assert_eq!(state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>(), 2);
}

#[test]
fn combat_amphibious_unload_classifies_contested_sea_battle() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("amphibious")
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
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    assert!(state.pending_battles().iter().any(|battle| { battle.territory == TerritoryId::new(2) && battle.kind == BattleKind::Amphibious }));
}

#[test]
fn beach_cargo_stays_aboard_until_the_invading_sea_battle_resolves() {
    // Target behavior, not yet implemented (rulebook-audit-1942's "premature beaching" finding:
    // cargo can never be lost to a failed sea battle, because the engine already placed it on the
    // beach at Combat Move time, before Conduct Combat's sea battle is ever fought). Do NOT weaken
    // this assertion to match current behavior if it fails -- it pins the behavior that finding's
    // fix needs to produce. Same setup as `combat_amphibious_unload_classifies_contested_sea_battle`:
    // the transport travels through the contested Channel (Blue destroyer defends) before unloading
    // onto Blue's beach, so the sea battle is still unresolved right after this Combat Move.
    let mut rng = TestGameRng::new();
    let game_config = GameConfigBuilder::new("amphibious-premature-beaching")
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
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let land = TerritoryId::new(2);
    assert!(
        state.pending_battles().iter().any(|battle| battle.territory == land && battle.kind == BattleKind::Amphibious && !battle.trivial),
        "Channel (Blue destroyer) is still a real, unresolved sea battle"
    );
    assert!(
        state.board.stacks_in_beaches(land).is_empty(),
        "cargo must stay aboard the transport until the invading sea battle at Channel actually resolves"
    );
}

#[test]
fn rejects_combat_transport_without_hostile_unload() {
    let mut rng = TestGameRng::new();
    let game_config = transport_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;

    let err = state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::HostileUnload))
    ));
}

fn beach_assault_config(with_overland_neighbor: bool) -> GameConfig {
    let mut territories = vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)];
    let mut edges = vec![(0u16, 1u16), (1u16, 2u16)];
    let mut stacks = vec![
        (0u16, wire_stack_new(RED, 0u16, 2)),
        (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
        (2u16, wire_stack_new(BLUE, 0u16, 2)),
    ];
    if with_overland_neighbor {
        territories.push(Territory::land(1, RED));
        edges.push((3u16, 2u16));
        stacks.push((3u16, wire_stack_new(RED, 0u16, 2)));
    }
    GameConfigBuilder::new("beach-assault")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
        .catalog_territories(territories)
        .edges(edges)
        .stacks(stacks)
        .expect_build("beach assault ruleset")
}

fn play_to_attacker_decision_on_land(state: &mut GameState, rules: &Rules, land: TerritoryId, rng: &mut TestGameRng) {
    rng.constant(MISS);
    state.play_wire(&rules, &resolve_combat_kind(land, BattleKind::Amphibious), rng).unwrap();
    while state.phase
        != (TurnPhase::Combat {
            step: CombatStep::AttackerDecision,
        })
    {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let blue_left = state.board.stacks_in(land).iter().filter(|s| s.power == PowerId::new(BLUE)).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        &rules,
                        &select_defender_casualties(if hits > 0 && blue_left > 0 {
                            unit_stacks_single(wire_stack_new(BLUE, 0u16, hits.min(blue_left)))
                        } else {
                            Vec::new()
                        }),
                        rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                let overland = state.board.stacks_in(land).iter().filter(|s| s.power == PowerId::new(RED)).map(|s| s.count).sum::<u16>();
                let beached = state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>();
                // Prefer leaving ≥1 overland and ≥1 beach when both layers are present (mixed retreat tests).
                let mut from_default = if overland > 0 && beached > 0 {
                    hits.min(overland.saturating_sub(1))
                } else {
                    hits.min(overland)
                };
                let mut from_beaches = hits.saturating_sub(from_default).min(if overland > 0 && beached > 0 { beached.saturating_sub(1) } else { beached });
                let mut remaining = hits.saturating_sub(from_default + from_beaches);
                let default_room = overland.saturating_sub(from_default);
                let take_default = remaining.min(default_room);
                from_default += take_default;
                remaining -= take_default;
                from_beaches += remaining.min(beached.saturating_sub(from_beaches));
                let mut casualties = axis_engine::domain::api::convert::test::layered_unit_stacks_on(BoardLayer::Default, Vec::new());
                if from_default > 0 {
                    casualties = axis_engine::domain::api::convert::test::layered_unit_stacks_on(
                        BoardLayer::Default,
                        unit_stacks_single(wire_stack_new(RED, 0u16, from_default)),
                    );
                }
                if from_beaches > 0 {
                    casualties.additional_properties.insert(
                        BoardLayer::Beaches.as_str().to_string(),
                        Box::new(unit_stacks_single(wire_stack_new(RED, 0u16, from_beaches))),
                    );
                }
                state
                    .play_wire(
                        &rules,
                        &axis_engine::domain::api::convert::test::phase_action_select_attacker_casualties(casualties),
                        rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::AaaCasualties,
            }
            | TurnPhase::Combat {
                step: CombatStep::Submerge { .. },
            }
            | TurnPhase::Combat {
                step: CombatStep::Casualties { firststrike: true, .. },
            } => {
                panic!("unexpected phase in land-only beach fight: {:?}", state.phase);
            }
            other => panic!("unexpected phase {other:?}"),
        }
        if state.active_battle.is_none() {
            panic!("battle ended before attacker decision");
        }
    }
}

#[test]
fn pure_beach_retreat_is_rejected() {
    let mut rng = TestGameRng::new();
    let game_config = beach_assault_config(false);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let land = TerritoryId::new(2);
    play_to_attacker_decision_on_land(&mut state, &rules, land, &mut rng);
    let err = state.play_wire(&rules, &retreat(TerritoryId::new(0)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::NoUnitsToRetreat(Some(TerritoryId::new(0)))));
    assert!(state.active_battle.is_some());
    assert!(!state.board.stacks_in_beaches(land).is_empty());
}

#[test]
fn mixed_retreat_leaves_beaches_and_continues_battle() {
    let mut rng = TestGameRng::new();
    let game_config = beach_assault_config(true);
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &rules,
            &combat_move(vec![
                wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 2)), wire_unload(2u16)],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                ),
                wire_move_new([3u16, 2u16], wire_stack_new(RED, 0u16, 2)),
            ]),
            &mut rng,
        )
        .unwrap();

    let land = TerritoryId::new(2);
    // The overland attacker (direct move, no transport) arrives immediately; the amphibious
    // cargo stays aboard until the land step is entered below.
    assert!(state.board.stacks_in(land).iter().any(|s| s.power.get() == RED));

    play_to_attacker_decision_on_land(&mut state, &rules, land, &mut rng);
    // Casualties already assigned in CombatAttackerCasualties; decision is order-only.
    // Ensure survivors remain on both overland and beach for a continuing battle after retreat.
    let overland = state.board.stacks_in(land).iter().filter(|s| s.power.get() == RED).map(|s| s.count).sum::<u16>();
    let beached = state.board.stacks_in_beaches(land).iter().map(|s| s.count).sum::<u16>();
    assert!(overland >= 1, "need surviving overland attackers to retreat");
    assert!(beached >= 1, "need surviving beach attackers after casualties");
    state
        .play_wire(
            &rules,
            &axis_engine::domain::api::convert::test::phase_action_attacker_retreat(Some(TerritoryId::new(3))),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_some(), "beach attackers keep the battle open");
    assert!(state.board.stacks_in(land).iter().all(|s| s.power.get() != RED), "overland attackers retreated");
    assert!(!state.board.stacks_in_beaches(land).is_empty(), "beached attackers remain");
    assert!(matches!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Submerge { .. }
        } | TurnPhase::Combat {
            step: CombatStep::Casualties { .. }
        } | TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    ));
}

#[test]
fn rejects_unload_when_not_last_path_step() {
    let mut rng = TestGameRng::new();
    let game_config = transport_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [
                    wire_load(0u16, wire_stack_new(RED, 0u16, 1)),
                    wire_unload(2u16),
                    wire_load(0u16, wire_stack_new(RED, 0u16, 1)),
                ],
                wire_stack_carrier(RED, 1u16, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::MovementError(MovementError::UnloadNotLast));
}

#[test]
fn rejects_multiple_unload_steps() {
    let mut rng = TestGameRng::new();
    let game_config = transport_config();
    let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
    let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
    state.phase = TurnPhase::NoncombatMove;

    let err = state
        .play_wire(
            &rules,
            &noncombat_move(vec![wire_move_with_actions(
                1u16,
                [wire_unload(2u16), wire_unload(0u16)],
                wire_stack_carrier(RED, 1u16, unit_stacks_single(wire_stack_new(RED, 0u16, 1))),
            )]),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::MovementError(MovementError::MultipleUnloadSteps));
}
