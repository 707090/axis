use super::super::error::MovementError;
use super::super::load;
use super::super::phase::TurnPhase;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, UnitDef, UnitId};
use crate::domain::stack::{MoveAction, UnitMove};
use crate::domain::state::GameState;

fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit;
    if !unit.domain.allowed_on(unit_move.origin.kind) {
        return Err(MovementError::DomainMismatch {
            unit: unit.wire().clone(),
            territory: unit_move.origin.wire().clone(),
        });
    }
    for territory in unit_move.travel_steps() {
        if !unit.domain.allowed_on(territory.kind) {
            return Err(MovementError::DomainMismatch {
                unit: unit.wire().clone(),
                territory: territory.wire().clone(),
            });
        }
    }
    Ok(())
}

fn check_path_adjacency(board: &BoardTopology, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let mut current = unit_move.origin;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        if dest.id != current.id && !board.neighbors(current.id).contains(&dest.id) {
            return Err(MovementError::NotAdjacent { from: current.id, to: dest.id });
        }
        current = *dest;
    }
    Ok(())
}

fn check_movement_limit(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let hops = unit_move.hops();
    let movement_limit = unit_move.stack.unit.stats.movement;
    if hops > movement_limit {
        return Err(MovementError::ExceedsMovement {
            unit: unit_move.stack.unit.id,
            hops,
            movement_limit,
        });
    }
    Ok(())
}

fn check_air_fuel(unit: UnitId, fuel: Option<u16>, hops: u16) -> Result<(), MovementError> {
    let Some(fuel) = fuel else {
        return Err(MovementError::MissingFuelAbility(unit));
    };
    if hops > fuel {
        return Err(MovementError::InsufficientFuel { unit, need: hops, have: fuel });
    }
    Ok(())
}

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
// TODO: Modify this function or add a new helper to facilitate tank blitz rules.
fn is_territory_passable(state: &GameState<'_>, territory: TerritoryDef<'_>, power: PowerDef<'_>, unit: UnitDef<'_>) -> bool {
    match unit.domain {
        UnitDomain::Air => true,
        UnitDomain::Land | UnitDomain::Sea => !state.is_territory_hostile(territory, power),
    }
}

/// Validate passability along intermediate travel steps, excluding the final destination.
pub(super) fn check_path_intermediates_passable(state: &GameState<'_>, unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let mut travels = unit_move.travel_steps().peekable();
    while let Some(territory) = travels.next() {
        // Validate only intermediates, not the final destination
        if travels.peek().is_none() {
            break;
        }
        if !is_territory_passable(state, territory, unit_move.stack.power, unit_move.stack.unit) {
            return Err(MovementError::PassedHostileTerritory(territory.id));
        }
    }
    Ok(())
}

pub(super) fn plan_unit_move_path(state: &GameState<'_>, board: &BoardTopology, unit_move: &UnitMove<'_>, phase: TurnPhase) -> Result<(), MovementError> {
    load::validate_combat_transport_path(state, unit_move.path(), phase).map_err(MovementError::Load)?;
    check_unit_domain_on_path(unit_move)?;
    check_path_adjacency(board, unit_move)?;
    if unit_move.stack.spends_fuel() {
        check_air_fuel(unit_move.stack.unit.id, unit_move.stack.abilities.fuel, unit_move.hops())?;
    } else {
        check_movement_limit(unit_move)?;
    }
    Ok(())
}
