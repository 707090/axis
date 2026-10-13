use axis_engine::action::NextPhaseError;
use axis_engine::domain::api::convert::test::{
    combat_move, empty_combat_move, press, resolve_combat, retreat, retreat_in_place, select_aaa_casualty, select_attacker_casualties,
    select_defender_casualties,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_move_new, wire_stack_aircraft, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Territory, TerritoryTrait, UnitDomain};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{Catalogs, PowerId, TerritoryId, UnitId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::combat::test::resolve_regular_battle_to_noncombat;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::ruleset::test::contested_land_config;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;
use axis_engine::random::{RecordingRng, RollSeed};
use std::collections::BTreeMap;

#[test]
fn empty_combat_move_skips_to_noncombat_when_uncontested() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
}

#[test]
fn combat_move_enters_select_battle_when_contested() {
    let mut rng = TestGameRng::new();
    let game_config = contested_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(HOME_A, BattleKind::Regular)]);
}

#[test]
fn resolve_combat_enters_attacker_decision_when_no_first_strike() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    let game_config = contested_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    // Infantry has no FirstStrike; forced 6s miss at attack 1 / defense 2, so both sides survive.
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );
    assert!(state.active_battle.is_some());
    assert_eq!(state.active_battle.as_ref().unwrap().territory, TerritoryId::new(HOME_A));
}

#[test]
fn resolve_combat_marks_attacking_stacks_moved() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    let game_config = contested_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    for stack in state.board.stacks_in(TerritoryId::new(HOME_A)) {
        if stack.power == PowerId::new(RED) {
            assert!(stack.moved, "attacking stacks that fight must be marked moved");
        } else {
            assert!(!stack.moved, "defending stacks must not be marked moved");
        }
    }
}

#[test]
fn resolve_combat_does_not_mark_aircraft_moved() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    let game_config = GameConfigBuilder::new("resolve-combat-air-unmoved")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_FIGHTER])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
            (HOME_A, wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            (HOME_A, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("resolve-combat-air-unmoved ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    let stacks = state.board.stacks_in(TerritoryId::new(HOME_A));
    let infantry = stacks.iter().find(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Land).unwrap();
    let fighter = stacks.iter().find(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Air).unwrap();
    assert!(infantry.moved);
    assert!(!fighter.moved);
}

#[test]
fn aaa_fires_immediately_on_resolve_and_requires_air_casualties() {
    let mut rng = TestGameRng::new();
    rng.constant(HIT);
    const AAA: u16 = 0;
    const FIGHTER: u16 = 1;
    const INFANTRY: u16 = 2;
    const LAND: u16 = 0;

    let game_config = GameConfigBuilder::new("aaa")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_AAA, &UNIT_FIGHTER, &UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, BLUE)])
        .stacks([
            (LAND, wire_stack_new(RED, FIGHTER, 2)),
            // Two attacking infantry so a same-sized all-infantry selection below is rejected for
            // being on the ground, not for having the wrong count.
            (LAND, wire_stack_new(RED, INFANTRY, 2)),
            (LAND, wire_stack_new(BLUE, AAA, 1)),
            (LAND, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("aaa ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();

    // AAA opening fire: 1 gun × up to 3, capped by the 2 air units. Forced 1s hit both aircraft.
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(LAND)),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties
        }
    );
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 2);

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_aaa_casualty(RED, INFANTRY, 2),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::BadCasualties));

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_aaa_casualty(RED, FIGHTER, 2),
            &mut rng,
        )
        .unwrap();

    let fighters: u16 = state.board.stacks_in(TerritoryId::new(LAND)).iter().filter(|s| s.unit == UnitId::new(FIGHTER)).map(|s| s.count).sum();
    assert_eq!(fighters, 0);
    // Vanilla AAA is 0/0, so it does not add general-combat hits. Remaining fight is 2 infantry
    // (atk 1) vs 1 infantry (def 2); forced 1s hit, so the defender must assign 2 hits and the
    // attacker will later assign the 1 infantry return-fire hit.
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        }
    );
    assert_eq!(state.active_battle.as_ref().unwrap().attacker_hits.total(), 2);
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 1);
}

#[test]
fn aaa_skipped_on_later_rounds() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    const AAA: u16 = 0;
    const FIGHTER: u16 = 1;
    const INFANTRY: u16 = 2;
    const LAND: u16 = 0;

    let game_config = GameConfigBuilder::new("aaa-round2")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_AAA, &UNIT_FIGHTER, &UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, BLUE)])
        .stacks([
            (LAND, wire_stack_new(RED, FIGHTER, 3)),
            (LAND, wire_stack_new(BLUE, AAA, 1)),
            (LAND, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("aaa round2 ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(LAND)),
            &mut rng,
        )
        .unwrap();

    // Forced 6s: AAA opening fire (threshold 1) misses, then general combat (fighter 3 / infantry 2)
    // misses. Vanilla AAA is 0/0 and does not roll a general-combat hit.
    if state.phase
        == (TurnPhase::Combat {
            step: CombatStep::AaaCasualties,
        })
    {
        let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &select_aaa_casualty(RED, FIGHTER, hits),
                &mut rng,
            )
            .unwrap();
    }
    // Advance through empty first-strike / general until decision, then press.
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_defender_casualties(if hits > 0 {
                            unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                        } else {
                            Vec::new()
                        }),
                        &mut rng,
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
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_attacker_casualties(if hits > 0 {
                            unit_stacks_single(wire_stack_new(RED, FIGHTER, hits))
                        } else {
                            Vec::new()
                        }),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            } => {
                state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
                break;
            }
            TurnPhase::Combat {
                step: CombatStep::AaaCasualties,
            } => {
                panic!("AAA must not fire after round 1");
            }
            other => panic!("unexpected phase {other:?}"),
        }
    }

    if state.active_battle.is_some() {
        assert_ne!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::AaaCasualties
            }
        );
    }
}

#[test]
fn attacker_win_captures_territory_and_capital_wallet() {
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = GameConfigBuilder::new("cap")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), POWER_RED.clone()), (PowerId::new(1), power_blue(15))]))
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, BLUE).with_trait(TerritoryTrait::Capital), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 1)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("cap ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    // Force a decisive general round by clearing to attacker decision with known hits.
    // Walk the pipeline: no FS on infantry → general roll.
    loop {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let casualties = if hits > 0 {
                    unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                } else {
                    Vec::new()
                };
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_defender_casualties(casualties),
                        &mut rng,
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
                let casualties = if hits > 0 {
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                } else {
                    Vec::new()
                };
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_attacker_casualties(casualties),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            } => {
                state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
                if state.phase == TurnPhase::NoncombatMove || state.phase == TurnPhase::CombatSelectBattle {
                    break;
                }
            }
            other => panic!("unexpected phase {other:?}"),
        }
        if state.active_battle.is_none() {
            break;
        }
        // Safety: if pressed into another round, keep resolving.
        if matches!(
            state.phase,
            TurnPhase::Combat {
                step: CombatStep::Submerge { .. }
            } | TurnPhase::Combat {
                step: CombatStep::AaaCasualties
            } | TurnPhase::Combat {
                step: CombatStep::Casualties { .. }
            }
        ) {
            continue;
        }
    }

    assert_eq!(state.owner(TerritoryId::new(HOME_A)).unwrap().id, PowerId::new(RED));
    assert_eq!(state.ipc_of(*catalogs.expect_power(PowerId::new(BLUE))), 0);
    assert!(state.ipc_of(*catalogs.expect_power(PowerId::new(RED))) >= 35); // 20 + 15 stolen
}

#[test]
fn air_only_win_does_not_capture_territory() {
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, MISS]);
    const FIGHTER: u16 = 0;
    const INFANTRY: u16 = 1;
    const FIELD: u16 = 0;

    let game_config = GameConfigBuilder::new("air-only-no-capture")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_FIGHTER, &UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, BLUE)])
        .stacks([(FIELD, wire_stack_aircraft(RED, FIGHTER, 1, 4)), (FIELD, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("air-only-no-capture ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();

    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(FIELD), FIGHTER, INFANTRY, &mut rng);

    assert_eq!(state.owner(TerritoryId::new(FIELD)).unwrap().id, PowerId::new(BLUE));
    let fighters: u16 = state
        .board
        .stacks_in(TerritoryId::new(FIELD))
        .iter()
        .filter(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Air)
        .map(|s| s.count)
        .sum();
    assert_eq!(fighters, 1);
    let defenders: u16 = state.board.stacks_in(TerritoryId::new(FIELD)).iter().filter(|s| s.power == PowerId::new(BLUE)).map(|s| s.count).sum();
    assert_eq!(defenders, 0);
}

#[test]
fn retreat_moves_attackers_to_adjacent_territory() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    let game_config = GameConfigBuilder::new("retreat-combat-flow")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("retreat-combat-flow ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_B)),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &retreat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let red_in_a: u16 = state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power == PowerId::new(RED)).map(|s| s.count).sum();
    assert!(red_in_a > 0);
}

#[test]
fn retreat_leaves_air_in_battle_territory() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    const FIGHTER: u16 = 1;
    let game_config = GameConfigBuilder::new("retreat-leaves-air")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_FIGHTER])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([
            (HOME_A, wire_stack_new(RED, INFANTRY, 3)),
            (HOME_A, wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
        ])
        .expect_build("retreat-leaves-air ruleset");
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
                wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3)),
                wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            ]),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_B)),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &retreat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(
        state.board.stacks_in_layer(axis_engine::domain::stack::BoardLayer::Retreated, TerritoryId::new(HOME_B)).is_empty(),
        "retreated overlay flattens before Noncombat Move"
    );

    let red_infantry_in_a: u16 = state
        .board
        .stacks_in(TerritoryId::new(HOME_A))
        .iter()
        .filter(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Land)
        .map(|s| s.count)
        .sum();
    assert!(red_infantry_in_a > 0, "land units retreat to the attack source");

    let red_air_in_b: u16 = state
        .board
        .stacks_in(TerritoryId::new(HOME_B))
        .iter()
        .filter(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Air)
        .map(|s| s.count)
        .sum();
    assert_eq!(red_air_in_b, 1, "air remains in the contested territory after flatten");

    let red_air_in_a: u16 = state
        .board
        .stacks_in(TerritoryId::new(HOME_A))
        .iter()
        .filter(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Air)
        .map(|s| s.count)
        .sum();
    assert_eq!(red_air_in_a, 0, "air must not move with the land retreat");
}

#[test]
fn air_only_retreat_in_place_without_destination() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    const FIGHTER: u16 = 1;
    let game_config = GameConfigBuilder::new("air-only-retreat")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY, &UNIT_FIGHTER])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_aircraft(RED, FIGHTER, 1, 4)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("air-only-retreat ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_B)),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );
    assert_eq!(axis_engine::action::legal_retreat_destinations(&state, &ruleset.board), vec![None]);

    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &retreat(TerritoryId::new(HOME_A)),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::NoUnitsToRetreat(Some(TerritoryId::new(HOME_A)))));

    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &retreat_in_place(), &mut rng).unwrap();
    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);

    let red_air_in_b: u16 = state
        .board
        .stacks_in(TerritoryId::new(HOME_B))
        .iter()
        .filter(|s| s.power == PowerId::new(RED) && catalogs.expect_unit(s.unit).domain == UnitDomain::Air)
        .map(|s| s.count)
        .sum();
    assert_eq!(red_air_in_b, 1, "air-only retreat leaves aircraft in the battle territory");
}

#[test]
fn land_retreat_rejects_omitted_destination() {
    let mut rng = TestGameRng::new();
    rng.constant(MISS);
    let game_config = GameConfigBuilder::new("land-retreat-needs-dest")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
        .expect_build("land-retreat-needs-dest ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_B)),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );

    let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &retreat_in_place(), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::LandSeaUnitsRequireRetreatDestination));
}

#[test]
fn wiped_defenders_skip_press_retreat_after_attacker_casualties() {
    let mut rng = TestGameRng::new();
    rng.constant(HIT);
    let game_config = GameConfigBuilder::new("no-retreat-when-won")
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units([&UNIT_INFANTRY])
        .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
        .edges([(HOME_A, HOME_B)])
        .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))])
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
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(HOME_B)),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        }
    );
    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
    assert!(hits >= 1);
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1))),
            &mut rng,
        )
        .unwrap();

    match state.phase {
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Attacker,
                firststrike: false,
            },
        } => {
            let def_hits = state.active_battle.as_ref().unwrap().defender_hits.total();
            state
                .play_wire(
                    &catalogs,
                    &ruleset,
                    &GameConfigOptionalRules::default(),
                    &select_attacker_casualties(if def_hits > 0 {
                        unit_stacks_single(wire_stack_new(RED, INFANTRY, def_hits.min(3)))
                    } else {
                        Vec::new()
                    }),
                    &mut rng,
                )
                .unwrap();
        }
        TurnPhase::NoncombatMove | TurnPhase::CombatSelectBattle => {}
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision,
        } => panic!("press/retreat must not be offered after defenders are wiped"),
        other => panic!("unexpected phase {other:?}"),
    }

    assert!(state.active_battle.is_none());
    assert_ne!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AttackerDecision
        }
    );
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).unwrap().id, PowerId::new(RED));
}

#[test]
fn same_master_seed_replays_the_same_combat() {
    fn run_combat<'a>(catalogs: &Catalogs, ruleset: &Ruleset, master: [u8; 32]) -> (GameState, Vec<RollSeed>) {
        let mut source = TestGameRng::from_master(master);
        let mut roll_log = Vec::new();
        let mut rng = RecordingRng {
            inner: &mut source,
            log: &mut roll_log,
        };
        let mut state = GameState::from_game_config(&catalogs, ruleset);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(
                &catalogs,
                ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(HOME_A)),
                &mut rng,
            )
            .unwrap();
        // Real dice, so hits vary run to run; each side gives up as many infantry as it has left.
        let infantry_left = |state: &GameState, power: u16| -> u16 {
            state
                .board
                .stacks_in(TerritoryId::new(HOME_A))
                .iter()
                .filter(|s| s.power == PowerId::new(power) && s.unit == UnitId::new(INFANTRY))
                .map(|s| s.count)
                .sum()
        };
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::Combat {
                    step:
                        CombatStep::Casualties {
                            battleside: BattleSide::Defender,
                            firststrike: false,
                        },
                } => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total().min(infantry_left(&state, BLUE));
                    state
                        .play_wire(
                            &catalogs,
                            ruleset,
                            &GameConfigOptionalRules::default(),
                            &select_defender_casualties(if hits > 0 {
                                unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::Combat {
                    step:
                        CombatStep::Casualties {
                            battleside: BattleSide::Attacker,
                            firststrike: false,
                        },
                } => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total().min(infantry_left(&state, RED));
                    state
                        .play_wire(
                            &catalogs,
                            ruleset,
                            &GameConfigOptionalRules::default(),
                            &select_attacker_casualties(if hits > 0 {
                                unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::Combat {
                    step: CombatStep::AttackerDecision,
                } => {
                    state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
                }
                other => panic!("unexpected phase {other:?}"),
            }
        }
        drop(rng);
        (state, roll_log)
    }

    let game_config = contested_land_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let (a, a_log) = run_combat(&catalogs, &ruleset, [42u8; 32]);
    let (b, b_log) = run_combat(&catalogs, &ruleset, [42u8; 32]);
    assert_eq!(a.board, b.board);
    assert_eq!(a.control, b.control);
    assert_eq!(a.ipc, b.ipc);
    assert_eq!(a_log, b_log, "same master seed mints the same batch sub-seeds");
    assert!(!a_log.is_empty(), "a fought battle publishes at least one batch seed");

    // A different master seed drives different dice, so the published log differs too.
    let (_, other_log) = run_combat(&catalogs, &ruleset, [43u8; 32]);
    assert_ne!(a_log, other_log);
}
