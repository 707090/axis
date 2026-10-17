use super::error::MovementError;
use super::load;
use super::path::is_blitzable_territory;
use crate::action::combat::decision::capture_territory;
use crate::domain::catalog::Resolve;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::{BoardLayer, MoveAction, UnitMove, UnitMoves};
use crate::domain::state::GameState;

fn commit_unit_move(state: &mut GameState, unit_move: &UnitMove) -> Result<(), MovementError> {
    let board = &state.rules.board;
    let phase = state.phase;
    if phase == TurnPhase::CombatMove {
        state.turn_history.record_combat_unit_move(&state.rules, unit_move);
    }
    // Same-territory layer transfer (submerge → retreated, interceptors → airspace, …).
    // Uses combat-style take (ignores `moved`) so battle participants can still relocate layers.
    if unit_move.empty_path() {
        let origin = *unit_move.origin.resolve(&state.rules);
        return state.board.transfer_stack_board_layer(&state.rules, origin, BoardLayer::Default, unit_move.destination_layer, unit_move.stack.clone());
    }
    let origin = unit_move.origin;
    let final_dest = unit_move.destination();
    let mut current = origin;
    let mut moving = unit_move.stack.clone();
    state.board.take_stack_for_move(&state.rules, origin, &unit_move.stack)?;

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
                        *dest.resolve(&state.rules),
                        *moving.power.resolve(&state.rules),
                        moving.unit.resolve(&state.rules),
                        &state.rules,
                    )
                {
                    let current = state.current_power();
                    let dest_territory = *dest.resolve(&state.rules);
                    capture_territory(&mut state.control, &mut state.ipc, current, dest_territory, &state.rules).map_err(|_| MovementError::InvalidPath)?;
                }
            }
            MoveAction::Load { territory, cargo } => {
                let at = *current.resolve(&state.rules);
                let land_from = *territory.resolve(&state.rules);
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
                    &state.rules,
                )?;
                load::apply_load_step(&state.rules, &mut state.board, &mut moving, *territory, cargo)?;
            }
            MoveAction::Unload(territory) => {
                let at = *current.resolve(&state.rules);
                let land_to = *territory.resolve(&state.rules);
                load::validate_unload_step(
                    &state.control,
                    &state.board,
                    state.current_power(),
                    board,
                    at,
                    &moving,
                    land_to,
                    phase,
                    &state.rules,
                )?;
                // Combat Move unload is announce-only here: `record_combat_unit_move` (above) already
                // logged the (sea, land) edge, so leave the cargo aboard `moving` -- it's placed back
                // onto the board unchanged below -- and let `materialize_amphibious_unloads_for_land`
                // apply the real unload once the land's invading sea battles resolve.
                if phase == TurnPhase::NoncombatMove {
                    load::apply_unload_step(&state.rules, &mut state.board, state.current_power, &mut moving, land_to, BoardLayer::Default)?;
                }
            }
        }
    }

    let placed = if moving.fuel(&state.rules).is_some() {
        moving.spend_fuel(&state.rules, unit_move.distance_travelled())?
    } else if unit_move.traveled() {
        moving.with_moved(&state.rules, true)
    } else {
        moving
    };
    let destination = *current.resolve(&state.rules);
    state.board.add_stack_to_layer(&state.rules, unit_move.destination_layer, destination, placed)?;
    Ok(())
}

pub(super) fn commit_relocation(state: &mut GameState, movement: &UnitMoves) -> Result<(), MovementError> {
    for unit_move in &movement.moves {
        commit_unit_move(state, unit_move)?;
    }
    state.board.consolidate_stacks(&state.rules);
    Ok(())
}
