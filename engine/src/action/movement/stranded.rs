//! Stranded defending-fighter landing (before active-player Noncombat Move).

use super::air_carrier;
use super::error::MovementError;
use super::path::{check_destination_passable, check_path_intermediates_passable, plan_unit_move_path};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, TerritoryDef, UnitDef};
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
    control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>,
    board: &BoardPlacements<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    territory: TerritoryDef<'_>,
    count: u16,
) -> bool {
    match territory.kind {
        TerritoryKind::Land => territory_status::owner(control, territory.id).is_some_and(|owner| owner.alliance == power.alliance),
        TerritoryKind::Sea => {
            let mut capacity = 0u16;
            for stack in board.stacks_in(territory.id).iter() {
                if stack.power.alliance != power.alliance {
                    continue;
                }
                let Some(profile) = stack.unit.cargo_profile() else {
                    continue;
                };
                let cargo = stack.abilities.cargo.as_ref().map_or_else(UnitStacks::new, |cargo| cargo.clone());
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
pub fn stranded_aircraft_owners<'a>(
    control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    board: &BoardPlacements<'a>,
    active: PowerDef<'a>,
) -> Vec<PowerDef<'a>> {
    let mut owners = Vec::new();
    for (territory, stacks) in board.stacks().iter() {
        for stack in stacks.iter() {
            if stack.unit.domain != UnitDomain::Air || stack.power.id == active.id {
                continue;
            }
            if aircraft_can_safely_land_here(control, board, stack.power, stack.unit, *territory, stack.count) {
                continue;
            }
            if !owners.iter().any(|power: &PowerDef<'a>| power.id == stack.power.id) {
                owners.push(stack.power);
            }
        }
    }
    owners.sort_by_key(|power| power.id);
    owners
}

/// Stow non-active-power aircraft onto allied carriers in their sea zone so same-sea landings that
/// need no hop are resolved before the stranded phase is considered.
pub fn restow_non_active_aircraft_onto_carriers(board: &mut BoardPlacements<'_>, active: PowerDef<'_>) {
    let mut powers = Vec::new();
    for (_, stacks) in board.stacks().iter() {
        for stack in stacks.iter() {
            if stack.unit.domain != UnitDomain::Air || stack.power.id == active.id {
                continue;
            }
            if !powers.iter().any(|power: &PowerDef<'_>| power.id == stack.power.id) {
                powers.push(stack.power);
            }
        }
    }
    for power in powers {
        air_carrier::stow_aircraft_on_carriers_for(board, power);
    }
}

fn stranded_landing_reachable_from(
    state: &GameState<'_>,
    board: &BoardTopology<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
    origin: TerritoryDef<'_>,
    remaining: u16,
    count: u16,
) -> bool {
    if aircraft_can_safely_land_here(&state.control, &state.board, power, unit, origin, count) {
        return true;
    }
    if remaining == 0 {
        return false;
    }
    for (territory, _distance) in board.territories_within(origin.id, remaining) {
        if territory.id == origin.id {
            continue;
        }
        if aircraft_can_safely_land_here(&state.control, &state.board, power, unit, territory, count) {
            return true;
        }
    }
    false
}

pub(super) fn plan_stranded_move_order<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    power: PowerDef<'a>,
    unit_move: &UnitMove<'a>,
) -> Result<(), MovementError> {
    if unit_move.destination_layer != crate::domain::stack::BoardLayer::Default {
        return Err(MovementError::InvalidDestinationLayer {
            layer: unit_move.destination_layer,
        });
    }
    if unit_move.stack.power.id != power.id {
        return Err(MovementError::NotStrandedOwner { unit: unit_move.stack.unit.id });
    }
    if unit_move.stack.unit.domain != UnitDomain::Air {
        return Err(MovementError::InvalidPath);
    }
    if !unit_move.traveled() {
        return Err(MovementError::InvalidPath);
    }
    plan_unit_move_path(state, board, unit_move, TurnPhase::StrandedAircraftLanding)?;
    // Air may pass hostile spaces; only intermediates need domain/impassable checks.
    check_path_intermediates_passable(state, unit_move, false)?;
    check_destination_passable(unit_move)?;
    let dest = unit_move.destination();
    let unit = unit_move.stack.unit;
    let count = unit_move.stack.count;
    let fuel = unit_move.stack.abilities.fuel.expect("stranded air landing check requires fuel");
    let remaining = fuel.saturating_sub(unit_move.hops());
    if aircraft_can_safely_land_here(&state.control, &state.board, power, unit, dest, count) {
        return Ok(());
    }
    if stranded_landing_reachable_from(state, board, power, unit, dest, remaining, count) {
        return Err(MovementError::NeedsLanding {
            unit: unit.id,
            destination: dest.id,
            remaining,
        });
    }
    Err(MovementError::NoLandingReachable {
        unit: unit.id,
        destination: dest.id,
        remaining,
    })
}

pub(super) fn plan_stranded_moves<'a>(
    state: &GameState<'a>,
    board: &BoardTopology<'a>,
    power: PowerDef<'a>,
    movement: &UnitMoves<'a>,
) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        plan_stranded_move_order(state, board, power, unit_move)?;
    }
    let mut scratch = state.clone();
    for unit_move in &movement.moves {
        scratch.board.take_stack_for_move(unit_move.origin.id, &unit_move.stack)?;
    }
    Ok(())
}

/// Apply stranded landing moves for `power`, stow onto carriers, then destroy any of `power`'s
/// aircraft that still cannot safely land.
///
/// Planning validates against live state; relocation, stow, and destroy run on a scratch copy
/// that replaces live state only when the full sequence succeeds.
pub fn apply_stranded_aircraft_landing<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'a>,
    power: PowerDef<'a>,
    movement: &UnitMoves<'a>,
) -> Result<(), MovementError> {
    if !stranded_aircraft_owners(&state.control, &state.board, state.current_power()).iter().any(|owner| owner.id == power.id) {
        return Err(MovementError::NoStrandedAircraft);
    }
    plan_stranded_moves(state, board, power, movement)?;
    let mut scratch = state.clone();
    super::commit::commit_relocation(&mut scratch, board, movement, TurnPhase::StrandedAircraftLanding)?;
    air_carrier::stow_aircraft_on_carriers_for(&mut scratch.board, power);
    destroy_unlanded_stranded_aircraft(&mut scratch, power);
    *state = scratch;
    Ok(())
}

/// Remove free (on-map) aircraft of `power` that still cannot safely land.
fn destroy_unlanded_stranded_aircraft(state: &mut GameState<'_>, power: PowerDef<'_>) {
    let doomed: Vec<(crate::domain::catalog::TerritoryId, UnitStack<'_>)> = state
        .board
        .stacks()
        .iter()
        .flat_map(|(territory, stacks)| {
            stacks.iter().filter_map(|stack| {
                if stack.power.id != power.id || stack.unit.domain != UnitDomain::Air {
                    return None;
                }
                if aircraft_can_safely_land_here(&state.control, &state.board, power, stack.unit, *territory, stack.count) {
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
