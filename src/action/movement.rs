use crate::ruleset::Ruleset;
use crate::stack::{UnitMovement, UnitStack};
use crate::state::GameState;
use crate::dto::stack::UnitMoveIds;

use super::error::NextPhaseError;

fn unit_move_ids(ruleset: &Ruleset, unit_move: &crate::stack::UnitMove<'_>) -> UnitMoveIds {
    UnitMoveIds {
        path: unit_move
            .path
            .iter()
            .map(|territory| ruleset.territory_id(territory))
            .collect(),
        unit: ruleset.unit_id(unit_move.unit),
        count: unit_move.count,
    }
}

/// Validates movement paths (domain, adjacency, movement limit). Does not mutate.
pub fn validate(
    _state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMovement<'_>,
) -> Result<(), NextPhaseError> {
    for unit_move in &movement.moves {
        if unit_move.count == 0 {
            continue;
        }
        if unit_move.path.len() < 2 {
            return Err(NextPhaseError::InvalidPath);
        }

        let unit = unit_move.unit;

        for territory in &unit_move.path {
            if !unit.domain.allowed_on(territory.kind()) {
                return Err(NextPhaseError::DomainMismatch {
                    unit: unit.clone(),
                    territory: (*territory).clone(),
                });
            }
        }

        for window in unit_move.path.windows(2) {
            let from = ruleset.territory_id(window[0]);
            let to = ruleset.territory_id(window[1]);
            if !ruleset.board.neighbors(from).contains(&to) {
                return Err(NextPhaseError::NotAdjacent { from, to });
            }
        }

        let hops = u8::try_from(unit_move.path.len() - 1).map_err(|_| {
            NextPhaseError::PathTooLong(unit_move_ids(ruleset, unit_move))
        })?;
        if hops > unit.stats.movement {
            return Err(NextPhaseError::ExceedsMovement {
                unit_move: unit_move_ids(ruleset, unit_move),
                movement_limit: unit.stats.movement,
            });
        }
    }
    Ok(())
}

/// Validate paths and relocate stacks from origin to destination.
///
/// Takes unmoved stacks (`moved: false`) and places them at the destination with
/// `moved: true`.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMovement<'a>,
) -> Result<(), NextPhaseError> {
    validate(state, ruleset, movement)?;
    for unit_move in &movement.moves {
        if unit_move.count == 0 {
            continue;
        }
        let origin = ruleset.territory_id(unit_move.path[0]);
        let destination = ruleset.territory_id(
            unit_move
                .path
                .last()
                .copied()
                .ok_or(NextPhaseError::InvalidPath)?,
        );
        let unmoved = UnitStack::new(state.current_power, unit_move.unit, unit_move.count);
        state.take_generic_stack(ruleset, origin, &unmoved)?;
        state.add_stack(destination, unmoved.with_moved(true));
    }
    Ok(())
}
