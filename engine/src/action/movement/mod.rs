pub mod air_carrier;
pub mod air_landing;
mod combat;
pub mod combat_move;
mod commit;
mod error;
mod graded;
pub mod load;
mod noncombat;
mod path;
mod stranded;
pub mod strategic_bombing;
mod travel_search;

use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;
pub use combat_move::{BombardSelection, CombatMoveOrders};
pub use error::{MovementError, NeedsCompanion, NeedsContinuation};
pub use graded::{GradedDestination, grade_unit_move, graded_load_destinations, graded_travel_destinations, graded_unload_destinations};
pub use stranded::{aircraft_can_safely_land_here, apply_stranded_aircraft_landing, restow_non_active_aircraft_onto_carriers, stranded_aircraft_owners};
pub use travel_search::{legal_strategic_bombing_destinations, legal_travel_destinations, shortest_travel_path};

/// Apply combat-move and strategic-bombing orders atomically.
///
/// Movement is atomic: assault paths, SBR paths, cross-list stack supply, and
/// per-destination bomber rules are fully validated before any board mutation.
/// All mutations run on a scratch copy; live state is replaced only after commit
/// succeeds end-to-end (no partial relocation on error).
pub fn apply_combat_move_orders<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    orders: &CombatMoveOrders<'a>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    combat::validate_combat_move_orders(state, board, orders, escorts_allowed)?;
    let mut scratch = state.clone();
    scratch.turn_history.disengaged_territories = orders.disengaged_territories.iter().map(|territory| territory.id).collect();
    commit::commit_relocation(&mut scratch, board, &orders.moves, TurnPhase::CombatMove)?;
    *state = scratch;
    Ok(())
}

/// Apply noncombat-move orders atomically.
///
/// Movement is atomic: every path is validated for domain, adjacency, movement
/// or fuel limits, and passability before any stack is relocated. Commit mutates
/// a scratch copy only; live state is replaced after the full relocation succeeds.
pub fn apply_noncombat_move<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, movement: &UnitMoves<'a>) -> Result<(), MovementError> {
    noncombat::validate_noncombat_moves(state, board, movement)?;
    let mut scratch = state.clone();
    commit::commit_relocation(&mut scratch, board, movement, TurnPhase::NoncombatMove)?;
    *state = scratch;
    Ok(())
}

/// Commit already-validated relocation moves (submerge / interceptor commit after phase validators).
///
/// Relocates on a scratch copy and assigns live state only when every move succeeds.
pub(crate) fn apply_relocation<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    let mut scratch = state.clone();
    commit::commit_relocation(&mut scratch, board, movement, phase)?;
    *state = scratch;
    Ok(())
}

/// Relocate `movement` on a scratch copy of the board (planning only; no validation).
pub(crate) fn apply_relocation_scratch<'a>(
    scratch: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    apply_relocation(scratch, board, movement, phase)
}
