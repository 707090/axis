use crate::api_convert;
use crate::ruleset::Ruleset;
use crate::stack::{UnitMove, UnitMoves};
use crate::state::GameState;

use super::error::NextPhaseError;

pub fn check_unit_domain_on_path(unit_move: &UnitMove<'_>) -> Result<(), NextPhaseError> {
    let unit = unit_move.stack.unit();
    for territory in &unit_move.path {
        if !unit.domain.allowed_on(territory.kind()) {
            return Err(NextPhaseError::DomainMismatch {
                unit: unit.clone(),
                territory: (*territory).clone(),
            });
        }
    }
    Ok(())
}

/// Validates movement paths (domain, adjacency, movement limit). Does not mutate.
pub fn validate(
    _state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'_>,
) -> Result<(), NextPhaseError> {
    for unit_move in &movement.moves {
        if unit_move.path.len() < 2 {
            return Err(NextPhaseError::InvalidPath);
        }

        check_unit_domain_on_path(unit_move)?;

        for window in unit_move.path.windows(2) {
            let from = ruleset.territory_id(window[0]);
            let to = ruleset.territory_id(window[1]);
            if !ruleset.board.neighbors(from).contains(&to) {
                return Err(NextPhaseError::NotAdjacent { from, to });
            }
        }

        let hops = u16::try_from(unit_move.path.len() - 1).map_err(|_| {
            NextPhaseError::PathTooLong(api_convert::borrowed_unit_move_to_ids(ruleset, unit_move))
        })?;
        if hops > unit_move.stack.unit().stats.movement {
            return Err(NextPhaseError::ExceedsMovement {
                unit_move: api_convert::borrowed_unit_move_to_ids(ruleset, unit_move),
                movement_limit: unit_move.stack.unit().stats.movement,
            });
        }
    }
    Ok(())
}

/// Validate paths and relocate stacks from origin to destination.
///
/// Takes unmoved stacks (`moved: false`) and places them at the destination with
/// `moved: true`.
///
/// TODO: Movement apply is generic-only (`take_generic_stack`). Carrier cargo and
/// aircraft fuel stacks are rejected with `NonGenericStack`. Extend take/merge so
/// all stack kinds can move with correct splittable identity.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), NextPhaseError> {
    validate(state, ruleset, movement)?;
    for unit_move in &movement.moves {
        let origin = ruleset.territory_id(unit_move.path[0]);
        let destination = ruleset.territory_id(
            unit_move
                .path
                .last()
                .copied()
                .ok_or(NextPhaseError::InvalidPath)?,
        );
        state.take_generic_stack(ruleset, origin, &unit_move.stack)?;
        state.add_stack(destination, unit_move.stack.clone().with_moved(true));
    }
    Ok(())
}
