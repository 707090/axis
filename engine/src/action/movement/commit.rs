use super::error::MovementError;
use super::load;
use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;

fn commit_unit_move<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, unit_move: &UnitMove<'a>, phase: TurnPhase) -> Result<(), MovementError> {
    if phase == TurnPhase::CombatMove {
        state.turn_history.record_combat_unit_move(unit_move);
    }
    let origin = unit_move.origin;
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.board.take_stack_for_move(origin.id, &unit_move.stack)?;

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
                load::apply_unload_step(state, &mut moving, *territory, phase)?;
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
    state.board.add_stack(current, placed)?;
    Ok(())
}

pub(super) fn commit_relocation<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        commit_unit_move(state, board, unit_move, phase)?;
    }
    state.board.consolidate_stacks();
    Ok(())
}

pub(super) fn commit_sbr_relocation<'a>(state: &mut GameState<'a>, movement: &UnitMoves<'a>) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        let origin = unit_move.origin;
        let dest = unit_move.destination();
        state.turn_history.record_attack_source(dest.id, origin.id);
        state.board.take_stack_for_move(origin.id, &unit_move.stack)?;
        let placed = unit_move.stack.clone().spend_fuel(unit_move.hops())?;
        state.board.add_stack_to_airspace(dest, placed)?;
    }
    state.board.consolidate_stacks();
    Ok(())
}
