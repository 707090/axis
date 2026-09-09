mod error;
mod layered;
mod movement;
mod placed;
mod unit_predicate;
mod unit_stack;
mod unit_stacks;

pub use error::StackError;
pub use layered::LayeredUnitStacks;
pub(crate) use movement::MAX_UNIT_MOVE_PATH_LEN;
pub use movement::{MoveAction, UnitMove, UnitMoves};
pub use placed::PlacedUnitStacks;
pub use unit_predicate::{
    ActiveAbilityPred, AndPredicate, BattleSide, BattleSidePred, NotPredicate, OrPredicate, UnitFilter, UnitPred, UnitPredicate, UnitStackSlice,
    enemy_has_suppressor, from_power, in_alliance_with, in_domain, with_ability, with_active_first_strike, with_active_submersible,
};
pub use unit_stack::{AbilityState, UnitStack};
pub use unit_stacks::UnitStacks;
