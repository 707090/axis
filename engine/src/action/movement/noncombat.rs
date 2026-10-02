use super::air_landing::check_air_noncombat_destination;
use super::error::MovementError;
use super::path::{check_destination_passable, check_path_intermediates_passable, is_valid_travel_destination, plan_unit_move_path};
use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{UnitMove, UnitMoves};
use crate::domain::state::GameState;

/// Plan a single noncombat move with `other_moves` as sibling context (ACC capacity, etc.).
pub(super) fn plan_noncombat_move_order(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    unit_move: &UnitMove<'_>,
    other_moves: &UnitMoves<'_>,
) -> Result<(), MovementError> {
    if unit_move.destination_layer != crate::domain::stack::BoardLayer::Default {
        return Err(MovementError::InvalidDestinationLayer {
            layer: unit_move.destination_layer,
        });
    }
    plan_unit_move_path(state, board, unit_move, TurnPhase::NoncombatMove)?;
    check_path_intermediates_passable(state, unit_move, false)?;
    check_destination_passable(unit_move)?;
    // TODO: This currently allows noncombat into enemy transport. Is that actually allowed?
    if !is_valid_travel_destination(
        state,
        unit_move.origin,
        unit_move.destination(),
        &unit_move.stack,
        TurnPhase::NoncombatMove,
        false,
    ) {
        return Err(MovementError::InvalidMovementDestination(unit_move.destination().id));
    }
    if unit_move.stack.spends_fuel() {
        let mut batch = other_moves.moves.clone();
        batch.push(unit_move.clone());
        check_air_noncombat_destination(state, board, &UnitMoves::new(batch), unit_move)?;
    }
    Ok(())
}

pub(super) fn plan_noncombat_moves(state: &GameState<'_>, board: &BoardTopology<'_>, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    for (index, unit_move) in movement.moves.iter().enumerate() {
        let other = UnitMoves::new(movement.moves.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, m)| m.clone()).collect());
        plan_noncombat_move_order(state, board, unit_move, &other)?;
    }
    let mut scratch = state.clone();
    for unit_move in &movement.moves {
        scratch.board.take_stack_for_move(unit_move.origin.id, &unit_move.stack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use std::collections::BTreeMap;

    use crate::domain::ruleset::test::GameConfigBuilder;

    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::test::{combat_move, empty_combat_move, empty_noncombat_move, noncombat_move, purchase_orders};
    use crate::domain::api::convert::test::{
        empty_purchases, wire_load, wire_move_new, wire_move_with_actions, wire_stack_aircraft, wire_stack_carrier, wire_stack_new, wire_unload,
    };
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Power, Territory, Unit, UnitDomain};
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::combat::test::resolve_regular_battle_to_noncombat;
    use crate::domain::phase::TurnPhase;
    use crate::domain::ruleset::test::{air_fuel_red_vs_blue_config, air_sea_landing_config, two_land_config, two_land_red_vs_blue_config};
    use crate::domain::stack::test::{air_fuel_in_carrier_cargo, air_fuel_on_map, red_fighter_fuel};
    use crate::domain::state::GameState;
    use crate::random::test::TestCombatRng;

    #[test]
    fn noncombat_move_along_path_relocates_units() {
        let mut rng = TestCombatRng::new();
        let game_config = two_land_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap();

        let a = state.board.stacks_in(TerritoryId::new(HOME_A));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].count, 1);
        assert!(!a[0].moved);
        let b = state.board.stacks_in(TerritoryId::new(HOME_B));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count, 2);
        assert!(!b[0].moved);
        assert_eq!(b[0].power.id, PowerId::new(RED));
    }

    #[test]
    fn rejects_noncombat_air_move_to_enemy_land() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(WESTLAND)))
        );
    }

    #[test]
    fn allows_noncombat_air_move_through_enemy_land() {
        let mut rng = TestCombatRng::new();
        const RED_SHORE: u16 = 0;
        const ENEMY: u16 = 1;
        const RED_INLAND: u16 = 2;
        const AIR_FIGHTER: u16 = 0;
        let game_config = GameConfigBuilder::new("air-through-enemy")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(1, BLUE), Territory::land(2, RED)])
            .edges([(RED_SHORE, ENEMY), (ENEMY, RED_INLAND)])
            .stacks([(RED_SHORE, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))])
            .expect_build("air-through-enemy ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([RED_SHORE, ENEMY, RED_INLAND], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, RED_INLAND), Some(2));
    }

    #[test]
    fn allows_noncombat_air_landing_at_sea_with_friendly_carrier_despite_hostile_warships() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        let game_config = air_sea_landing_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([0u16, 1], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), Some(3));
        assert!(air_fuel_on_map(&state, 1).is_none());
    }

    #[test]
    fn rejects_noncombat_air_landing_at_sea_without_actual_carrier() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const HOME: u16 = 0;
        const SEA_A: u16 = 1;
        const SEA_B: u16 = 2;
        const SEA_C: u16 = 3;
        let game_config = GameConfigBuilder::new("noncombat-no-actual-acc")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
            .catalog_territories(vec![Territory::land(2, RED), Territory::sea(), Territory::sea(), Territory::sea()])
            .edges([(HOME, SEA_A), (SEA_A, SEA_B), (SEA_B, SEA_C)])
            .stacks([(HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)), (SEA_A, wire_stack_new(RED, CARRIER, 1))])
            .expect_build("noncombat-no-actual-acc ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME, SEA_A, SEA_B, SEA_C], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoAircraftLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(SEA_C),
                remaining: 1,
            })
        );
    }

    #[test]
    fn noncombat_air_mid_path_needs_landing_when_carrier_still_in_range() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const HOME: u16 = 0;
        const SEA_A: u16 = 1;
        const SEA_B: u16 = 2;
        let game_config = GameConfigBuilder::new("noncombat-needs-landing")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
            .catalog_territories(vec![Territory::land(2, RED), Territory::sea(), Territory::sea()])
            .edges([(HOME, SEA_A), (SEA_A, SEA_B)])
            .stacks([(HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)), (SEA_A, wire_stack_new(RED, CARRIER, 1))])
            .expect_build("noncombat-needs-landing ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME, SEA_A, SEA_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NeedsContinuationAircraftLanding {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(SEA_B),
                remaining: 2,
            })
        );
    }

    #[test]
    fn allows_noncombat_air_landing_with_incoming_carrier_in_same_batch() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const HOME: u16 = 0;
        const SEA_A: u16 = 1;
        const SEA_B: u16 = 2;
        let game_config = GameConfigBuilder::new("noncombat-incoming-acc")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units(vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)])
            .catalog_territories(vec![Territory::land(2, RED), Territory::sea(), Territory::sea()])
            .edges([(HOME, SEA_A), (SEA_A, SEA_B)])
            .stacks([(HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)), (SEA_A, wire_stack_new(RED, CARRIER, 1))])
            .expect_build("noncombat-incoming-acc ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![
                    wire_move_new([SEA_A, SEA_B], wire_stack_new(RED, CARRIER, 1)),
                    wire_move_new([HOME, SEA_A, SEA_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(air_fuel_in_carrier_cargo(&state, SEA_B), Some(2));
    }

    #[test]
    fn rejects_unlanded_aircraft_on_sea_after_noncombat_move() {
        let mut rng = TestCombatRng::new();
        const SEA: u16 = 0;
        const HOME: u16 = 1;
        const AIR_FIGHTER: u16 = 0;
        let game_config = GameConfigBuilder::new("sea-fighter")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_FIGHTER])
            .catalog_territories(vec![Territory::sea(), Territory::land(2, RED)])
            .edges([(SEA, HOME)])
            .stacks([(SEA, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))])
            .expect_build("sea-fighter ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_orders(empty_purchases()),
                &mut rng,
            )
            .unwrap();
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();

        let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AirNotLanded {
                unit: UnitId::new(AIR_FIGHTER),
                territory: TerritoryId::new(SEA),
            })
        );
    }

    #[test]
    fn rejects_unmoved_aircraft_on_enemy_land_after_noncombat() {
        let mut rng = TestCombatRng::new();
        rng.force_rolls_cycling([HIT, MISS]);
        let game_config = air_fuel_red_vs_blue_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_orders(empty_purchases()),
                &mut rng,
            )
            .unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(HOME_B), AIR_FIGHTER, BLUE_INFANTRY, &mut rng);

        let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AirNotLanded {
                unit: UnitId::new(AIR_FIGHTER),
                territory: TerritoryId::new(HOME_B),
            })
        );
    }

    #[test]
    fn rejects_unmoved_aircraft_on_captured_land_after_noncombat() {
        let mut rng = TestCombatRng::new();
        rng.force_rolls_cycling([HIT, HIT, MISS]);
        const AIR_FIGHTER: u16 = 0;
        const INFANTRY: u16 = 1;
        let game_config = GameConfigBuilder::new("ncm-air-on-captured-land")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_FIGHTER, &UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
            .edges([(HOME_A, HOME_B)])
            .stacks([
                (HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
                (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
            ])
            .expect_build("ncm-air-on-captured-land ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_orders(empty_purchases()),
                &mut rng,
            )
            .unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(HOME_B), INFANTRY, INFANTRY, &mut rng);

        let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_noncombat_move(), &mut rng).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AirNotLanded {
                unit: UnitId::new(AIR_FIGHTER),
                territory: TerritoryId::new(HOME_B),
            })
        );
    }

    #[test]
    fn allows_aircraft_on_ally_land_after_noncombat_move() {
        let mut rng = TestCombatRng::new();
        rng.force_rolls_cycling([HIT, MISS]);
        let game_config = air_fuel_red_vs_blue_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_orders(empty_purchases()),
                &mut rng,
            )
            .unwrap();
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(HOME_B), AIR_FIGHTER, BLUE_INFANTRY, &mut rng);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 3))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
        assert_eq!(air_fuel_on_map(&state, HOME_A), Some(2));
    }

    #[test]
    fn noncombat_rejects_already_moved_stacks() {
        let mut rng = TestCombatRng::new();
        let game_config = two_land_red_vs_blue_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap();

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: TerritoryId::new(HOME_B),
                unit: UnitId::new(INFANTRY),
            })
        );
    }

    #[test]
    fn fighting_without_combat_move_blocks_noncombat() {
        let mut rng = TestCombatRng::new();
        rng.constant(HIT);
        let game_config = GameConfigBuilder::new("fight-no-cm-blocks-ncm")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, RED)])
            .edges([(HOME_A, HOME_B), (HOME_A, HOME_C)])
            .stacks([
                (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
                (HOME_A, wire_stack_new(BLUE, INFANTRY, 1)),
                (HOME_C, wire_stack_new(RED, INFANTRY, 1)),
            ])
            .expect_build("fight-no-cm-blocks-ncm ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap();
        assert!(
            state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power.id == PowerId::new(RED)).all(|s| !s.moved),
            "staying to fight must not set moved until combat resolves"
        );

        resolve_regular_battle_to_noncombat(&mut state, &catalogs, &ruleset, TerritoryId::new(HOME_A), INFANTRY, INFANTRY, &mut rng);

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_C], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: TerritoryId::new(HOME_A),
                unit: UnitId::new(INFANTRY),
            })
        );

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_C, HOME_A], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::Mobilization);
    }

    /// UI copies board stacks into move orders, including `moved: true` after combat move.
    #[test]
    fn noncombat_rejects_already_moved_when_order_echoes_moved_flag() {
        let mut rng = TestCombatRng::new();
        let game_config = two_land_red_vs_blue_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap();

        let mut echoed = wire_stack_new(RED, INFANTRY, 1);
        echoed.moved = Some(true);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], echoed)]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: TerritoryId::new(HOME_B),
                unit: UnitId::new(INFANTRY),
            })
        );
    }

    #[test]
    fn rejects_non_adjacent_path() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfigBuilder::new("non-adjacent")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(1, RED), Territory::land(1, RED), Territory::land(1, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("non-adjacent ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([0u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::NotAdjacent { .. })));
    }

    #[test]
    fn rejects_move_through_enemy_territory() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfigBuilder::new("enemy-on-path")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("enemy-on-path ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_move_through_co_allied_territory() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfigBuilder::new("co-allied-path")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([
                (PowerId::new(0), Power::new(AXIS, 20)),
                (PowerId::new(1), Power::new(AXIS, 20)),
            ]))
            .units(vec![Unit::new(UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, 1u16), Territory::land(2, RED)])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("co-allied-path ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap();

        assert!(state.board.stacks_in(TerritoryId::new(0)).is_empty());
        assert_eq!(state.board.stacks_in(TerritoryId::new(2))[0].count, 1);
    }

    #[test]
    fn rejects_noncombat_into_enemy_territory() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfigBuilder::new("enemy-destination")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY])
            .catalog_territories(vec![Territory::land(2, RED), Territory::land(2, BLUE)])
            .edges([(HOME_A, HOME_B)])
            .stacks([(HOME_A, wire_stack_new(RED, INFANTRY, 1))])
            .expect_build("enemy-destination ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    #[test]
    fn rejects_noncombat_through_sea_zone_with_hostile_surface_warships() {
        let mut rng = TestCombatRng::new();
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let game_config = GameConfigBuilder::new("blocked-sea-path")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_TRANSPORT, &UNIT_DESTROYER])
            .catalog_territories(vec![Territory::sea(), Territory::sea(), Territory::sea()])
            .edges([(0u16, 1u16), (1u16, 2u16)])
            .stacks([(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))])
            .expect_build("blocked-sea-path ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    /// Valid first move must not stick when a later move fails during commit-time load/unload checks.
    #[test]
    fn errored_noncombat_orders_leave_board_unchanged() {
        let mut rng = TestCombatRng::new();
        const INF: u16 = 0;
        const TRANSPORT: u16 = 1;
        const LAND_A: u16 = 0;
        const LAND_C: u16 = 1;
        const SEA: u16 = 2;
        const ENEMY: u16 = 3;
        let game_config = GameConfigBuilder::new("atomic-ncm-orders")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
            .catalog_territories(vec![
                Territory::land(1, RED),
                Territory::land(1, RED),
                Territory::sea(),
                Territory::land(1, BLUE),
            ])
            .edges([(LAND_A, LAND_C), (LAND_A, SEA), (SEA, ENEMY)])
            .stacks([(LAND_A, wire_stack_new(RED, INF, 2)), (SEA, wire_stack_carrier(RED, TRANSPORT, Vec::new()))])
            .expect_build("atomic-ncm-orders ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;
        let before = state.clone();

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &noncombat_move(vec![
                    // First move is otherwise legal.
                    wire_move_new([LAND_A, LAND_C], wire_stack_new(RED, INF, 1)),
                    // Load succeeds at commit time; unload onto enemy fails — must not keep the infantry move.
                    wire_move_with_actions(
                        SEA,
                        [wire_load(LAND_A, wire_stack_new(RED, INF, 1)), wire_unload(ENEMY)],
                        wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                    ),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::UnloadToNonFriendlyInNoncombat {
                territory: TerritoryId::new(ENEMY)
            })
        );
        assert_eq!(state.board, before.board, "failed noncombat orders must not relocate any stacks");
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
    }
}
