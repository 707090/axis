use std::collections::BTreeMap;

use crate::ids::UnitId;
use crate::ruleset::Ruleset;
use crate::stack::UnitStack;
use crate::state::GameState;
use crate::territory::{Territory, TerritoryKind};
use crate::unit::{Unit, UnitDomain};
use crate::dto::turn::MobilizationActionIds;

use super::error::{resolve_catalog_err, NextPhaseError};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobilizationAction<'a> {
    pub placements: Vec<(&'a Unit, &'a Territory, u16)>,
}

impl<'a> MobilizationAction<'a> {
    pub fn new(placements: Vec<(&'a Unit, &'a Territory, u16)>) -> Self {
        Self { placements }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &MobilizationActionIds,
    ) -> Result<Self, NextPhaseError> {
        let mut placements = Vec::with_capacity(ids.placements.len());
        for &(unit_id, territory_id, count) in &ids.placements {
            let unit = ruleset.unit(unit_id).map_err(resolve_catalog_err)?;
            let territory = ruleset
                .territory(territory_id)
                .map_err(resolve_catalog_err)?;
            placements.push((unit, territory, count));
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
    for &(unit, count) in &state.pending_purchases {
        *pending_totals.entry(ruleset.unit_id(unit)).or_insert(0) += count;
    }

    let mut placed_totals: BTreeMap<UnitId, u16> = BTreeMap::new();
    for &(unit, territory, count) in &action.placements {
        if count == 0 {
            continue;
        }
        let unit_id = ruleset.unit_id(unit);
        let territory_id = ruleset.territory_id(territory);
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
        *placed_totals.entry(unit_id).or_insert(0) += count;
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
    for &(unit, territory, count) in &action.placements {
        if count == 0 {
            continue;
        }
        state.add_stack(
            ruleset.territory_id(territory),
            UnitStack::new(state.current_power, unit, count),
        );
    }
    state.collect_income(ruleset);
    state.pending_purchases.clear();
    Ok(())
}
