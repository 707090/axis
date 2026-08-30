use super::super::air_landing::check_air_noncombat_destination;
use super::super::error::MovementError;
use super::super::phase::TurnPhase;
use super::commit::map_commit_err;
use super::path::{check_path_intermediates_passable, plan_unit_move_path};
use crate::domain::board::BoardTopology;
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;

pub(super) fn plan_noncombat_moves(state: &GameState<'_>, board: &BoardTopology, movement: &UnitMoves<'_>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        plan_unit_move_path(state, board, unit_move, TurnPhase::NoncombatMove)?;
        check_path_intermediates_passable(state, unit_move)?;
        // TODO: This currently allows noncombat into enemy transport. Is that actually allowed?
        if state.is_territory_hostile(unit_move.destination(), unit_move.stack.power) {
            return Err(MovementError::InvalidMovementDestination(unit_move.destination().id));
        }
        if unit_move.stack.spends_fuel() {
            check_air_noncombat_destination(state, unit_move)?;
        }
    }
    let mut scratch = state.clone();
    for unit_move in &movement.moves {
        scratch.take_stack_for_move(unit_move.origin.id, &unit_move.stack).map_err(map_commit_err)?;
    }
    Ok(())
}
