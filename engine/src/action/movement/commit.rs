use super::error::MovementError;
use super::load;
use super::path::is_blitzable_territory;
use crate::action::combat::decision::capture_territory;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::Resolve;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;

fn commit_unit_move<'a>(state: &mut GameState, board: &BoardTopology, unit_move: &UnitMove, phase: TurnPhase) -> Result<(), MovementError> {
    if phase == TurnPhase::CombatMove {
        state.turn_history.record_combat_unit_move(&state.catalogs, unit_move);
    }
    // Same-territory layer transfer (submerge → retreated, interceptors → airspace, …).
    // Uses combat-style take (ignores `moved`) so battle participants can still relocate layers.
    if unit_move.empty_path() {
        let origin = *unit_move.origin.resolve(&state.catalogs);
        return state.board.transfer_stack_board_layer(
            &state.catalogs,
            origin,
            BoardLayer::Default,
            unit_move.destination_layer,
            unit_move.stack.clone(),
        );
    }
    let origin = unit_move.origin;
    let final_dest = unit_move.destination();
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.board.take_stack_for_move(&state.catalogs, origin, &unit_move.stack)?;

    for step in unit_move.path() {
        match step {
            MoveAction::Travel(dest) => {
                current = *dest;
                // Blitz: take control of each empty hostile land hopped through (not the final dest).
                if phase == TurnPhase::CombatMove
                    && *dest != final_dest
                    && is_blitzable_territory(
                        &state.control,
                        &state.board,
                        &state.structures,
                        *dest.resolve(&state.catalogs),
                        *moving.power.resolve(&state.catalogs),
                        moving.unit.resolve(&state.catalogs),
                        &state.catalogs,
                    )
                {
                    let current = state.current_power();
                    let dest_territory = *dest.resolve(&state.catalogs);
                    capture_territory(&mut state.control, &mut state.ipc, current, dest_territory, &state.catalogs).map_err(|_| MovementError::InvalidPath)?;
                }
            }
            MoveAction::Load { territory, cargo } => {
                let at = *current.resolve(&state.catalogs);
                let land_from = *territory.resolve(&state.catalogs);
                load::validate_load_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    at,
                    &moving,
                    land_from,
                    cargo,
                    phase,
                    &state.catalogs,
                )?;
                load::apply_load_step(&state.catalogs, &mut state.board, &mut moving, *territory, cargo)?;
            }
            MoveAction::Unload(territory) => {
                let at = *current.resolve(&state.catalogs);
                let land_to = *territory.resolve(&state.catalogs);
                load::validate_unload_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    at,
                    &moving,
                    land_to,
                    phase,
                    &state.catalogs,
                )?;
                let current = state.current_power();
                load::apply_unload_step(&state.catalogs, &mut state.board, current, &mut moving, land_to, phase)?;
            }
        }
    }

    let placed = if moving.abilities(&state.catalogs).fuel().is_some() {
        moving.spend_fuel(&state.catalogs, unit_move.distance_travelled())?
    } else if unit_move.traveled() {
        moving.with_moved(&state.catalogs, true)
    } else {
        moving
    };
    let destination = *current.resolve(&state.catalogs);
    state.board.add_stack_to_layer(&state.catalogs, unit_move.destination_layer, destination, placed)?;
    Ok(())
}

pub(super) fn commit_relocation<'a>(state: &mut GameState, board: &BoardTopology, movement: &UnitMoves, phase: TurnPhase) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        commit_unit_move(state, board, unit_move, phase)?;
    }
    state.board.consolidate_stacks(&state.catalogs);
    Ok(())
}
