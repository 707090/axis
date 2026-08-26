use crate::combat::{eligible_submerge, BattleSide};
use crate::ids::TerritoryId;
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, UnitStacks};
use crate::state::GameState;

use super::error::NextPhaseError;

/// Validates that every stack in `selection` can be taken from the eligible submerge set.
pub fn validate(
    state: &GameState<'_>,
    _ruleset: &Ruleset,
    selection: &[UnitStack<'_>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let mut eligible = eligible_submerge(
        state.stacks_in(battle.territory),
        state.current_power,
        side,
    );
    for stack in selection {
        eligible
            .take(stack)
            .map_err(|_| NextPhaseError::InvalidSubmerge)?;
    }
    Ok(())
}

/// Validate and move selected stacks into the battle's submerged pool.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    selection: &[UnitStack<'a>],
    side: BattleSide,
) -> Result<(), NextPhaseError> {
    validate(state, ruleset, selection, side)?;
    let territory = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .territory;
    for stack in selection {
        move_stack_to_submerged(state, ruleset, territory, stack.clone())?;
    }
    Ok(())
}

/// Remove `stack` from the battle territory and park it in `ActiveBattle.submerged`.
fn move_stack_to_submerged<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    territory: TerritoryId,
    stack: UnitStack<'a>,
) -> Result<(), NextPhaseError> {
    state.remove_matching(ruleset, territory, &stack)?;
    let battle = state
        .active_battle
        .as_mut()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    battle.submerged.merge(stack);
    Ok(())
}

/// Return submerged stacks to the battle territory (e.g. when the battle ends).
pub fn restore_submerged<'a>(
    state: &mut GameState<'a>,
    territory: TerritoryId,
    submerged: UnitStacks<'a>,
) -> Result<(), NextPhaseError> {
    let stacks = state.stacks.entry(territory).or_default();
    for stack in submerged {
        stacks.merge(stack);
    }
    Ok(())
}
