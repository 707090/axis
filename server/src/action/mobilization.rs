use std::collections::BTreeMap;

use crate::ids::{TerritoryId, UnitId};
use crate::ruleset::Ruleset;
use crate::stack::{from_power, UnitStack, UnitStacks};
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

/// Validates placements against pending purchases and ownership/domain rules.
pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    action: &MobilizationAction<'_>,
) -> Result<(), NextPhaseError> {
    let mut pending_totals: BTreeMap<UnitId, u16> = BTreeMap::new();
    for stack in state.pending_purchases.iter() {
        *pending_totals
            .entry(ruleset.unit_id(stack.unit()))
            .or_insert(0) += stack.count();
    }

    let mut placed_totals: BTreeMap<UnitId, u16> = BTreeMap::new();
    for (&territory_id, stacks) in &action.placements {
        let territory = ruleset
            .territory(territory_id)
            .map_err(resolve_catalog_err)?;
        for stack in stacks.iter() {
            if !from_power(state.current_power)(stack) {
                return Err(NextPhaseError::ForeignPlacement);
            }
            if let UnitStack::Carrier(carrier) = stack {
                if !carrier.cargo.is_empty() {
                    return Err(NextPhaseError::NonEmptyCargo);
                }
            }
            let unit = stack.unit();
            if !unit.domain.allowed_on(territory.kind()) {
                return Err(NextPhaseError::DomainMismatch {
                    unit: unit.clone(),
                    territory: territory.clone(),
                });
            }
            match unit.domain {
                UnitDomain::Land => {
                    if !state
                        .owner(territory_id)
                        .map(|owner| std::ptr::eq(owner, state.current_power))
                        .unwrap_or(false)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Air => {
                    if territory.kind() == TerritoryKind::Land
                        && !state
                            .owner(territory_id)
                            .map(|owner| std::ptr::eq(owner, state.current_power))
                            .unwrap_or(false)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Sea => {}
            }
            *placed_totals
                .entry(ruleset.unit_id(unit))
                .or_insert(0) += stack.count();
        }
    }

    if placed_totals != pending_totals {
        return Err(NextPhaseError::PurchaseMismatch);
    }
    Ok(())
}

/// Validate and place units, collect income, clear pending purchases.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    action: MobilizationAction<'a>,
) -> Result<(), NextPhaseError> {
    validate(state, ruleset, &action)?;
    for (territory_id, stacks) in action.placements {
        for stack in stacks {
            state.add_stack(territory_id, stack);
        }
    }
    state.collect_income(ruleset);
    state.pending_purchases = UnitStacks::new();
    Ok(())
}
