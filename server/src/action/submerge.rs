use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, eligible_submerge};
use crate::domain::stack::UnitStack;
use crate::domain::state::GameState;

use super::error::NextPhaseError;

/// Validates that every stack in `selection` can be taken from the eligible submerge set.
pub fn validate(
    battle_stacks: &[UnitStack<'_>],
    current_power: PowerDef<'_>,
    selection: &[UnitStack<'_>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    let mut eligible = eligible_submerge(battle_stacks, current_power, side);
    for stack in selection {
        eligible
            .take_unit(stack)
            .map_err(|_| NextPhaseError::InvalidSubmerge)?;
    }
    Ok(())
}

/// Validate and move selected stacks into the battle's submerged pool.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    selection: &[UnitStack<'a>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    validate(battle_stacks, state.current_power(), selection, side)?;
    for stack in selection {
        state.move_to_submerged_in_active_battle(stack.clone())?;
    }
    Ok(())
}
