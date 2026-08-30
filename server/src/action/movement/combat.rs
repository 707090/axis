use super::super::air_landing::check_air_combat_landing_reachable;
use super::super::combat_move::CombatMoveOrders;
use super::super::error::MovementError;
use super::super::phase::TurnPhase;
use super::commit::map_commit_err;
use super::path::{check_path_intermediates_passable, plan_unit_move_path};
use crate::domain::airspace::can_enter_structure_airspace;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, TerritoryDef};
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;

use std::collections::BTreeSet;

fn plan_assault_moves(state: &GameState<'_>, catalogs: &Catalogs, board: &BoardTopology, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    // TODO: AAA guns are not allowed to move in combat move, only noncombat.
    for unit_move in &movement.moves {
        plan_unit_move_path(state, board, unit_move, TurnPhase::CombatMove)?;
        check_path_intermediates_passable(state, unit_move)?;
        // TODO: This currently allows airplanes to attack a sea zone with submarines only which is incorrect.
        let valid_combat_destination = match unit_move.stack.unit.domain {
            UnitDomain::Air => state.is_territory_attackable(unit_move.destination(), unit_move.stack.power),
            UnitDomain::Land | UnitDomain::Sea => {
                state.is_territory_hostile(unit_move.destination(), unit_move.stack.power)
                    || state.is_territory_attackable(unit_move.destination(), unit_move.stack.power)
            }
        };
        // TODO: Right now, this does not account for a territory which contains a lone submarine as hostile. Becuase subs have the passive ability they dont make it hostile, but you should still be able to escape them during combat move.
        let valid_combat_origin = state.is_territory_hostile(unit_move.origin, unit_move.stack.power);
        if !valid_combat_destination && !valid_combat_origin {
            return Err(MovementError::InvalidMovementDestination(unit_move.destination().id));
        }
        if unit_move.stack.spends_fuel() {
            check_air_combat_landing_reachable(state, catalogs, board, unit_move)?;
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
        plan_unit_move_path(state, board, unit_move, TurnPhase::CombatMove)?;
        check_path_intermediates_passable(state, unit_move)?;

        let dest = unit_move.destination();
        if !can_enter_structure_airspace(unit_move.stack.unit) {
            return Err(MovementError::IneligibleForStructureAirspace(unit_move.stack.unit.id));
        }

        if dest.kind != TerritoryKind::Land {
            return Err(MovementError::NotBombingTarget(dest.id));
        }

        match state.owner(dest.id) {
            Some(owner) if owner.alliance != unit_move.stack.power.alliance => {}
            _ => return Err(MovementError::NotBombingTarget(dest.id)),
        }

        let Some(placement) = state.structure_at(dest.id) else {
            return Err(MovementError::NotBombingTarget(dest.id));
        };
        if !has_bombing_target(placement) {
            return Err(MovementError::NotBombingTarget(dest.id));
        }

        if unit_move.stack.spends_fuel() {
            check_air_combat_landing_reachable(state, catalogs, board, unit_move)?;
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
        scratch.take_stack_for_move(unit_move.origin.id, &unit_move.stack).map_err(map_commit_err)?;
    }
    for unit_move in &orders.assault.moves {
        scratch.take_stack_for_move(unit_move.origin.id, &unit_move.stack).map_err(map_commit_err)?;
    }
    Ok(())
}
