pub mod air_carrier;
pub mod air_landing;
mod combat;
pub mod combat_move;
mod commit;
mod error;
pub mod load;
mod noncombat;
mod path;
mod stranded;
mod travel_search;

use crate::domain::board::BoardTopology;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitMoves;
use crate::domain::state::GameState;
pub use combat_move::{BombardSelection, CombatMoveOrders};
pub use error::MovementError;
pub use stranded::{aircraft_can_safely_land_here, apply_stranded_aircraft_landing, restow_non_active_aircraft_onto_carriers, stranded_aircraft_owners};
pub use travel_search::{legal_strategic_bombing_destinations, legal_travel_destinations, shortest_travel_path};

/// Apply combat-move and strategic-bombing orders atomically.
///
/// Movement is atomic: assault paths, SBR paths, cross-list stack supply, and
/// per-destination bomber rules are fully validated before any board mutation.
/// Commit relocates stacks according to each move's `destination_layer` only when
/// planning succeeds.
pub fn apply_combat_move_orders<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    orders: &CombatMoveOrders<'a>,
    escorts_allowed: bool,
) -> Result<(), MovementError> {
    combat::plan_combat_move_orders(state, board, orders, escorts_allowed)?;
    state.turn_history.disengaged_territories = orders.disengaged_territories.iter().map(|territory| territory.id).collect();
    commit::commit_relocation(state, board, &orders.moves, TurnPhase::CombatMove)
}

/// Apply noncombat-move orders atomically.
///
/// Movement is atomic: every path is validated for domain, adjacency, movement
/// or fuel limits, and passability before any stack is relocated.
pub fn apply_noncombat_move<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, movement: &UnitMoves<'a>) -> Result<(), MovementError> {
    noncombat::plan_noncombat_moves(state, board, movement)?;
    commit::commit_relocation(state, board, movement, TurnPhase::NoncombatMove)
}

/// Commit already-validated relocation moves (submerge / interceptor commit after phase validators).
pub(crate) fn apply_relocation<'a>(
    state: &mut GameState<'a>,
    board: &BoardTopology<'_>,
    movement: &UnitMoves<'a>,
    phase: TurnPhase,
) -> Result<(), MovementError> {
    commit::commit_relocation(state, board, movement, phase)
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
