use super::air_landing::check_air_noncombat_destination;
use super::error::MovementError;
use super::path::{check_destination_passable, check_path_intermediates_passable, is_valid_travel_destination, plan_unit_move_path};
use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;

pub(super) fn plan_noncombat_moves(state: &GameState<'_>, board: &BoardTopology<'_>, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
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
            check_air_noncombat_destination(state, board, movement, unit_move)?;
        }
    }
    let mut scratch = state.clone();
    for unit_move in &movement.moves {
        scratch.board.take_stack_for_move(unit_move.origin.id, &unit_move.stack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::{MovementError, NextPhaseError};
    use crate::domain::api::convert::{empty_purchases, wire_move_new, wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Power, Territory, Unit, UnitDomain};
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::state::GameState;
    use crate::random::TestCombatRng;
    use crate::test_support::ids::*;
    use crate::test_support::{
        HIT, MISS, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, air_fuel_in_carrier_cargo, air_fuel_on_map, air_fuel_red_vs_blue_loaded,
        air_sea_landing_loaded, alliances_axis, alliances_axis_allies, carrier_for_fighter, combat_move, empty_combat_move, empty_noncombat_move,
        noncombat_move, powers_red, powers_red_blue, purchase_orders, red_fighter_fuel, resolve_regular_battle_to_noncombat, two_land_loaded,
        two_land_red_vs_blue_loaded,
    };

    #[test]
    fn noncombat_move_along_path_relocates_units() {
        let mut rng = TestCombatRng::new();
        let loaded = two_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;

        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "air-through-enemy",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_FIGHTER.clone()],
            vec![
                Territory::land("Red Shore", 2, RED),
                Territory::land("Enemy Strip", 1, BLUE),
                Territory::land("Red Inland", 2, RED),
            ],
            vec![],
            vec![(RED_SHORE, ENEMY), (ENEMY, RED_INLAND)],
            vec![(RED_SHORE, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-through-enemy ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = air_sea_landing_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "noncombat-no-actual-acc",
            alliances_axis(),
            powers_red(),
            vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)],
            vec![
                Territory::land("Home", 2, RED),
                Territory::sea("Sea A"),
                Territory::sea("Sea B"),
                Territory::sea("Sea C"),
            ],
            vec![],
            vec![(HOME, SEA_A), (SEA_A, SEA_B), (SEA_B, SEA_C)],
            vec![(HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)), (SEA_A, wire_stack_new(RED, CARRIER, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("noncombat-no-actual-acc ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([HOME, SEA_A, SEA_B, SEA_C], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidAirLandingDestination(TerritoryId::new(SEA_C)))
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
        let loaded = LoadedRuleset::from_parts(
            "noncombat-incoming-acc",
            alliances_axis(),
            powers_red(),
            vec![UNIT_FIGHTER.clone(), carrier_for_fighter(AIR_FIGHTER)],
            vec![Territory::land("Home", 2, RED), Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(HOME, SEA_A), (SEA_A, SEA_B)],
            vec![(HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)), (SEA_A, wire_stack_new(RED, CARRIER, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("noncombat-incoming-acc ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "sea-fighter",
            alliances_axis(),
            powers_red(),
            vec![UNIT_FIGHTER.clone()],
            vec![Territory::sea("Open Sea"), Territory::land("Home", 2, RED)],
            vec![],
            vec![(SEA, HOME)],
            vec![(SEA, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea-fighter ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);

        state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();

        let err = state.play_wire(catalogs, &ruleset, &empty_noncombat_move(), &mut rng).unwrap_err();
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
        let loaded = air_fuel_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, catalogs, &ruleset, TerritoryId::new(HOME_B), AIR_FIGHTER, BLUE_INFANTRY, &mut rng);

        let err = state.play_wire(catalogs, &ruleset, &empty_noncombat_move(), &mut rng).unwrap_err();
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
        let loaded = LoadedRuleset::from_parts(
            "ncm-air-on-captured-land",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_FIGHTER.clone(), UNIT_INFANTRY.clone()],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
                (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("ncm-air-on-captured-land ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);

        state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![
                    wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 1)),
                    wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, catalogs, &ruleset, TerritoryId::new(HOME_B), INFANTRY, INFANTRY, &mut rng);

        let err = state.play_wire(catalogs, &ruleset, &empty_noncombat_move(), &mut rng).unwrap_err();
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
        let loaded = air_fuel_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(&mut state, catalogs, &ruleset, TerritoryId::new(HOME_B), AIR_FIGHTER, BLUE_INFANTRY, &mut rng);
        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = two_land_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap();

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "fight-no-cm-blocks-ncm",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.clone()],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(HOME_A, HOME_B), (HOME_A, HOME_C)],
            vec![
                (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
                (HOME_A, wire_stack_new(BLUE, INFANTRY, 1)),
                (HOME_C, wire_stack_new(RED, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("fight-no-cm-blocks-ncm ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
        assert!(
            state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power.id == PowerId::new(RED)).all(|s| !s.moved),
            "staying to fight must not set moved until combat resolves"
        );

        resolve_regular_battle_to_noncombat(&mut state, catalogs, &ruleset, TerritoryId::new(HOME_A), INFANTRY, INFANTRY, &mut rng);

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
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
                catalogs,
                &ruleset,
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
        let loaded = two_land_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                &ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap();

        let mut echoed = wire_stack_new(RED, INFANTRY, 1);
        echoed.moved = Some(true);
        let err = state.play_wire(catalogs, &ruleset, &noncombat_move(vec![wire_move_new([HOME_B, HOME_A], echoed)]), &mut rng).unwrap_err();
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
        let loaded = LoadedRuleset::from_parts(
            "non-adjacent",
            alliances_axis(),
            powers_red(),
            vec![UNIT_INFANTRY.clone()],
            vec![Territory::land("A", 1, RED), Territory::land("B", 1, RED), Territory::land("C", 1, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("non-adjacent ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::MovementError(MovementError::NotAdjacent { .. })));
    }

    #[test]
    fn rejects_move_through_enemy_territory() {
        let mut rng = TestCombatRng::new();
        let loaded = LoadedRuleset::from_parts(
            "enemy-on-path",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("enemy-on-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }

    #[test]
    fn allows_move_through_co_allied_territory() {
        let mut rng = TestCombatRng::new();
        let loaded = LoadedRuleset::from_parts(
            "co-allied-path",
            alliances_axis(),
            vec![Power::new("Red", AXIS, 20), Power::new("Green", AXIS, 20)],
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 2, 3), HitConstraint::Any, [])],
            vec![
                Territory::land("Red Home", 2, RED),
                Territory::land("Green Home", 2, 1u16),
                Territory::land("Red Far", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("co-allied-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "enemy-destination",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.clone()],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("enemy-destination ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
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
        let loaded = LoadedRuleset::from_parts(
            "blocked-sea-path",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone()],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B"), Territory::sea("Sea C")],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blocked-sea-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                &ruleset,
                &noncombat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(1))));
    }
}
