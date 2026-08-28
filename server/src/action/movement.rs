use super::error::MovementError;
use crate::api_convert;
use crate::catalog::TerritoryId;
use crate::combat::BattleSide;
use crate::power::Power;
use crate::ruleset::Ruleset;
use crate::stack::{UnitMove, UnitMoves};
use crate::state::GameState;
use crate::territory::{Territory, TerritoryKind};
use crate::unit::{Unit, UnitAbilityName, UnitDomain, unit_has_ability};

pub fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), MovementError> {
    let unit = unit_move.stack.unit();
    for territory in unit_move.path() {
        if !unit.domain.allowed_on(territory.kind()) {
            return Err(MovementError::DomainMismatch {
                unit: unit.clone(),
                territory: (*territory).clone(),
            });
        }
    }
    Ok(())
}

pub fn check_path_adjacency(
    ruleset: &Ruleset,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    for window in unit_move.path().windows(2) {
        let from = ruleset.territory_id(window[0]);
        let to = ruleset.territory_id(window[1]);
        if !ruleset.board.neighbors(from).contains(&to) {
            return Err(MovementError::NotAdjacent { from, to });
        }
    }
    Ok(())
}

pub fn check_movement_limit(
    ruleset: &Ruleset,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let hops = unit_move.hops();
    let movement_limit = unit_move.stack.unit().stats.movement;
    if hops > movement_limit {
        return Err(MovementError::ExceedsMovement {
            unit_move: api_convert::borrowed_unit_move_to_ids(ruleset, unit_move),
            movement_limit,
        });
    }
    Ok(())
}

// TODO: This is currently counting transports as surface warships when they do not count.
fn is_surface_warship(unit: &Unit) -> bool {
    unit.domain == UnitDomain::Sea && !unit_has_ability(unit, UnitAbilityName::Submersible)
}

fn has_hostile_surface_warships(
    state: &GameState<'_>,
    territory_id: TerritoryId,
    power: &Power,
) -> bool {
    state
        .stacks_in_side(territory_id, BattleSide::Defender, power)
        .any(|stack| is_surface_warship(stack.unit()))
}

fn has_hostile_stacks(state: &GameState<'_>, territory_id: TerritoryId, power: &Power) -> bool {
    state
        .stacks_in_side(territory_id, BattleSide::Defender, power)
        .next()
        .is_some()
}

/// Whether `territory` may be traversed by a unit of `unit`'s domain.
// TODO: Modify this function or add a new helper to facilitate tank blitz rules.
pub fn is_territory_passable(
    state: &GameState<'_>,
    territory_id: TerritoryId,
    territory: &Territory,
    power: &Power,
    unit: &Unit,
) -> Result<(), MovementError> {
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
    ruleset: &Ruleset,
    unit_move: &UnitMove<'_>,
    omit_last: bool,
) -> Result<(), MovementError> {
    let power = unit_move.stack.power();
    let unit = unit_move.stack.unit();
    let path = unit_move.path();
    let start = if omit_last { 1 } else { 0 };
    let end = if omit_last {
        path.len() - 1
    } else {
        path.len()
    };
    for territory in &path[start..end] {
        let territory_id = ruleset.territory_id(territory);
        is_territory_passable(state, territory_id, territory, power, unit)?;
    }
    Ok(())
}

// TODO: Submarines are not the only sea units allowed to escape to a neutral territory if there are enemies present at its starting territory.
fn is_submarine_escape(state: &GameState<'_>, ruleset: &Ruleset, unit_move: &UnitMove<'_>) -> bool {
    let unit = unit_move.stack.unit();
    if !unit_has_ability(unit, UnitAbilityName::Submersible) {
        return false;
    }
    let origin_id = ruleset.territory_id(unit_move.origin());
    has_hostile_stacks(state, origin_id, unit_move.stack.power())
}

/// Validate the destination territory for a combat move.
pub fn check_combat_destination(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    unit_move: &UnitMove<'_>,
) -> Result<(), MovementError> {
    let dest = unit_move.destination();
    let dest_id = ruleset.territory_id(dest);
    let power = unit_move.stack.power();
    let unit = unit_move.stack.unit();

    if is_territory_passable(state, dest_id, dest, power, unit).is_ok() {
        return Ok(());
    }

    if has_hostile_stacks(state, dest_id, power) {
        return Ok(());
    }

    if dest.kind() == TerritoryKind::Land {
        match state.owner(dest_id) {
            Some(owner) if owner.alliance != power.alliance => return Ok(()),
            None => return Ok(()),
            _ => {}
        }
    }

    if is_submarine_escape(state, ruleset, unit_move) {
        return Ok(());
    }

    Err(MovementError::InvalidCombatDestination(dest_id))
}

/// Validates movement paths (domain, adjacency, movement limit). Does not mutate.
pub fn validate(
    _state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'_>,
) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        check_unit_domain_on_path(unit_move)?;
        check_path_adjacency(ruleset, unit_move)?;
        check_movement_limit(ruleset, unit_move)?;
    }
    Ok(())
}

/// Relocate stacks from origin to destination without validating.
///
/// Takes unmoved stacks (`moved: false`) and places them at the destination with
/// `moved: true`.
pub fn apply_relocation<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    for unit_move in &movement.moves {
        let origin = ruleset.territory_id(unit_move.origin());
        let destination = ruleset.territory_id(unit_move.destination());
        state.take_generic_stack(ruleset, origin, &unit_move.stack)?;
        state.add_stack(destination, unit_move.stack.clone().with_moved(true));
    }
    Ok(())
}

/// Validate paths and relocate stacks from origin to destination.
///
/// TODO: Movement apply is generic-only (`take_generic_stack`). Carrier cargo and
/// aircraft fuel stacks are rejected with `NonGenericStack`. Extend take/merge so
/// all stack kinds can move with correct splittable identity.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate(state, ruleset, movement)?;
    apply_relocation(state, ruleset, movement)
}

/// Validate combat-move paths (shared checks plus passability and destination rules).
pub fn validate_combat_move(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    // TODO: AAA guns are not allowed to move in combat move, only noncombat.
    validate(state, ruleset, movement)?;
    for unit_move in &movement.moves {
        check_path_passable(state, ruleset, unit_move, true)?;
        check_combat_destination(state, ruleset, unit_move)?;
    }
    Ok(())
}

pub fn apply_combat_move<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_combat_move(state, ruleset, movement)?;
    apply_relocation(state, ruleset, movement)
}

/// Validate noncombat-move paths (shared checks plus full-path passability).
pub fn validate_noncombat_move(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'_>,
) -> Result<(), super::error::NextPhaseError> {
    validate(state, ruleset, movement)?;
    for unit_move in &movement.moves {
        check_path_passable(state, ruleset, unit_move, false)?;
    }
    Ok(())
}

pub fn apply_noncombat_move<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), super::error::NextPhaseError> {
    validate_noncombat_move(state, ruleset, movement)?;
    apply_relocation(state, ruleset, movement)
}
