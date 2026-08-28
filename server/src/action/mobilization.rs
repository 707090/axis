use std::collections::BTreeMap;

use crate::catalog::Catalogs;
use crate::catalog::TerritoryId;
use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::stack::{PlacedUnitStacks, UnitStacks};
use crate::state::GameState;

use super::error::{NextPhaseError, resolve_catalog_err};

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

    pub fn resolve(
        catalogs: &'a Catalogs,
        placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    ) -> Result<Self, NextPhaseError> {
        Ok(Self {
            placements: catalogs
                .resolve_placed_stacks(placements)
                .map_err(resolve_catalog_err)?,
        })
    }
}

/// Take every placement stack from a clone of pending purchases, checking
/// ownership/domain rules for each destination. Fails if any take misses or
/// purchases remain unplaced.
fn take_placements<'a>(
    state: &GameState<'a>,
    catalogs: &'a Catalogs,
    action: &MobilizationAction<'a>,
) -> Result<PlacedUnitStacks<'a>, NextPhaseError> {
    let mut remaining = state.pending_purchases.clone();
    let mut placed = PlacedUnitStacks::new();
    for (territory_id, stacks) in action.placements.iter() {
        let territory = catalogs
            .territory(territory_id)
            .map_err(resolve_catalog_err)?;
        let owner = state.owner(territory_id);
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

/// Validates placements against pending purchases and ownership/domain rules.
pub fn validate<'a>(
    state: &GameState<'a>,
    catalogs: &Catalogs,
    action: &MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    take_placements(state, catalogs, action)?;
    Ok(())
}

/// Validate and place units, collect income, clear pending purchases.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    catalogs: &'a Catalogs,
    _ruleset: &Ruleset,
    action: MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    let placements = take_placements(state, catalogs, &action)?;
    for (territory_id, stacks) in placements {
        for stack in stacks {
            state.add_stack(territory_id, stack);
        }
    }
    state.collect_income(catalogs);
    state.pending_purchases = UnitStacks::new();
    Ok(())
}
