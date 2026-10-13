//! Stranded defending-fighter landing (before active-player Noncombat Move).

use super::air_carrier;
use super::error::{MovementError, NeedsContinuation};
use super::path::{validate_destination_passable, validate_unit_move_travel_path};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::Resolve;
use crate::domain::catalog::{Catalogs, Power, PowerId, Territory, TerritoryId, Unit, UnitId};
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, BoardPlacements, UnitMove, UnitMoves, UnitStack, UnitStacks, cargo_remaining_capacity_for_unit};
use crate::domain::state::GameState;
use crate::domain::territory_status;
use std::collections::BTreeMap;

/// Whether this aircraft may legally remain (or land) at `territory`: friendly land under current
/// control, or a sea zone whose aggregated allied carrier capacity covers `count`.
///
/// Sea capacity is the same check used for stranded landing destinations — carrier presence alone
/// is not enough; remaining cargo slots across all allied carriers in the zone must cover the stack.
pub fn aircraft_can_safely_land_here(
    control: &BTreeMap<TerritoryId, PowerId>,
    board: &BoardPlacements,
    power: Power,
    unit: &Unit,
    territory: Territory,
    count: u16,
    catalogs: &Catalogs,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => territory_status::owner(control, territory.id).is_some_and(|owner| owner.resolve(&catalogs).alliance == power.alliance),
        TerritoryKind::Sea => {
            let mut capacity = 0u16;
            for stack in board.stacks_in(territory.id).iter() {
                if stack.power.resolve(&catalogs).alliance != power.alliance {
                    continue;
                }
                let Some(profile) = stack.unit.resolve(&catalogs).cargo_profile() else {
                    continue;
                };
                let cargo = stack.abilities(catalogs).cargo().map_or_else(UnitStacks::new, |cargo| cargo.clone());
                capacity = capacity.saturating_add(cargo_remaining_capacity_for_unit(profile, &cargo, unit.id));
            }
            capacity >= count
        }
    }
}

/// Powers that own stranded defending aircraft (cannot safely remain where they are), in catalog id order.
///
/// Includes free aircraft at sea whose carrier was destroyed and aircraft on land that is no longer
/// friendly (e.g. once SBR interceptors exist: fighters whose home was captured while they were
/// aloft). Detected from board state via [`aircraft_can_safely_land_here`]. Does not include the
/// active power's aircraft.
pub fn stranded_aircraft_owners(control: &BTreeMap<TerritoryId, PowerId>, board: &BoardPlacements, active: PowerId, catalogs: &Catalogs) -> Vec<Power> {
    let mut owners = Vec::new();
    for (territory, stacks) in board.stacks().iter() {
        for stack in stacks.iter() {
            if stack.unit.resolve(&catalogs).domain != UnitDomain::Air || stack.power == active {
                continue;
            }
            let power = *stack.power.resolve(&catalogs);
            if aircraft_can_safely_land_here(control, board, power, stack.unit.resolve(&catalogs), *territory, stack.count, catalogs) {
                continue;
            }
            if !owners.iter().any(|p: &Power| p.id == power.id) {
                owners.push(power);
            }
        }
    }
    owners.sort_by_key(|power| power.id);
    owners
}

/// Stow non-active-power aircraft onto allied carriers in their sea zone so same-sea landings that
/// need no hop are resolved before the stranded phase is considered.
pub fn restow_non_active_aircraft_onto_carriers(catalogs: &Catalogs, board: &mut BoardPlacements, active: PowerId) {
    let mut powers = Vec::new();
    for (_, stacks) in board.stacks().iter() {
        for stack in stacks.iter() {
            if stack.unit.resolve(&catalogs).domain != UnitDomain::Air || stack.power == active {
                continue;
            }
            let power = *stack.power.resolve(&catalogs);
            if !powers.iter().any(|p: &Power| p.id == power.id) {
                powers.push(power);
            }
        }
    }
    for power in powers {
        air_carrier::stow_aircraft_on_carriers_for(catalogs, board, power.id);
    }
}

fn stranded_landing_reachable_from(
    state: &GameState,
    board: &BoardTopology,
    power: Power,
    unit: UnitId,
    origin: Territory,
    remaining: u16,
    count: u16,
) -> bool {
    board.territories_within(origin.id, remaining).any(|(territory, _)| {
        aircraft_can_safely_land_here(
            &state.control,
            &state.board,
            power,
            unit.resolve(&state.catalogs),
            territory,
            count,
            &state.catalogs,
        )
    })
}

/// Validate a single stranded-aircraft landing move (no sibling context needed).
pub(super) fn validate_stranded_move_order<'a>(state: &GameState, board: &BoardTopology, power: Power, unit_move: &UnitMove) -> Result<(), MovementError> {
    if unit_move.destination_layer != crate::domain::stack::BoardLayer::Default {
        return Err(MovementError::InvalidDestinationLayer {
            layer: unit_move.destination_layer,
        });
    }
    if unit_move.stack.power != power.id {
        return Err(MovementError::NotStrandedOwner { unit: unit_move.stack.unit });
    }
    if unit_move.stack.unit.resolve(&state.catalogs).domain != UnitDomain::Air {
        return Err(MovementError::InvalidPath);
    }
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    validate_unit_move_travel_path(state, board, unit_move, false)?;
    validate_destination_passable(unit_move, &state.catalogs)?;
    let dest = *unit_move.destination().resolve(&state.catalogs);
    let unit = unit_move.stack.unit.resolve(&state.catalogs);
    let count = unit_move.stack.count;
    let fuel = unit_move.stack.abilities(&state.catalogs).fuel().expect("stranded air landing check requires fuel");
    let remaining = fuel.saturating_sub(unit_move.distance_travelled());
    if aircraft_can_safely_land_here(&state.control, &state.board, power, unit, dest, count, &state.catalogs) {
        return Ok(());
    }
    if stranded_landing_reachable_from(state, board, power, unit.id, dest, remaining, count) {
        return Err(MovementError::NeedsContinuation(NeedsContinuation::AircraftLanding {
            unit: unit.id,
            destination: dest.id,
            remaining,
        }));
    }
    Err(MovementError::NoAircraftLandingReachable {
        unit: unit.id,
        destination: dest.id,
        remaining,
    })
}

fn validate_stranded_moves<'a>(state: &GameState, board: &BoardTopology, power: Power, movement: &UnitMoves) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        validate_stranded_move_order(state, board, power, unit_move)?;
    }
    let mut scratch = state.clone();
    for unit_move in &movement.moves {
        scratch.board.take_stack_for_move(&scratch.catalogs, unit_move.origin, &unit_move.stack)?;
    }
    Ok(())
}

/// Apply stranded landing moves for `power`, stow onto carriers, then destroy any of `power`'s
/// aircraft that still cannot safely land.
///
/// Validation runs against live state; relocation, stow, and destroy run on a scratch copy
/// that replaces live state only when the full sequence succeeds.
pub fn apply_stranded_aircraft_landing<'a>(state: &mut GameState, board: &BoardTopology, power: Power, movement: &UnitMoves) -> Result<(), MovementError> {
    if !stranded_aircraft_owners(&state.control, &state.board, state.current_power, &state.catalogs).iter().any(|owner| owner.id == power.id) {
        return Err(MovementError::NoStrandedAircraft);
    }
    validate_stranded_moves(state, board, power, movement)?;
    let mut scratch = state.clone();
    super::commit::commit_relocation(&mut scratch, board, movement, TurnPhase::StrandedAircraftLanding { power: power.id })?;
    air_carrier::stow_aircraft_on_carriers_for(&scratch.catalogs, &mut scratch.board, power.id);
    destroy_unlanded_stranded_aircraft(&mut scratch, power);
    *state = scratch;
    Ok(())
}

/// Remove free (on-map) aircraft of `power` that still cannot safely land.
fn destroy_unlanded_stranded_aircraft(state: &mut GameState, power: Power) {
    let doomed: Vec<(crate::domain::catalog::TerritoryId, UnitStack)> = state
        .board
        .stacks()
        .iter()
        .flat_map(|(territory, stacks)| {
            stacks.iter().filter_map(|stack| {
                if stack.power != power.id || stack.unit.resolve(&state.catalogs).domain != UnitDomain::Air {
                    return None;
                }
                if aircraft_can_safely_land_here(
                    &state.control,
                    &state.board,
                    power,
                    stack.unit.resolve(&state.catalogs),
                    *territory,
                    stack.count,
                    &state.catalogs,
                ) {
                    return None;
                }
                Some((territory.id, stack.clone()))
            })
        })
        .collect();
    for (territory, stack) in doomed {
        let _ = state.board.remove_matching_in_layer(BoardLayer::Default, territory, &stack);
    }
}
