use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::unit::Unit;
use crate::dto::turn::PurchaseActionIds;

use super::error::{resolve_catalog_err, NextPhaseError};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction<'a> {
    pub orders: Vec<(&'a Unit, u16)>,
}

impl<'a> PurchaseAction<'a> {
    pub fn new(orders: Vec<(&'a Unit, u16)>) -> Self {
        Self { orders }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &PurchaseActionIds,
    ) -> Result<Self, NextPhaseError> {
        let mut orders = Vec::with_capacity(ids.orders.len());
        for &(unit_id, count) in &ids.orders {
            let unit = ruleset.unit(unit_id).map_err(resolve_catalog_err)?;
            orders.push((unit, count));
        }
        Ok(Self { orders })
    }
}

/// Checks cost / IPC only; does not mutate. Returns total IPC cost.
pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    action: &PurchaseAction<'_>,
) -> Result<u16, NextPhaseError> {
    let mut need = 0u16;
    for &(unit, count) in &action.orders {
        if count == 0 {
            continue;
        }
        let total_cost = u16::from(unit.stats.cost).checked_mul(count).ok_or(
            NextPhaseError::CostOverflow {
                unit: unit.clone(),
                count,
            },
        )?;
        need = need
            .checked_add(total_cost)
            .ok_or(NextPhaseError::CostOverflow {
                unit: unit.clone(),
                count: total_cost,
            })?;
    }

    let have = state.ipc_of(ruleset, state.current_power);
    if need > have {
        return Err(NextPhaseError::InsufficientIpc { need, have });
    }
    Ok(need)
}

/// Validate and apply purchase: spend IPC and store pending orders.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    action: PurchaseAction<'a>,
) -> Result<(), NextPhaseError> {
    let need = validate(state, ruleset, &action)?;
    if let Some(wallet) = state
        .ipc
        .get_mut(ruleset.power_id(state.current_power).as_usize())
    {
        *wallet -= need;
    }
    state.pending_purchases = action
        .orders
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .collect();
    Ok(())
}
