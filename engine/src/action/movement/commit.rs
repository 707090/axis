use std::collections::BTreeMap;

use super::combat_move::BombardCommitment;
use super::error::MovementError;
use super::load;
use crate::domain::board::BoardTopology;
use crate::domain::catalog::{TerritoryId, UnitId};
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

/// Validate and record shore-bombardment commitments declared during Combat Move.
///
/// Runs after assault relocation has committed (see
/// [`crate::action::movement::apply_combat_move_orders`]), so `TurnHistory::combat_unload_count`
/// already reflects this turn's unloads. Each commitment's ships must actually be present, able to
/// bombard, and sitting in a sea zone clear of enemy warships; and no ship-count may be
/// over-claimed: the total of one unit type committed from one sea zone can't exceed how many are
/// actually there (so a ship can support only one assault, even split across several land
/// targets), and the total committed from one sea zone into one land can't exceed how many land
/// units that sea zone unloaded into it this turn.
pub(crate) fn commit_bombard_commitments<'a>(state: &mut GameState<'a>, commitments: &[BombardCommitment<'a>]) -> Result<(), MovementError> {
    let current_power = state.current_power();

    let mut committed_by_sea_unit: BTreeMap<(TerritoryId, UnitId), u16> = BTreeMap::new();
    let mut committed_by_sea_land: BTreeMap<(TerritoryId, TerritoryId), u16> = BTreeMap::new();

    for commitment in commitments {
        if commitment.stack.power != current_power || commitment.stack.unit.bombard_attack().is_none() {
            return Err(MovementError::BombardShipNotCapable {
                unit: commitment.stack.unit.id,
            });
        }
        if state.is_territory_hostile(commitment.sea, current_power) {
            return Err(MovementError::BombardSeaZoneHostile(commitment.sea.id));
        }

        let sea_unit = committed_by_sea_unit.entry((commitment.sea.id, commitment.stack.unit.id)).or_insert(0);
        *sea_unit = sea_unit.saturating_add(commitment.stack.count);

        let sea_land = committed_by_sea_land.entry((commitment.sea.id, commitment.land.id)).or_insert(0);
        *sea_land = sea_land.saturating_add(commitment.stack.count);
    }

    for (&(sea, unit), &requested) in &committed_by_sea_unit {
        let available: u16 = state.board.stacks_in(sea).iter().filter(|s| s.power == current_power && s.unit.id == unit).map(|s| s.count).sum();
        if requested > available {
            return Err(MovementError::InsufficientUnits {
                territory: sea,
                unit,
                need: requested,
                have: available,
            });
        }
    }

    for (&(sea, land), &requested) in &committed_by_sea_land {
        let cap = state.turn_history.combat_unload_count(sea, land);
        if requested > cap {
            return Err(MovementError::BombardOverCommitted { sea, land, requested, cap });
        }
    }

    for commitment in commitments {
        state.turn_history.record_bombard_commitment(commitment.sea.id, commitment.land.id, commitment.stack.unit.id, commitment.stack.count);
    }

    Ok(())
}
