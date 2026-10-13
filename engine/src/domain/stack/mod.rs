mod board_placements;
mod cargo;
mod error;
mod layered;
mod movement;
mod placed;
mod unit_predicate;
mod unit_stack;
mod unit_stacks;

pub use board_placements::{BOARD_LAYER_COUNT, BoardLayer, BoardPlacements, empty_board_placements};
pub use cargo::{
    cargo_accepts_unit, cargo_has_capacity_for_unit, cargo_matches, cargo_remaining_capacity_for_unit, carrier_can_accept_cargoes, counts_from_stacks,
    counts_from_wire, layout_matches, unit_matches_filter, wire_cargo_matches,
};
pub use error::StackError;
pub use layered::LayeredUnitStacks;
pub(crate) use movement::MAX_UNIT_MOVE_PATH_LEN;
pub use movement::{MoveAction, UnitMove, UnitMoveInBatch, UnitMoves, UnloadsWithLocation};
pub use placed::PlacedUnitStacks;
pub use unit_predicate::{
    ActiveAbilityPred, AndPredicate, BattleSide, BattleSidePred, NotPredicate, OrPredicate, UnitFilter, UnitPred, UnitPredicate, UnitStackSlice,
    enemy_has_suppressor, from_power, in_alliance_with, in_domain, with_ability, with_active_first_strike, with_active_submersible,
};
pub use unit_stack::{UnitAbilityView, UnitAbilityViewMut, UnitStack};
pub use unit_stacks::UnitStacks;

#[cfg(any(test, feature = "test-support"))]
pub mod test;
