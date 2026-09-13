pub mod air_carrier;
pub mod air_landing;
mod combat;
pub mod combat_move;
mod commit;
mod error;
pub mod load;
mod noncombat;
mod path;
mod travel_search;

use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;
pub use combat_move::{BombardCommitment, CombatMoveOrders};
pub(crate) use commit::commit_bombard_commitments;
pub use error::MovementError;
pub use travel_search::{legal_travel_destinations, shortest_travel_path};

/// Apply combat-move and strategic-bombing orders atomically.
///
/// Movement is atomic: assault paths, SBR paths, cross-list stack supply, and
/// per-destination bomber rules are fully validated before any board mutation.
/// Commit relocates assault stacks on the board and places raiders in structure
/// airspace only when planning succeeds.
pub fn apply_combat_move_orders<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, orders: &CombatMoveOrders<'a>) -> Result<(), MovementError> {
    combat::plan_combat_move_orders(state, board, orders)?;
    commit::commit_relocation(state, board, &orders.assault, TurnPhase::CombatMove)?;
    commit::commit_sbr_relocation(state, &orders.strategic_bombing)?;
    // Runs after assault relocation commits so this turn's unload counts (the bombard cap) are
    // already recorded in turn history — see `commit_bombard_commitments`.
    commit_bombard_commitments(state, &orders.bombard)
}

/// Apply noncombat-move orders atomically.
///
/// Movement is atomic: every path is validated for domain, adjacency, movement
/// or fuel limits, and passability before any stack is relocated.
pub fn apply_noncombat_move<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, movement: &UnitMoves<'a>) -> Result<(), MovementError> {
    noncombat::plan_noncombat_moves(state, board, movement)?;
    commit::commit_relocation(state, board, movement, TurnPhase::NoncombatMove)
}

/// Relocate `movement` on a scratch copy of the board (planning only; no validation).
pub(crate) fn apply_relocation_scratch<'a>(
    scratch: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    commit::commit_relocation(scratch, board, movement, phase)
}
