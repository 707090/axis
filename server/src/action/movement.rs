use super::air_landing::{check_air_combat_landing_reachable, check_air_noncombat_destination};
use super::combat_move::CombatMoveOrders;
use super::error::MovementError;
use super::load;
use super::passability::is_territory_passable;
use super::phase::TurnPhase;
use crate::domain::airspace::can_enter_structure_airspace;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag};
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitId};
use crate::domain::combat::BattleSide;
use crate::domain::stack::{MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;

use std::collections::BTreeMap;

pub fn resolve_origin<'a>(
    state: &GameState<'a>,
    unit_move: &UnitMove<'a>,
) -> Result<TerritoryDef<'a>, MovementError> {
    if let Some(origin) = unit_move.origin() {
        return Ok(origin);
    }
    for (territory, stacks) in state.stacks.iter() {
        if stacks
            .iter()
            .any(|existing| existing.same_identity(&unit_move.stack))
        {
            return Ok(territory);
        }
    }
    Err(MovementError::InvalidPath)
}

pub fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit;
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

pub fn check_path_adjacency(
    board: &BoardTopology,
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let mut current = resolve_origin(state, unit_move)?;
    for step in unit_move.path() {
        let MoveAction::Travel(dest) = step else {
            continue;
        };
        if dest.id != current.id && !board.neighbors(current.id).contains(&dest.id) {
            return Err(MovementError::NotAdjacent {
                from: current.id,
                to: dest.id,
            });
        }
        current = *dest;
    }
    Ok(())
}

pub fn check_movement_limit(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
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

pub fn check_air_fuel(unit: UnitId, fuel: Option<u16>, hops: u16) -> Result<(), MovementError> {
    let Some(fuel) = fuel else {
        return Err(MovementError::MissingFuelAbility(unit));
    };
    if hops > fuel {
        return Err(MovementError::InsufficientFuel {
            unit,
            need: hops,
            have: fuel,
        });
    }
    Ok(())
}

/// Structure airspace must be clear before the combat phase ends.
pub fn assert_structure_airspace_empty(state: &GameState<'_>) {
    if !state.structure_airspace.is_empty() {
        panic!("structure airspace must be empty at end of combat phase");
    }
}

fn has_hostile_stacks(
    state: &GameState<'_>,
    territory_id: TerritoryId,
    power: PowerDef<'_>,
) -> bool {
    state
        .stacks_in_side(territory_id, BattleSide::Defender, power)
        .next()
        .is_some()
}

/// Validate passability along travel steps.
///
/// When `omit_last` is true, the final travel destination is skipped (combat move).
pub fn check_path_passable(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
    omit_last: bool,
) -> Result<(), MovementError> {
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let allow_escape = is_contested_escape(state, unit_move);
    let travels: Vec<_> = unit_move.travel_steps().collect();
    if travels.is_empty() {
        return Ok(());
    }
    let origin = resolve_origin(state, unit_move).ok();
    let last_idx = travels.len() - 1;
    for (idx, territory) in travels.iter().enumerate() {
        if omit_last && idx == last_idx {
            break;
        }
        if idx == 0 && origin.is_some_and(|origin| origin.id == territory.id) {
            continue;
        }
        if allow_escape {
            continue;
        }
        is_territory_passable(state, *territory, power, unit)?;
    }
    Ok(())
}

/// Combat move from a contested origin to an uncontested, non-hostile destination
/// that would otherwise fail passability.
fn is_contested_escape(state: &GameState<'_>, unit_move: &UnitMove<'_>) -> bool {
    let Ok(origin) = resolve_origin(state, unit_move) else {
        return false;
    };
    let Some(dest) = unit_move.destination() else {
        return false;
    };
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;

    if !state.is_contested(origin.id) {
        return false;
    }
    if state.is_contested(dest.id) {
        return false;
    }
    if has_hostile_stacks(state, dest.id, power) {
        return false;
    }
    is_territory_passable(state, dest, power, unit).is_err()
}

/// Validate the destination territory for a combat move.
pub fn check_combat_destination(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let Some(dest) = unit_move.destination() else {
        return Ok(());
    };
    let dest_id = dest.id;
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;

    if is_territory_passable(state, dest, power, unit).is_ok() {
        return Ok(());
    }

    if has_hostile_stacks(state, dest_id, power) {
        return Ok(());
    }

    if dest.kind == TerritoryKind::Land {
        match state.owner(dest_id) {
            Some(owner) if owner.alliance != power.alliance => return Ok(()),
            None => return Ok(()),
            _ => {}
        }
    }

    if is_contested_escape(state, unit_move) {
        return Ok(());
    }

    Err(MovementError::InvalidCombatDestination(dest_id))
}

fn validate_unit_move_path<'a>(
    state: &GameState<'a>,
    board: &BoardTopology,
    unit_move: &UnitMove<'a>,
    phase: TurnPhase,
) -> Result<(), super::error::NextPhaseError> {
    load::validate_combat_transport_path(state, unit_move.path(), phase)?;
    check_unit_domain_on_path(unit_move)?;
    check_path_adjacency(board, state, unit_move)?;
    if unit_move.stack.spends_fuel() {
        check_air_fuel(
            unit_move.stack.unit.id,
            unit_move.stack.abilities.fuel,
            unit_move.hops(),
        )?;
    } else {
        check_movement_limit(unit_move)?;
    }
    Ok(())
}

fn apply_unit_move<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    unit_move: &UnitMove<'a>,
    phase: TurnPhase,
) -> Result<(), super::error::NextPhaseError> {
    let origin = resolve_origin(state, unit_move)?;
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.take_stack_for_move(origin.id, &unit_move.stack)?;

    for step in unit_move.path() {
        match step {
            MoveAction::Travel(dest) => {
                current = *dest;
            }
            MoveAction::Load { territory, cargo } => {
                load::validate_load_step(state, board, current, &moving, *territory, cargo, phase)?;
                load::apply_load_step(state, &mut moving, *territory, cargo)?;
            }
            MoveAction::Unload(territory) => {
                load::validate_unload_step(state, board, current, &moving, *territory, phase)?;
                load::apply_unload_step(state, &mut moving, *territory)?;
            }
        }
    }

    let placed = if moving.spends_fuel() {
        moving
            .spend_fuel(unit_move.hops())
            .map_err(super::error::NextPhaseError::from)?
    } else if unit_move.traveled() {
        moving.with_moved(true)
    } else {
        moving
    };
    state.add_stack(current, placed);
    Ok(())
}

/// Validates movement paths (domain, adjacency, movement limit). Does not mutate.
pub fn validate(
    state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
    phase: TurnPhase,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        validate_unit_move_path(state, board, unit_move, phase)?;
    }
    Ok(())
}

pub fn apply_relocation<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        apply_unit_move(state, board, unit_move, phase)?;
    }
    Ok(())
}

/// Validate combat-move paths (shared checks plus passability and destination rules).
pub fn validate_combat_move(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    // TODO: AAA guns are not allowed to move in combat move, only noncombat.
    for unit_move in &movement.moves {
        validate_unit_move_path(state, board, unit_move, TurnPhase::CombatMove)?;
    }
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, true)?;
        check_combat_destination(state, unit_move)?;
        if unit_move.stack.spends_fuel() {
            check_air_combat_landing_reachable(state, catalogs, board, unit_move)?;
        }
    }
    Ok(())
}

pub fn apply_combat_move<'a>(
    state: &mut GameState<'a>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move(state, catalogs, board, movement)?;
    apply_relocation(state, board, movement, TurnPhase::CombatMove)
}

/// Validate noncombat-move paths (shared checks plus full-path passability).
pub fn validate_noncombat_move(
    state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        validate_unit_move_path(state, board, unit_move, TurnPhase::NoncombatMove)?;
    }
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, false)?;
        if unit_move.stack.spends_fuel() {
            check_air_noncombat_destination(state, unit_move)?;
        }
    }
    Ok(())
}

pub fn apply_noncombat_move<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_noncombat_move(state, board, movement)?;
    apply_relocation(state, board, movement, TurnPhase::NoncombatMove)
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct StackDemandKey {
    origin: TerritoryId,
    power: PowerId,
    unit: UnitId,
    fuel: Option<u16>,
}

fn stack_demand_key(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<StackDemandKey, MovementError> {
    Ok(StackDemandKey {
        origin: resolve_origin(state, unit_move)?.id,
        power: unit_move.stack.power.id,
        unit: unit_move.stack.unit.id,
        fuel: unit_move.stack.abilities.fuel,
    })
}

fn available_stack_count(state: &GameState<'_>, key: &StackDemandKey) -> u16 {
    state
        .stacks_in(key.origin)
        .iter()
        .filter(|stack| {
            stack.power.id == key.power
                && stack.unit.id == key.unit
                && stack.abilities.fuel == key.fuel
                && (stack.spends_fuel() || !stack.moved)
        })
        .map(|stack| stack.count)
        .sum()
}

fn validate_cross_list_supply(
    state: &GameState<'_>,
    orders: &CombatMoveOrders<'_>,
) -> Result<(), MovementError> {
    let mut demand: BTreeMap<StackDemandKey, u16> = BTreeMap::new();
    for unit_move in orders
        .assault
        .moves
        .iter()
        .chain(orders.strategic_bombing.moves.iter())
    {
        let key = stack_demand_key(state, unit_move)?;
        *demand.entry(key).or_insert(0) = demand
            .get(&key)
            .copied()
            .unwrap_or(0)
            .saturating_add(unit_move.stack.count);
    }
    for (key, need) in demand {
        let have = available_stack_count(state, &key);
        if need > have {
            return Err(MovementError::StackOvercommitted {
                origin: key.origin,
                unit: key.unit,
                need,
                have,
            });
        }
    }
    Ok(())
}

fn check_sbr_destination(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let Some(dest) = unit_move.destination() else {
        return Err(MovementError::InvalidPath);
    };
    let dest_id = dest.id;
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;

    if !can_enter_structure_airspace(unit) {
        return Err(MovementError::IneligibleForStructureAirspace(unit.id));
    }

    if dest.kind != TerritoryKind::Land {
        return Err(MovementError::NotBombingTarget(dest_id));
    }

    match state.owner(dest_id) {
        Some(owner) if owner.alliance != power.alliance => {}
        _ => return Err(MovementError::NotBombingTarget(dest_id)),
    }

    let Some(placement) = state.structure_at(dest_id) else {
        return Err(MovementError::NotBombingTarget(dest_id));
    };
    if !has_bombing_target(placement) {
        return Err(MovementError::NotBombingTarget(dest_id));
    }

    Ok(())
}

fn validate_sbr_bomber_per_destination(orders: &CombatMoveOrders<'_>) -> Result<(), MovementError> {
    let mut bombers_by_dest: BTreeMap<TerritoryId, u16> = BTreeMap::new();
    for unit_move in &orders.strategic_bombing.moves {
        if unit_move
            .stack
            .unit
            .has_ability(UnitAbilityTag::StrategicBomber)
        {
            let Some(dest) = unit_move.destination() else {
                return Err(MovementError::InvalidPath);
            };
            let dest = dest.id;
            *bombers_by_dest.entry(dest).or_insert(0) = bombers_by_dest
                .get(&dest)
                .copied()
                .unwrap_or(0)
                .saturating_add(unit_move.stack.count);
        }
    }
    for unit_move in &orders.strategic_bombing.moves {
        let Some(dest) = unit_move.destination() else {
            return Err(MovementError::InvalidPath);
        };
        let dest = dest.id;
        if bombers_by_dest.get(&dest).copied().unwrap_or(0) == 0 {
            return Err(MovementError::NotBombingTarget(dest));
        }
    }
    Ok(())
}

fn validate_strategic_bombing_moves(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        validate_unit_move_path(state, board, unit_move, TurnPhase::CombatMove)?;
    }
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, true)?;
        check_sbr_destination(state, unit_move)?;
        if unit_move.stack.spends_fuel() {
            check_air_combat_landing_reachable(state, catalogs, board, unit_move)?;
        }
    }
    Ok(())
}

fn apply_sbr_relocation<'a>(
    state: &mut GameState<'a>,
    _board: &BoardTopology,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        let origin = resolve_origin(state, unit_move)?;
        state.take_stack_for_move(origin.id, &unit_move.stack)?;
        let placed = unit_move
            .stack
            .clone()
            .spend_fuel(unit_move.hops())
            .map_err(super::error::NextPhaseError::from)?;
        let Some(dest) = unit_move.destination() else {
            return Err(MovementError::InvalidPath.into());
        };
        state.add_stack_to_airspace(dest, placed);
    }
    Ok(())
}

pub fn validate_combat_move_orders(
    state: &GameState<'_>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    orders: &CombatMoveOrders<'_>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move(state, catalogs, board, &orders.assault)?;
    validate_strategic_bombing_moves(state, catalogs, board, &orders.strategic_bombing)?;
    validate_sbr_bomber_per_destination(orders)?;
    validate_cross_list_supply(state, orders)?;
    Ok(())
}

pub fn apply_combat_move_orders<'a>(
    state: &mut GameState<'a>,
    catalogs: &Catalogs,
    board: &BoardTopology,
    orders: &CombatMoveOrders<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move_orders(state, catalogs, board, orders)?;
    apply_relocation(state, board, &orders.assault, TurnPhase::CombatMove)?;
    apply_sbr_relocation(state, board, &orders.strategic_bombing)
}
