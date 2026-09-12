use super::super::air_landing::check_air_combat_landing_reachable;
use super::super::combat_move::CombatMoveOrders;
use super::super::phase::TurnPhase;
use super::error::MovementError;
use super::path::{check_destination_passable, check_path_intermediates_passable, is_valid_travel_destination, plan_unit_move_path};
use crate::action::load::validate_unloading_to_hostile_land;
use crate::domain::UnitMove;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, TerritoryDef};
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;

use std::collections::BTreeSet;

fn plan_combat_move(
    unit_move: &UnitMove<'_>,
    all_moves: &UnitMoves<'_>,
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
) -> Result<(), MovementError> {
    if unit_move.stack.unit.has_ability(UnitAbilityTag::AntiAircraft) {
        return Err(MovementError::AntiAircraftCombatMove { unit: unit_move.stack.unit.id });
    }
    plan_unit_move_path(state, board, unit_move, TurnPhase::CombatMove)?;
    check_path_intermediates_passable(state, unit_move, true)?;
    check_destination_passable(unit_move)?;
    if unit_move.stack.spends_fuel() {
        check_air_combat_landing_reachable(state, catalogs, board, all_moves, unit_move)?;
    }
    Ok(())
}

fn plan_assault_moves(state: &GameState<'_>, catalogs: &Catalogs, board: &BoardTopology, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        plan_combat_move(unit_move, movement, state, catalogs, board)?;
        let amphibious_assault_from_sea = !unit_move.traveled() && validate_unloading_to_hostile_land(state, unit_move.path()).is_ok();
        if !amphibious_assault_from_sea
            && !is_valid_travel_destination(state, unit_move.origin, unit_move.destination(), &unit_move.stack, TurnPhase::CombatMove)
        {
            return Err(MovementError::InvalidMovementDestination(unit_move.destination().id));
        }
    }
    Ok(())
}

fn validate_all_sbrs_contain_at_least_one_bomber(orders: &CombatMoveOrders<'_>) -> Result<(), MovementError> {
    let mut bomber_destinations: BTreeSet<TerritoryDef<'_>> = BTreeSet::new();
    // Track all destinations with participating bombers.
    for unit_move in &orders.strategic_bombing.moves {
        if unit_move.stack.unit.has_ability(UnitAbilityTag::StrategicBomber) {
            bomber_destinations.insert(unit_move.destination());
        }
    }
    // Check all stack moves to make sure the destination has a participating bomber.
    for unit_move in &orders.strategic_bombing.moves {
        if !bomber_destinations.contains(&unit_move.destination()) {
            return Err(MovementError::NotBombingTarget(unit_move.destination().id));
        }
    }
    Ok(())
}

fn plan_strategic_bombing_moves(state: &GameState<'_>, catalogs: &Catalogs, board: &BoardTopology, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        plan_combat_move(unit_move, movement, state, catalogs, board)?;

        let dest = unit_move.destination();
        if !unit_move.stack.unit.has_ability(UnitAbilityTag::StrategicBomber) {
            return Err(MovementError::IneligibleForStructureAirspace(unit_move.stack.unit.id));
        }

        if dest.kind != TerritoryKind::Land {
            return Err(MovementError::NotBombingTarget(dest.id));
        }

        if !state.is_territory_hostile(dest, unit_move.stack.power) {
            return Err(MovementError::NotBombingTarget(dest.id));
        }

        let Some(placement) = state.structure_at(dest.id) else {
            return Err(MovementError::NotBombingTarget(dest.id));
        };
        if !has_bombing_target(placement) {
            return Err(MovementError::NotBombingTarget(dest.id));
        }
    }
    Ok(())
}

pub(super) fn plan_combat_move_orders(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    orders: &CombatMoveOrders<'_>,
) -> Result<(), MovementError> {
    plan_assault_moves(state, catalogs, board, &orders.assault)?;
    plan_strategic_bombing_moves(state, catalogs, board, &orders.strategic_bombing)?;
    validate_all_sbrs_contain_at_least_one_bomber(orders)?;
    let mut scratch = state.clone();
    for unit_move in &orders.strategic_bombing.moves {
        scratch.board.take_stack_for_move(unit_move.origin.id, &unit_move.stack)?;
    }
    for unit_move in &orders.assault.moves {
        scratch.board.take_stack_for_move(unit_move.origin.id, &unit_move.stack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::action::{BattleKind, MovementError, NextPhaseError, PendingBattle, TurnPhase};
    use crate::domain::api::convert::{wire_move_new, wire_stack_aircraft, wire_stack_new};
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::{CatalogResolved, TerritoryDef, TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::state::GameState;
    use crate::random::TestCombatRng;
    use crate::test_support::ids::*;
    use crate::test_support::{
        air_assault_linear_loaded, air_fuel_empty_enemy_b_loaded, air_sea_landing_loaded, combat_move, empty_combat_move, noncombat_move, red_fighter_fuel,
        two_land_loaded,
    };

    #[test]
    fn rejects_aaa_combat_move() {
        let mut rng = TestCombatRng::new();
        const AAA: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "aaa-combat-move",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 0, 1, 5),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            )],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, BLUE)],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, AAA, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("aaa-combat-move ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, AAA, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AntiAircraftCombatMove { unit: UnitId::new(AAA) })
        );
        assert_eq!(err.format_with_catalogs(catalogs), "unit `AAA` cannot move during combat move");
    }

    #[test]
    fn allows_aaa_noncombat_move() {
        let mut rng = TestCombatRng::new();
        const AAA: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "aaa-noncombat-move",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "AAA",
                UnitDomain::Land,
                CombatStats::new(0, 0, 1, 5),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
            )],
            vec![Territory::land("Home A", 2, RED), Territory::land("Home B", 2, RED)],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, AAA, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("aaa-noncombat-move ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(catalogs, ruleset, &empty_combat_move(), &mut rng).unwrap();
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, AAA, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
    }

    #[test]
    fn rejects_combat_move_between_friendly_territories() {
        let mut rng = TestCombatRng::new();
        let loaded = two_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 2))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    #[test]
    fn rejects_combat_air_move_to_empty_enemy_land() {
        let mut rng = TestCombatRng::new();
        let loaded = air_fuel_empty_enemy_b_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        const FIGHTER: u16 = 0;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(TerritoryId::new(HOME_B)))
        );
    }

    #[test]
    fn rejects_aircraft_move_when_fuel_less_than_hops() {
        let mut rng = TestCombatRng::new();
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 1))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn rejects_overcommitted_aircraft_combat_moves() {
        let mut rng = TestCombatRng::new();
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![
                    wire_move_new([EASTLAND, NARROW_SEA], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                    wire_move_new([EASTLAND, NARROW_SEA, WESTLAND], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
                ]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientUnits {
                territory: TerritoryId::new(EASTLAND),
                unit: UnitId::new(FIGHTER),
                need: 1,
                have: 0,
            })
        );
    }

    #[test]
    fn rejects_combat_air_move_with_no_landing_reserve() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_assault_linear_loaded(2);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 2))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 0,
            })
        );
    }

    #[test]
    fn rejects_combat_air_move_when_landing_beyond_remaining_fuel() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_assault_linear_loaded(3);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 3))]),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 1,
            })
        );
    }

    #[test]
    fn allows_combat_air_move_with_potential_acc_in_hostile_sea() {
        let mut rng = TestCombatRng::new();
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_sea_landing_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1, 2], wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, 2), Some(2));
    }

    #[test]
    fn rejects_path_exceeding_movement() {
        let mut rng = TestCombatRng::new();
        let loaded = LoadedRuleset::from_parts(
            "long",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
            vec![Territory::land("A", 1, RED), Territory::land("B", 1, RED), Territory::land("C", 1, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("long path");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16, 2u16], wire_stack_new(RED, INFANTRY, 1))]),
                &mut rng,
            )
            .unwrap_err();
        let NextPhaseError::MovementError(MovementError::ExceedsMovement { unit, hops, movement_limit }) = err else {
            panic!("expected exceeds movement")
        };
        assert_eq!(unit, UnitId::new(INFANTRY));
        assert_eq!(hops, 2);
        assert_eq!(movement_limit, 1);
    }

    #[test]
    fn allows_combat_move_into_sea_zone_with_hostile_surface_warships() {
        let mut rng = TestCombatRng::new();
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "combat-into-contested-sea",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [UnitAbility::named(UnitAbilityTag::Passive)],
                ),
                Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, []),
            ],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![(0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)), (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("combat-into-contested-sea ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, TRANSPORT_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(
                TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1)),
                BattleKind::Regular
            )]
        );
    }

    #[test]
    fn combat_move_into_contested_destination_is_battle_not_escape() {
        let mut rng = TestCombatRng::new();
        const DESTROYER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "escape-to-contested-is-battle",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, [])],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("escape-to-contested-is-battle ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(
                TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1)),
                BattleKind::Regular
            )]
        );
    }

    #[test]
    fn combat_move_into_hostile_only_sea_is_battle_not_escape() {
        let mut rng = TestCombatRng::new();
        const DESTROYER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "escape-to-hostile-is-battle",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new("Destroyer", UnitDomain::Sea, CombatStats::new(2, 2, 2, 8), HitConstraint::Any, [])],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("escape-to-hostile-is-battle ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new([0u16, 1u16], wire_stack_new(RED, DESTROYER_UNIT, 1))]),
                &mut rng,
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(
                TerritoryDef::expect_from_wire(catalogs, &TerritoryId::new(1)),
                BattleKind::Regular
            )]
        );
    }
}
