use super::combat_move::CombatMoveOrders;
use super::error::MovementError;
use crate::domain::airspace::can_enter_structure_airspace;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use crate::domain::combat::BattleSide;
use crate::domain::stack::{UnitMove, UnitMoves};
use crate::domain::state::GameState;
use crate::domain::structure::has_bombing_target;
use crate::dto::{TerritoryKind, UnitAbilityTag, UnitDomain};

use std::collections::BTreeMap;

pub fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit;
    for territory in unit_move.path() {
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
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    for window in unit_move.path().windows(2) {
        let from = window[0].id;
        let to = window[1].id;
        if !board.neighbors(from).contains(&to) {
            return Err(MovementError::NotAdjacent { from, to });
        }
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

// TODO: This is currently counting transports as surface warships when they do not count.
fn is_surface_warship(unit: UnitDef<'_>) -> bool {
    unit.domain == UnitDomain::Sea && !unit.has_ability(UnitAbilityTag::Submersible)
}

fn has_hostile_surface_warships(
    state: &GameState<'_>,
    territory_id: TerritoryId,
    power: PowerDef<'_>,
) -> bool {
    state
        .stacks_in_side(territory_id, BattleSide::Defender, power)
        .any(|stack| is_surface_warship(stack.unit))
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

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
// TODO: Modify this function or add a new helper to facilitate tank blitz rules.
pub fn is_territory_passable(
    state: &GameState<'_>,
    territory: TerritoryDef<'_>,
    power: PowerDef<'_>,
    unit: UnitDef<'_>,
) -> Result<(), MovementError> {
    let territory_id = territory.id;
    match unit.domain {
        UnitDomain::Land => match state.owner(territory_id) {
            Some(owner) if owner.alliance == power.alliance => Ok(()),
            _ => Err(MovementError::NotAllyControlled(territory_id)),
        },
        UnitDomain::Sea => {
            if let Some(owner) = state.owner(territory_id) {
                if owner.alliance != power.alliance {
                    return Err(MovementError::NotAllyControlled(territory_id));
                }
            }
            if has_hostile_surface_warships(state, territory_id, power) {
                Err(MovementError::HostileSurfaceWarships(territory_id))
            } else {
                Ok(())
            }
        }
        UnitDomain::Air => {
            // TODO: air units cannot pass neutral territories once neutral rules exist.
            let _ = territory;
            Ok(())
        }
    }
}

/// Validate passability along a move path.
///
/// When `omit_last` is false, every territory on the path is checked (noncombat move).
/// When `omit_last` is true, only intermediate territories are checked—the origin is
/// skipped because the unit already occupies it, and the destination is validated separately
/// for combat moves.
pub fn check_path_passable(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
    omit_last: bool,
) -> Result<(), MovementError> {
    let power = unit_move.stack.power;
    let unit = unit_move.stack.unit;
    let path = unit_move.path();
    let start = if omit_last { 1 } else { 0 };
    let end = if omit_last {
        path.len() - 1
    } else {
        path.len()
    };
    for territory in &path[start..end] {
        is_territory_passable(state, *territory, power, unit)?;
    }
    Ok(())
}

// TODO: Submarines are not the only sea units allowed to escape to a neutral territory if there are enemies present at its starting territory.
fn is_submarine_escape(state: &GameState<'_>, unit_move: &UnitMove<'_>) -> bool {
    let unit = unit_move.stack.unit;
    if !unit.has_ability(UnitAbilityTag::Submersible) {
        return false;
    }
    let origin_id = unit_move.origin().id;
    has_hostile_stacks(state, origin_id, unit_move.stack.power)
}

/// Validate the destination territory for a combat move.
pub fn check_combat_destination(
    state: &GameState<'_>,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let dest = unit_move.destination();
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

    if is_submarine_escape(state, unit_move) {
        return Ok(());
    }

    Err(MovementError::InvalidCombatDestination(dest_id))
}

/// Validates movement paths (domain, adjacency, movement limit). Does not mutate.
pub fn validate(
    _state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        check_unit_domain_on_path(unit_move)?;
        check_path_adjacency(board, unit_move)?;
        if unit_move.stack.abilities.fuel.is_some() {
            check_air_fuel(
                unit_move.stack.unit.id,
                unit_move.stack.abilities.fuel,
                unit_move.hops(),
            )?;
        } else {
            check_movement_limit(unit_move)?;
        }
    }
    Ok(())
}

/// Relocate stacks from origin to destination without validating.
///
/// Stacks with fuel spend by hops and leave `moved` false; other stacks set `moved: true`.
pub fn apply_relocation<'a>(
    state: &mut GameState<'a>,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        let origin = unit_move.origin().id;
        state.take_stack_for_move(origin, &unit_move.stack)?;
        let placed = if unit_move.stack.abilities.fuel.is_some() {
            unit_move
                .stack
                .clone()
                .spend_fuel(unit_move.hops())
                .map_err(super::error::NextPhaseError::from)?
        } else {
            unit_move.stack.clone().with_moved(true)
        };
        state.add_stack(unit_move.destination(), placed);
    }
    Ok(())
}

/// Validate combat-move paths (shared checks plus passability and destination rules).
pub fn validate_combat_move(
    state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    // TODO: AAA guns are not allowed to move in combat move, only noncombat.
    validate(state, board, movement)?;
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, true)?;
        check_combat_destination(state, unit_move)?;
    }
    Ok(())
}

pub fn apply_combat_move<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move(state, board, movement)?;
    apply_relocation(state, movement)
}

/// Validate noncombat-move paths (shared checks plus full-path passability).
pub fn validate_noncombat_move(
    state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    validate(state, board, movement)?;
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, false)?;
    }
    Ok(())
}

pub fn apply_noncombat_move<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_noncombat_move(state, board, movement)?;
    apply_relocation(state, movement)
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct StackDemandKey {
    origin: TerritoryId,
    power: PowerId,
    unit: UnitId,
    fuel: Option<u16>,
}

fn stack_demand_key(unit_move: &UnitMove<'_>) -> StackDemandKey {
    StackDemandKey {
        origin: unit_move.origin().id,
        power: unit_move.stack.power.id,
        unit: unit_move.stack.unit.id,
        fuel: unit_move.stack.abilities.fuel,
    }
}

fn available_stack_count(state: &GameState<'_>, key: &StackDemandKey) -> u16 {
    state
        .stacks_in(key.origin)
        .iter()
        .filter(|stack| {
            stack.power.id == key.power
                && stack.unit.id == key.unit
                && stack.abilities.fuel == key.fuel
                && (key.fuel.is_some() || !stack.moved)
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
        let key = stack_demand_key(unit_move);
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
    let dest = unit_move.destination();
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
            let dest = unit_move.destination().id;
            *bombers_by_dest.entry(dest).or_insert(0) = bombers_by_dest
                .get(&dest)
                .copied()
                .unwrap_or(0)
                .saturating_add(unit_move.stack.count);
        }
    }
    for unit_move in &orders.strategic_bombing.moves {
        let dest = unit_move.destination().id;
        if bombers_by_dest.get(&dest).copied().unwrap_or(0) == 0 {
            return Err(MovementError::NotBombingTarget(dest));
        }
    }
    Ok(())
}

fn validate_strategic_bombing_moves(
    state: &GameState<'_>,
    board: &BoardTopology,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    validate(state, board, movement)?;
    for unit_move in &movement.moves {
        check_path_passable(state, unit_move, true)?;
        check_sbr_destination(state, unit_move)?;
    }
    Ok(())
}

fn apply_sbr_relocation<'a>(
    state: &mut GameState<'a>,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        let origin = unit_move.origin().id;
        state.take_stack_for_move(origin, &unit_move.stack)?;
        let placed = unit_move
            .stack
            .clone()
            .spend_fuel(unit_move.hops())
            .map_err(super::error::NextPhaseError::from)?;
        state.add_stack_to_airspace(unit_move.destination(), placed);
    }
    Ok(())
}

pub fn validate_combat_move_orders(
    state: &GameState<'_>,
    board: &BoardTopology,
    orders: &CombatMoveOrders<'_>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move(state, board, &orders.assault)?;
    validate_strategic_bombing_moves(state, board, &orders.strategic_bombing)?;
    validate_sbr_bomber_per_destination(orders)?;
    validate_cross_list_supply(state, orders)?;
    Ok(())
}

pub fn apply_combat_move_orders<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology,
    orders: &CombatMoveOrders<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move_orders(state, board, orders)?;
    apply_relocation(state, &orders.assault)?;
    apply_sbr_relocation(state, &orders.strategic_bombing)
}
