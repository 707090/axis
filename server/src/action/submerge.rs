use crate::domain::catalog::{TerritoryDef, TerritoryId};
use crate::domain::combat::{BattleSide, eligible_submerge};
use crate::domain::stack::{UnitStack, UnitStacks};
use crate::domain::state::GameState;

use super::error::NextPhaseError;

/// Validates that every stack in `selection` can be taken from the eligible submerge set.
pub fn validate(
    state: &GameState<'_>,
    selection: &[UnitStack<'_>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let mut eligible = eligible_submerge(
        state.stacks_in(battle.territory.id),
        state.current_power,
        side,
    );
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
    selection: &[UnitStack<'a>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    validate(state, selection, side)?;
    let territory = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .territory
        .id;
    for stack in selection {
        move_stack_to_submerged(state, territory, stack.clone())?;
    }
    Ok(())
}

/// Remove `stack` from the battle territory and park it in `ActiveBattle.submerged`.
///
/// Uses unit identity (ignores `moved`) so the parked stack keeps its real movement flag.
fn move_stack_to_submerged<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryId,
    stack: UnitStack<'a>,
) -> Result<(), NextPhaseError> {
    let stacks = state
        .stacks
        .get_mut(&territory)
        .ok_or(NextPhaseError::InvalidSubmerge)?;
    let taken = stacks
        .take_unit(&stack)
        .map_err(|_| NextPhaseError::InvalidSubmerge)?;
    if stacks.is_empty() {
        state.stacks.remove(&territory);
    }
    let battle = state
        .active_battle
        .as_mut()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    battle.submerged.merge(taken);
    Ok(())
}

/// Return submerged stacks to the battle territory (e.g. when the battle ends).
pub fn restore_submerged<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryDef<'a>,
    submerged: UnitStacks<'a>,
) -> Result<(), NextPhaseError> {
    let stacks = state.stacks.or_default_stacks(territory);
    for stack in submerged {
        stacks.merge(stack);
    }
    Ok(())
}
