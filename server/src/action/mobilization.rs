use crate::domain::stack::{PlacedUnitStacks, UnitStacks};
use crate::domain::state::GameState;

use super::error::NextPhaseError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: PlacedUnitStacks<'a>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: impl Into<PlacedUnitStacks<'a>>) -> Self {
        Self {
            placements: placements.into(),
        }
    }
}

/// Take every placement stack from a clone of pending purchases, checking
/// ownership/domain rules for each destination. Fails if any take misses or
/// purchases remain unplaced.
fn take_placements<'a>(
    state: &GameState<'a>,
    action: &MobilizationAction<'a>,
) -> Result<PlacedUnitStacks<'a>, NextPhaseError> {
    let mut remaining = state.pending_purchases.clone();
    let mut placed = PlacedUnitStacks::new();
    for (territory, stacks) in action.placements.iter() {
        let owner = state.owner(territory.id);
        for stack in stacks.iter() {
            let taken = remaining
                .take(stack)
                .map_err(|_| NextPhaseError::PurchaseMismatch)?;
            placed.place(territory, owner, taken)?;
        }
    }
    if !remaining.is_empty() {
        return Err(NextPhaseError::PurchaseMismatch);
    }
    Ok(placed)
}

/// Validate and place units, clear pending purchases.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    action: MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    let placements = take_placements(state, &action)?;
    for (territory, stacks) in placements {
        for stack in stacks {
            state.add_stack(territory, stack);
        }
    }
    state.pending_purchases = UnitStacks::new();
    Ok(())
}
