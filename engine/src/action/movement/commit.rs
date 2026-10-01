use super::error::MovementError;
use super::load;
use super::path::is_blitzable_territory;
use crate::action::combat::decision::capture_territory;
use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;

fn commit_unit_move<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, unit_move: &UnitMove<'a>, phase: TurnPhase) -> Result<(), MovementError> {
    if phase == TurnPhase::CombatMove {
        state.turn_history.record_combat_unit_move(unit_move);
    }
    // Same-territory layer transfer (submerge → retreated, interceptors → airspace, …).
    // Uses combat-style take (ignores `moved`) so battle participants can still relocate layers.
    if unit_move.path().is_empty() {
        return state.board.transfer_stack_board_layer(unit_move.origin, BoardLayer::Default, unit_move.destination_layer, unit_move.stack.clone());
    }
    let origin = unit_move.origin;
    let final_dest = unit_move.destination().id;
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.board.take_stack_for_move(origin.id, &unit_move.stack)?;

    for step in unit_move.path() {
        match step {
            MoveAction::Travel(dest) => {
                current = *dest;
                // Blitz: take control of each empty hostile land hopped through (not the final dest).
                if phase == TurnPhase::CombatMove
                    && dest.id != final_dest
                    && is_blitzable_territory(&state.control, &state.board, &state.structures, *dest, moving.power, moving.unit)
                {
                    let current = state.current_power();
                    capture_territory(&mut state.control, &mut state.ipc, current, *dest).map_err(|_| MovementError::InvalidPath)?;
                }
            }
            MoveAction::Load { territory, cargo } => {
                load::validate_load_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    current,
                    &moving,
                    *territory,
                    cargo,
                    phase,
                )?;
                load::apply_load_step(&mut state.board, &mut moving, *territory, cargo)?;
            }
            MoveAction::Unload(territory) => {
                load::validate_unload_step(&state.control, state.current_power(), board, current, &moving, *territory, phase)?;
                // Combat Move amphibious unload is announce-only: intent is stored in
                // `turn_history.combat_unloads` and beaches materialize at land-battle start.
                if phase != TurnPhase::CombatMove {
                    let current = state.current_power();
                    load::apply_unload_step(&mut state.board, current, &mut moving, *territory, phase)?;
                }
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
    state.board.add_stack_to_layer(unit_move.destination_layer, current, placed)?;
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
