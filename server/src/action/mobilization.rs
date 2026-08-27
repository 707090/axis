use std::collections::BTreeMap;

use crate::ids::TerritoryId;
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, UnitStacks};
use crate::state::GameState;
use crate::territory::TerritoryKind;
use crate::unit::UnitDomain;
use crate::dto::turn::MobilizationActionIds;

use super::error::{resolve_catalog_err, NextPhaseError};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: BTreeMap<TerritoryId, UnitStacks<'a>>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: BTreeMap<TerritoryId, UnitStacks<'a>>) -> Self {
        Self { placements }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &MobilizationActionIds,
    ) -> Result<Self, NextPhaseError> {
        let mut placements = BTreeMap::new();
        for (territory_id, stacks_ids) in &ids.placements {
            // Ensure the territory id is valid before accepting placements there.
            let _ = ruleset
                .territory(*territory_id)
                .map_err(resolve_catalog_err)?;
            let stacks = ruleset
                .resolve_stacks(stacks_ids)
                .map_err(resolve_catalog_err)?;
            placements.insert(*territory_id, stacks);
        }
        Ok(Self { placements })
    }
}

fn owned_by_current(state: &GameState<'_>, territory_id: TerritoryId) -> bool {
    state
        .owner(territory_id)
        .map(|owner| std::ptr::eq(owner, state.current_power))
        .unwrap_or(false)
}

/// Take every placement stack from a clone of pending purchases, checking
/// ownership/domain rules for each destination. Fails if any take misses or
/// purchases remain unplaced.
fn take_placements<'a>(
    state: &GameState<'a>,
    ruleset: &Ruleset,
    action: &MobilizationAction<'a>,
) -> Result<Vec<(TerritoryId, UnitStack<'a>)>, NextPhaseError> {
    let mut remaining = state.pending_purchases.clone();
    let mut placed = Vec::new();
    for (&territory_id, stacks) in &action.placements {
        let territory = ruleset
            .territory(territory_id)
            .map_err(resolve_catalog_err)?;
        for stack in stacks.iter() {
            let unit = stack.unit();
            if !unit.domain.allowed_on(territory.kind()) {
                return Err(NextPhaseError::DomainMismatch {
                    unit: unit.clone(),
                    territory: territory.clone(),
                });
            }
            match unit.domain {
                UnitDomain::Land => {
                    if !owned_by_current(state, territory_id) {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Air => {
                    if territory.kind() == TerritoryKind::Land
                        && !owned_by_current(state, territory_id)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Sea => {}
            }
            let taken = remaining
                .take(stack)
                .map_err(|_| NextPhaseError::PurchaseMismatch)?;
            placed.push((territory_id, taken));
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
    ruleset: &Ruleset,
    action: &MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    take_placements(state, ruleset, action)?;
    Ok(())
}

/// Validate and place units, collect income, clear pending purchases.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    action: MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    let placements = take_placements(state, ruleset, &action)?;
    for (territory_id, stack) in placements {
        state.add_stack(territory_id, stack);
    }
    state.collect_income(ruleset);
    state.pending_purchases = UnitStacks::new();
    Ok(())
}
