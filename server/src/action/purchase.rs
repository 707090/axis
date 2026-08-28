use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, UnitStacks, from_power};
use crate::state::GameState;

use super::error::{NextPhaseError, resolve_catalog_err};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction<'a> {
    pub orders: UnitStacks<'a>,
}

impl<'a> PurchaseAction<'a> {
    pub fn new(orders: UnitStacks<'a>) -> Self {
        Self { orders }
    }

    pub fn resolve(
        ruleset: &'a Ruleset,
        orders: &openapi_gen::UnitStacks,
    ) -> Result<Self, NextPhaseError> {
        let orders = ruleset
            .resolve_stacks(orders)
            .map_err(resolve_catalog_err)?;
        Ok(Self { orders })
    }
}

/// Checks cost / IPC and purchase stack rules; does not mutate. Returns total IPC cost.
pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    action: &PurchaseAction<'_>,
) -> Result<u16, NextPhaseError> {
    let need = action.orders.iter().try_fold(0u16, |acc, stack| {
        if !from_power(state.current_power)(stack) {
            return Err(NextPhaseError::ForeignPlacement);
        }
        if let UnitStack::Carrier(carrier) = stack {
            if !carrier.cargo.is_empty() {
                return Err(NextPhaseError::NonEmptyCargo);
            }
        }
        acc.checked_add(stack.total_cost()?)
            .ok_or(NextPhaseError::CostOverflow {
                unit: stack.unit().clone(),
                count: stack.count(),
            })
    })?;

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
    state.pending_purchases = action.orders;
    Ok(())
}
