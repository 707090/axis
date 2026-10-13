//! Stranded defending-fighter landing phase (carrier destroyed / one-space land).

use axis_engine::action::movement::stranded_aircraft_owners;
use axis_engine::action::{MovementError, NextPhaseError};
use axis_engine::domain::api::convert::test::{
    empty_combat_move, empty_stranded_aircraft_landing, press, resolve_combat, select_attacker_casualties, select_defender_casualties,
    stranded_aircraft_landing,
};
use axis_engine::domain::api::convert::test::{unit_stacks_single, wire_move_new, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Power, Territory, UnitDomain};
use axis_engine::domain::catalog::test::*;
use axis_engine::domain::catalog::{PowerId, Resolve, TerritoryId, UnitId};
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestGameRng;
use std::collections::BTreeMap;

const DESTROYER: u16 = 0;
const AIR_FIGHTER: u16 = 1;
const CARRIER: u16 = 2;
const SEA: u16 = 0;
const BLUE_LAND: u16 = 1;
const GREEN: u16 = 2;
const SEA_B: u16 = 2;
const GREEN_LAND: u16 = 3;

fn power_green(starting_ipc: u16) -> Power {
    Power::new(ALLIES, starting_ipc)
}

/// Contested sea with a defending carrier (fighter in cargo) next to friendly land.
fn carrier_fighter_sea_config() -> GameConfig {
    GameConfigBuilder::new("stranded-carrier-fighter")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units(vec![UNIT_DESTROYER.clone(), UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE)])
        .edges([(SEA, BLUE_LAND)])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA,
                wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4))),
            ),
        ])
        .expect_build("stranded-carrier-fighter ruleset")
}

/// Sink the defending carrier in round 1; mutual annihilation of the destroyer vs fighter avoided by
/// assigning the carrier (not the fighter) as the defender casualty and the destroyer as the
/// attacker casualty so the fighter remains free on the sea.
fn resolve_sink_carrier_fighter_survives<'a>(
    state: &mut GameState,
    catalogs: &'a axis_engine::domain::catalog::Catalogs,
    ruleset: &axis_engine::domain::ruleset::Ruleset,
) {
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, HIT]);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
    state
        .play_wire(
            &catalogs,
            ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat(TerritoryId::new(SEA)),
            &mut rng,
        )
        .unwrap();

    // Defender aircraft take off before casualties.
    assert!(
        state.board.stacks_in(TerritoryId::new(SEA)).iter().any(|s| s.unit.resolve(&catalogs).domain == UnitDomain::Air && s.power == PowerId::new(BLUE)),
        "fighter should be free on the sea after battle opens"
    );

    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                assert!(hits >= 1, "expected at least one attacker hit to sink the carrier");
                state
                    .play_wire(
                        &catalogs,
                        ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, CARRIER, 1))),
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
                assert!(hits >= 1, "expected defender hit to remove the destroyer");
                state
                    .play_wire(
                        &catalogs,
                        ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_attacker_casualties(unit_stacks_single(wire_stack_new(RED, DESTROYER, 1))),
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
}

#[test]
fn sunk_carrier_leaves_launched_fighter_for_stranded_landing_then_noncombat() {
    let game_config = carrier_fighter_sea_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    resolve_sink_carrier_fighter_survives(&mut state, &catalogs, &ruleset);

    let fighter = state
        .board
        .stacks_in(TerritoryId::new(SEA))
        .iter()
        .find(|s| s.unit == UnitId::new(AIR_FIGHTER) && s.power == PowerId::new(BLUE))
        .cloned()
        .expect("fighter remains on the sea board after launch and carrier sink");
    assert!(state.board.stacks_in(TerritoryId::new(SEA)).iter().all(|s| s.unit != UnitId::new(CARRIER)));
    assert_eq!(state.phase, TurnPhase::StrandedAircraftLanding { power: PowerId::new(BLUE) });
    assert_eq!(state.acting_power().id, PowerId::new(BLUE));
    assert_eq!(state.current_power().id, PowerId::new(RED));

    let mut rng = TestGameRng::new();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &stranded_aircraft_landing(vec![wire_move_new(
                [SEA, BLUE_LAND],
                wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, fighter.abilities(&catalogs).fuel().unwrap_or(1)),
            )]),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(SEA)).iter().all(|s| s.unit.resolve(&catalogs).domain != UnitDomain::Air));
    assert!(state.board.stacks_in(TerritoryId::new(BLUE_LAND)).iter().any(|s| s.unit == UnitId::new(AIR_FIGHTER) && s.power == PowerId::new(BLUE)));
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.acting_power().id, PowerId::new(RED));
}

#[test]
fn same_sea_friendly_carrier_restows_without_stranded_phase() {
    let game_config = GameConfigBuilder::new("stranded-second-carrier")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units(vec![UNIT_DESTROYER.clone(), UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE)])
        .edges([(SEA, BLUE_LAND)])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA,
                wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4))),
            ),
            (SEA, wire_stack_carrier(BLUE, CARRIER, Vec::new())),
        ])
        .expect_build("stranded-second-carrier ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    resolve_sink_carrier_fighter_survives(&mut state, &catalogs, &ruleset);

    // Same-sea carrier capacity is a safe landing — restow skips the stranded phase.
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(
        state
            .board
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .any(|s| s.unit == UnitId::new(CARRIER) && s.abilities(&catalogs).cargo().is_some_and(|c| c.iter().any(|u| u.unit == UnitId::new(AIR_FIGHTER)))),
        "fighter should restow onto the remaining friendly carrier"
    );
}

#[test]
fn same_sea_carrier_without_enough_capacity_leaves_fighter_stranded() {
    use axis_engine::domain::api::openapi_gen::{CargoLayout, CargoSlot, CombatStats, HitConstraint, Unit, UnitAbility, UnitFilter, UnitFilterInclude};

    // Capacity-1 carrier: presence of an ACC is not enough when slots cannot cover all free fighters.
    let carrier_cap1 = Unit::new(
        UnitDomain::Sea,
        CombatStats::new(1, 2, 2, 14),
        HitConstraint::Any,
        [UnitAbility::cargo([CargoLayout {
            slots: vec![CargoSlot {
                min: 0,
                max: 1,
                filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![AIR_FIGHTER] }),
            }],
        }])],
    );
    let game_config = GameConfigBuilder::new("stranded-capacity-short")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units(vec![
            UNIT_DESTROYER.clone(),
            UNIT_FIGHTER.clone(),
            carrier_for_fighter(AIR_FIGHTER),
            carrier_cap1,
        ])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE)])
        .edges([(SEA, BLUE_LAND)])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA,
                wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 2, 4))),
            ),
            (SEA, wire_stack_carrier(BLUE, 3u16, Vec::new())),
        ])
        .expect_build("stranded-capacity-short ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    resolve_sink_carrier_fighter_survives(&mut state, &catalogs, &ruleset);

    // One fighter restows onto the capacity-1 carrier; the other remains free and stranded.
    assert_eq!(state.phase, TurnPhase::StrandedAircraftLanding { power: PowerId::new(BLUE) });
    let free_fighters: u16 = state
        .board
        .stacks_in(TerritoryId::new(SEA))
        .iter()
        .filter(|s| s.unit == UnitId::new(AIR_FIGHTER) && s.power == PowerId::new(BLUE))
        .map(|s| s.count)
        .sum();
    assert_eq!(free_fighters, 1, "one fighter should remain free after partial restow");
    assert!(
        state
            .board
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .any(|s| s.unit == UnitId::new(3) && s.abilities(&catalogs).cargo().is_some_and(|c| c.iter().any(|u| u.unit == UnitId::new(AIR_FIGHTER)))),
        "capacity-1 carrier should have restowed one fighter"
    );
}

#[test]
fn stranded_action_errors_when_no_stranded_aircraft() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::StrandedAircraftLanding {
        power: state.current_power().id,
    };
    let err = state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &empty_stranded_aircraft_landing(),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::MovementError(MovementError::NoStrandedAircraft));
}

#[test]
fn stranded_fighter_destroyed_when_no_legal_landing() {
    let game_config = GameConfigBuilder::new("stranded-no-landing")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([(PowerId::new(0), power_red(20)), (PowerId::new(1), power_blue(20))]))
        .units(vec![UNIT_DESTROYER.clone(), UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, RED)])
        .edges([(SEA, BLUE_LAND)])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA,
                wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4))),
            ),
        ])
        .expect_build("stranded-no-landing ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);

    resolve_sink_carrier_fighter_survives(&mut state, &catalogs, &ruleset);
    assert_eq!(state.phase, TurnPhase::StrandedAircraftLanding { power: PowerId::new(BLUE) });
    assert!(state.board.stacks_in(TerritoryId::new(SEA)).iter().any(|s| s.unit == UnitId::new(AIR_FIGHTER)));

    let mut rng = TestGameRng::new();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &empty_stranded_aircraft_landing(),
            &mut rng,
        )
        .unwrap();

    assert!(state.board.stacks_in(TerritoryId::new(SEA)).iter().all(|s| s.unit != UnitId::new(AIR_FIGHTER)));
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn no_stranded_fighters_skips_directly_to_noncombat() {
    let mut rng = TestGameRng::new();
    let game_config = GameConfig::example_tiny();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert!(stranded_aircraft_owners(&state.control, &state.board, state.current_power().id, &state.catalogs).is_empty());
}

#[test]
fn two_powers_each_get_stranded_landing_before_attacker_noncombat() {
    let game_config = GameConfigBuilder::new("stranded-two-powers")
        .alliances(alliances_axis_allies())
        .powers(BTreeMap::from([
            (PowerId::new(0), power_red(20)),
            (PowerId::new(1), power_blue(20)),
            (PowerId::new(2), power_green(20)),
        ]))
        .units(vec![UNIT_DESTROYER.clone(), UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
        .catalog_territories(vec![Territory::sea(), Territory::land(1, BLUE), Territory::sea(), Territory::land(1, GREEN)])
        .edges([(SEA, BLUE_LAND), (SEA_B, GREEN_LAND)])
        .stacks([
            (SEA, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA,
                wire_stack_carrier(BLUE, CARRIER, unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4))),
            ),
            (SEA_B, wire_stack_new(RED, DESTROYER, 1)),
            (
                SEA_B,
                wire_stack_carrier(GREEN, CARRIER, unit_stacks_single(wire_stack_aircraft(GREEN, AIR_FIGHTER, 1, 4))),
            ),
        ])
        .expect_build("stranded-two-powers ruleset");
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    let mut rng = TestGameRng::new();
    rng.force_rolls_cycling([HIT, HIT, HIT, HIT]);

    state.phase = TurnPhase::CombatMove;
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle);

    for sea in [SEA, SEA_B] {
        let defender = if sea == SEA { BLUE } else { GREEN };
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &resolve_combat(TerritoryId::new(sea)),
                &mut rng,
            )
            .unwrap();
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::Combat {
                    step:
                        CombatStep::Casualties {
                            battleside: BattleSide::Defender,
                            firststrike: false,
                        },
                } => {
                    state
                        .play_wire(
                            &catalogs,
                            &ruleset,
                            &GameConfigOptionalRules::default(),
                            &select_defender_casualties(unit_stacks_single(wire_stack_new(defender, CARRIER, 1))),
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
                    state
                        .play_wire(
                            &catalogs,
                            &ruleset,
                            &GameConfigOptionalRules::default(),
                            &select_attacker_casualties(unit_stacks_single(wire_stack_new(RED, DESTROYER, 1))),
                            &mut rng,
                        )
                        .unwrap();
                }
                TurnPhase::Combat {
                    step: CombatStep::AttackerDecision,
                } => {
                    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), &mut rng).unwrap();
                }
                other => panic!("unexpected phase {other:?} for sea {sea}"),
            }
        }
    }

    assert_eq!(state.phase, TurnPhase::StrandedAircraftLanding { power: PowerId::new(BLUE) });
    assert_eq!(state.acting_power().id, PowerId::new(BLUE), "lowest id stranded owner acts first");

    let blue_fuel = state
        .board
        .stacks_in(TerritoryId::new(SEA))
        .iter()
        .find(|s| s.unit == UnitId::new(AIR_FIGHTER) && s.power == PowerId::new(BLUE))
        .and_then(|s| s.abilities(&catalogs).fuel())
        .unwrap_or(1);
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &stranded_aircraft_landing(vec![wire_move_new([SEA, BLUE_LAND], wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, blue_fuel))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::StrandedAircraftLanding { power: PowerId::new(GREEN) });
    assert_eq!(state.acting_power().id, PowerId::new(GREEN));

    let green_fuel = state
        .board
        .stacks_in(TerritoryId::new(SEA_B))
        .iter()
        .find(|s| s.unit == UnitId::new(AIR_FIGHTER) && s.power == PowerId::new(GREEN))
        .and_then(|s| s.abilities(&catalogs).fuel())
        .unwrap_or(1);
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &stranded_aircraft_landing(vec![wire_move_new([SEA_B, GREEN_LAND], wire_stack_aircraft(GREEN, AIR_FIGHTER, 1, green_fuel))]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(state.acting_power().id, PowerId::new(RED));
}
