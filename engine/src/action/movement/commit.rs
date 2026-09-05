use super::super::error::NextPhaseError;
use super::super::load;
use super::super::phase::TurnPhase;
use super::error::MovementError;
use crate::domain::board::BoardTopology;
use crate::domain::stack::{MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;

pub(super) fn map_commit_err(err: NextPhaseError) -> MovementError {
    match err {
        NextPhaseError::MovementError(e) => e,
        NextPhaseError::InsufficientUnits { territory, unit, need, have } => MovementError::InsufficientUnits { territory, unit, need, have },
        other => panic!("unexpected movement commit error: {other:?}"),
    }
}

fn map_placement_err(err: NextPhaseError) -> MovementError {
    match err {
        NextPhaseError::DomainMismatch { unit, territory } => MovementError::DomainMismatch { unit, territory },
        NextPhaseError::MovementError(MovementError::DomainMismatch { unit, territory }) => MovementError::DomainMismatch { unit, territory },
        other => panic!("unexpected stack placement during movement: {other:?}"),
    }
}

fn commit_unit_move<'a>(state: &mut GameState<'a>, board: &BoardTopology, unit_move: &UnitMove<'a>, phase: TurnPhase) -> Result<(), MovementError> {
    if phase == TurnPhase::CombatMove {
        state.turn_history.record_combat_unit_move(unit_move);
    }
    let origin = unit_move.origin;
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.take_stack_for_move(origin.id, &unit_move.stack).map_err(map_commit_err)?;

    for step in unit_move.path() {
        match step {
            MoveAction::Travel(dest) => {
                current = *dest;
            }
            MoveAction::Load { territory, cargo } => {
                load::validate_load_step(state, board, current, &moving, *territory, cargo, phase)?;
                load::apply_load_step(state, &mut moving, *territory, cargo).map_err(map_commit_err)?;
            }
            MoveAction::Unload(territory) => {
                load::validate_unload_step(state, board, current, &moving, *territory, phase)?;
                load::apply_unload_step(state, &mut moving, *territory).map_err(map_commit_err)?;
            }
        }
    }

    let placed = if moving.spends_fuel() {
        moving.spend_fuel(unit_move.hops())?
    } else if unit_move.traveled() {
        moving.with_moved(true)
    } else {
        moving
    };
    state.add_stack(current, placed).map_err(map_placement_err)?;
    Ok(())
}

pub(super) fn commit_relocation<'a>(state: &mut GameState<'a>, board: &BoardTopology, movement: &UnitMoves<'a>, phase: TurnPhase) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        commit_unit_move(state, board, unit_move, phase)?;
    }
    Ok(())
}

pub(super) fn commit_sbr_relocation<'a>(state: &mut GameState<'a>, movement: &UnitMoves<'a>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        let origin = unit_move.origin;
        let dest = unit_move.destination();
        state.turn_history.record_attack_source(dest.id, origin.id);
        state.take_stack_for_move(origin.id, &unit_move.stack).map_err(map_commit_err)?;
        let placed = unit_move.stack.clone().spend_fuel(unit_move.hops())?;
        state.add_stack_to_airspace(dest, placed).map_err(map_placement_err)?;
    }
    Ok(())
}
