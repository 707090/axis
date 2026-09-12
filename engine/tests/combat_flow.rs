use std::collections::BTreeMap;

use axis_engine::action::{
    BattleKind, CombatError, MobilizationAction, MobilizationError, MovementError, NextPhaseError, PendingBattle, PurchaseAction, PurchaseError, TurnPhase,
    check_battle_order,
};
use axis_engine::domain::api::convert::{
    empty_purchases, unit_stacks_single, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
};
use axis_engine::domain::api::openapi_gen::{
    Alliance, CargoLayout, CargoSlot, CombatStats, HitConstraint, Power, Territory, TerritoryTrait, Unit, UnitAbility, UnitAbilityTag, UnitDomain, UnitFilter,
    UnitFilterInclude,
};
use axis_engine::domain::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, StructureId, TerritoryId, UnitId};
use axis_engine::domain::combat::ActiveBattle;
use axis_engine::domain::loaded::LoadedRuleset;
use axis_engine::domain::purchases::{Purchases, StructureOrder, StructureOrders, StructureRepairs};
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::stack::{PlacedUnitStacks, UnitStack, UnitStacks};
use axis_engine::domain::state::GameState;
use axis_engine::random::{RecordingRng, RollSeed, TestCombatRng};
use axis_engine::test_support::ids::*;
use axis_engine::test_support::{
    combat_move, contested_land_loaded, empty_combat_move, pending_battle, press, resolve_combat, resolve_regular_battle_to_noncombat, retreat,
    select_aaa_casualty, select_attacker_casualties, select_defender_casualties,
};

#[test]
fn empty_combat_move_skips_to_noncombat_when_uncontested() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::example_tiny();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(catalogs, ruleset, &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(state.pending_battles(&ruleset.board).is_empty());
}

#[test]
fn combat_move_enters_select_battle_when_contested() {
    let mut rng = TestCombatRng::new();
    let loaded = contested_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;

    state.play_wire(catalogs, ruleset, &empty_combat_move(), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![pending_battle(catalogs, HOME_A, BattleKind::Regular)]
    );
}

#[test]
fn resolve_combat_enters_attacker_decision_when_no_first_strike() {
    let mut rng = TestCombatRng::new();
    let loaded = contested_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatSelectBattle;

    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)), &mut rng).unwrap();

    // Infantry has no FirstStrike; with seed 1 general combat may or may not score hits.
    assert!(
        state.phase == TurnPhase::CombatDefenderCasualties
            || state.phase == TurnPhase::CombatAttackerCasualties
            || state.phase == TurnPhase::CombatAttackerDecision
    );
    assert!(state.active_battle.is_some());
    assert_eq!(state.active_battle.as_ref().unwrap().territory.id, TerritoryId::new(HOME_A));
}

#[test]
fn aaa_fires_immediately_on_resolve_and_requires_air_casualties() {
    let mut rng = TestCombatRng::new();
    rng.constant(1);
    const AAA: u16 = 0;
    const FIGHTER: u16 = 1;
    const INFANTRY: u16 = 2;
    const LAND: u16 = 0;

    let loaded = LoadedRuleset::from_parts(
        "aaa",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 1, 1, 5),
                HitConstraint::Air,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            ),
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
        ],
        vec![Territory::land("Field", 2, BLUE)],
        vec![],
        Vec::<(u16, u16)>::new(),
        vec![
            (LAND, wire_stack_new(RED, FIGHTER, 2)),
            // Two attacking infantry so a same-sized all-infantry selection below is rejected for
            // being on the ground, not for having the wrong count.
            (LAND, wire_stack_new(RED, INFANTRY, 2)),
            (LAND, wire_stack_new(BLUE, AAA, 1)),
            (LAND, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("aaa ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    // AAA hits on 1, and rolls two dice (1 gun × up to 3, capped by the 2 air units), so all ones
    // means both dice hit.
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(LAND)), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
    assert_eq!(state.active_battle.as_ref().unwrap().defender_hits.total(), 2);

    let err = state.play_wire(catalogs, ruleset, &select_aaa_casualty(RED, INFANTRY, 2), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::BadCasualties));

    state.play_wire(catalogs, ruleset, &select_aaa_casualty(RED, FIGHTER, 2), &mut rng).unwrap();

    let fighters: u16 = state.board.stacks_in(TerritoryId::new(LAND)).iter().filter(|s| s.unit.id == UnitId::new(FIGHTER)).map(|s| s.count).sum();
    assert_eq!(fighters, 0);
    assert!(state.active_battle.is_some() || state.phase == TurnPhase::NoncombatMove);
}

#[test]
fn aaa_skipped_on_later_rounds() {
    let mut rng = TestCombatRng::new();
    const AAA: u16 = 0;
    const FIGHTER: u16 = 1;
    const LAND: u16 = 0;

    let loaded = LoadedRuleset::from_parts(
        "aaa-round2",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 1, 1, 5),
                HitConstraint::Air,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            ),
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(0, 0, 4, 10), HitConstraint::Any, []),
        ],
        vec![Territory::land("Field", 2, BLUE)],
        vec![],
        Vec::<(u16, u16)>::new(),
        vec![(LAND, wire_stack_new(RED, FIGHTER, 3)), (LAND, wire_stack_new(BLUE, AAA, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("aaa round2 ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(LAND)), &mut rng).unwrap();

    // Round 1: AAA may or may not hit (defense 1). Clear into general decision then press.
    if state.phase == TurnPhase::CombatAaaCasualties {
        let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
        state.play_wire(catalogs, ruleset, &select_aaa_casualty(RED, FIGHTER, hits), &mut rng).unwrap();
    }
    // Advance through empty first-strike / general until decision, then press.
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::CombatDefenderCasualties => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                state
                    .play_wire(
                        catalogs,
                        ruleset,
                        &select_defender_casualties(if hits > 0 {
                            unit_stacks_single(wire_stack_new(BLUE, AAA, hits))
                        } else {
                            Vec::new()
                        }),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::CombatAttackerCasualties => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                state
                    .play_wire(
                        catalogs,
                        ruleset,
                        &select_attacker_casualties(if hits > 0 {
                            unit_stacks_single(wire_stack_new(RED, FIGHTER, hits))
                        } else {
                            Vec::new()
                        }),
                        &mut rng,
                    )
                    .unwrap();
            }
            TurnPhase::CombatAttackerDecision => {
                state.play_wire(catalogs, ruleset, &press(), &mut rng).unwrap();
                break;
            }
            TurnPhase::CombatAaaCasualties => {
                panic!("AAA must not fire after round 1");
            }
            other => panic!("unexpected phase {other:?}"),
        }
    }

    if state.active_battle.is_some() {
        assert_ne!(state.phase, TurnPhase::CombatAaaCasualties);
        assert!(state.active_battle.as_ref().unwrap().round >= 2);
    }
}

#[test]
fn attacker_win_captures_territory_and_capital_wallet() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "cap",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 15)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(6, 0, 1, 3), HitConstraint::Any, [])],
        vec![
            Territory::land("Home A", 2, BLUE).with_trait(TerritoryTrait::Capital),
            Territory::land("Home B", 2, BLUE),
        ],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 1)), (HOME_A, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("cap ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    // Seed chosen so attacker always hits and defender never does in general (attack 6).
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)), &mut rng).unwrap();

    // Force a decisive general round by clearing to attacker decision with known hits.
    // Walk the pipeline: no FS on infantry → general roll.
    loop {
        match state.phase {
            TurnPhase::CombatDefenderCasualties => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let casualties = if hits > 0 {
                    unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                } else {
                    Vec::new()
                };
                state.play_wire(catalogs, ruleset, &select_defender_casualties(casualties), &mut rng).unwrap();
            }
            TurnPhase::CombatAttackerCasualties => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                let casualties = if hits > 0 {
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                } else {
                    Vec::new()
                };
                state.play_wire(catalogs, ruleset, &select_attacker_casualties(casualties), &mut rng).unwrap();
            }
            TurnPhase::CombatAttackerDecision => {
                state.play_wire(catalogs, ruleset, &press(), &mut rng).unwrap();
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
            TurnPhase::CombatAttackerSubmerge
                | TurnPhase::CombatDefenderSubmerge
                | TurnPhase::CombatAaaCasualties
                | TurnPhase::CombatDefenderFirstStrikeCasualties
                | TurnPhase::CombatAttackerFirstStrikeCasualties
                | TurnPhase::CombatDefenderCasualties
                | TurnPhase::CombatAttackerCasualties
        ) {
            continue;
        }
    }

    assert_eq!(state.owner(TerritoryId::new(HOME_A)).unwrap().id, PowerId::new(RED));
    assert_eq!(state.ipc_of(PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)))), 0);
    assert!(state.ipc_of(PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))) >= 35); // 20 + 15 stolen
}

#[test]
fn air_only_win_does_not_capture_territory() {
    let mut rng = TestCombatRng::new();
    const FIGHTER: u16 = 0;
    const INFANTRY: u16 = 1;
    const FIELD: u16 = 0;

    let loaded = LoadedRuleset::from_parts(
        "air-only-no-capture",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![
            Unit::new("Fighter", UnitDomain::Air, CombatStats::new(6, 4, 4, 10), HitConstraint::Any, []),
            Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 0, 1, 3), HitConstraint::Any, []),
        ],
        vec![Territory::land("Field", 2, BLUE)],
        vec![],
        Vec::<(u16, u16)>::new(),
        vec![(FIELD, wire_stack_aircraft(RED, FIGHTER, 1, 4)), (FIELD, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("air-only-no-capture ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatSelectBattle;
    resolve_regular_battle_to_noncombat(&mut state, catalogs, ruleset, TerritoryId::new(FIELD), FIGHTER, INFANTRY, &mut rng);

    assert_eq!(state.owner(TerritoryId::new(FIELD)).unwrap().id, PowerId::new(BLUE));
    let fighters: u16 = state
        .board
        .stacks_in(TerritoryId::new(FIELD))
        .iter()
        .filter(|s| s.power.id == PowerId::new(RED) && s.unit.domain == UnitDomain::Air)
        .map(|s| s.count)
        .sum();
    assert_eq!(fighters, 1);
    let defenders: u16 = state.board.stacks_in(TerritoryId::new(FIELD)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
    assert_eq!(defenders, 0);
}

#[test]
fn retreat_moves_attackers_to_adjacent_territory() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "retreat-combat-flow",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        // Zero combat values so the first round reaches press/retreat with both sides intact.
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(0, 0, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("retreat-combat-flow ruleset");
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let mut state = GameState::from_loaded(catalogs, ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_B)), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);
    state.play_wire(catalogs, ruleset, &retreat(TerritoryId::new(HOME_A)), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let red_in_a: u16 = state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
    assert!(red_in_a > 0);
}

#[test]
fn wiped_defenders_skip_press_retreat_after_attacker_casualties() {
    let mut rng = TestCombatRng::new();
    let loaded = LoadedRuleset::from_parts(
        "no-retreat-when-won",
        vec![Alliance::new("Axis"), Alliance::new("Allies")],
        vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
        vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(6, 6, 1, 3), HitConstraint::Any, [])],
        vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))],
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
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_B)), &mut rng).unwrap();

    assert_eq!(state.phase, TurnPhase::CombatDefenderCasualties);
    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
    assert!(hits >= 1);
    state
        .play_wire(
            catalogs,
            ruleset,
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1))),
            &mut rng,
        )
        .unwrap();

    match state.phase {
        TurnPhase::CombatAttackerCasualties => {
            let def_hits = state.active_battle.as_ref().unwrap().defender_hits.total();
            state
                .play_wire(
                    catalogs,
                    ruleset,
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
        TurnPhase::CombatAttackerDecision => panic!("press/retreat must not be offered after defenders are wiped"),
        other => panic!("unexpected phase {other:?}"),
    }

    assert!(state.active_battle.is_none());
    assert_ne!(state.phase, TurnPhase::CombatAttackerDecision);
    assert_eq!(state.owner(TerritoryId::new(HOME_B)).unwrap().id, PowerId::new(RED));
}

#[test]
fn same_master_seed_replays_the_same_combat() {
    fn run_combat<'a>(catalogs: &'a Catalogs, ruleset: &'a Ruleset, master: [u8; 32]) -> (GameState<'a>, Vec<RollSeed>) {
        let mut source = TestCombatRng::from_master(master);
        let mut roll_log = Vec::new();
        let mut rng = RecordingRng {
            inner: &mut source,
            log: &mut roll_log,
        };
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatSelectBattle;
        state.play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)), &mut rng).unwrap();
        // Real dice, so hits vary run to run; each side gives up as many infantry as it has left.
        let infantry_left = |state: &GameState<'_>, power: u16| -> u16 {
            state
                .board
                .stacks_in(TerritoryId::new(HOME_A))
                .iter()
                .filter(|s| s.power.id == PowerId::new(power) && s.unit.id == UnitId::new(INFANTRY))
                .map(|s| s.count)
                .sum()
        };
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total().min(infantry_left(&state, BLUE));
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &select_defender_casualties(if hits > 0 {
                                unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total().min(infantry_left(&state, RED));
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &select_attacker_casualties(if hits > 0 {
                                unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                            } else {
                                Vec::new()
                            }),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    state.play_wire(catalogs, ruleset, &press(), &mut rng).unwrap();
                }
                other => panic!("unexpected phase {other:?}"),
            }
        }
        drop(rng);
        (state, roll_log)
    }

    let loaded = contested_land_loaded();
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;
    let (a, a_log) = run_combat(catalogs, ruleset, [42u8; 32]);
    let (b, b_log) = run_combat(catalogs, ruleset, [42u8; 32]);
    assert_eq!(a.board, b.board);
    assert_eq!(a.control, b.control);
    assert_eq!(a.ipc, b.ipc);
    assert_eq!(a_log, b_log, "same master seed mints the same batch sub-seeds");
    assert!(!a_log.is_empty(), "a fought battle publishes at least one batch seed");

    // A different master seed drives different dice, so the published log differs too.
    let (_, other_log) = run_combat(catalogs, ruleset, [43u8; 32]);
    assert_ne!(a_log, other_log);
}
