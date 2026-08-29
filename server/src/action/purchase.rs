use crate::domain::purchases::{PurchaseCostError, Purchases};
use crate::domain::stack::{UnitStack, from_power};
use crate::domain::state::GameState;
use crate::domain::structure::validate_structure_repair;

use super::error::NextPhaseError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction<'a> {
    pub orders: Purchases<'a>,
}

impl<'a> PurchaseAction<'a> {
    pub fn new(orders: Purchases<'a>) -> Self {
        Self { orders }
    }
}

fn validate_units(state: &GameState<'_>, orders: &Purchases<'_>) -> Result<(), NextPhaseError> {
    orders.units.iter().try_for_each(|stack| {
        if !from_power(state.current_power)(stack) {
            return Err(NextPhaseError::ForeignPlacement);
        }
        if let UnitStack::Carrier(carrier) = stack {
            if !carrier.cargo.is_empty() {
                return Err(NextPhaseError::NonEmptyCargo);
            }
        }
        stack.total_cost().map(|_| ()).map_err(|err| match err {
            NextPhaseError::CostOverflow { unit, count } => {
                NextPhaseError::CostOverflow { unit, count }
            }
            other => other,
        })
    })?;
    Ok(())
}

fn validate_structures(_orders: &Purchases<'_>) -> Result<(), NextPhaseError> {
    Ok(())
}

fn validate_repairs(state: &GameState<'_>, orders: &Purchases<'_>) -> Result<(), NextPhaseError> {
    for ((territory, structure), repair) in orders.repairs.iter() {
        validate_structure_repair(
            &state.structures,
            state.owner(territory.id),
            territory,
            structure,
            repair,
            state.current_power,
        )?;
    }
    Ok(())
}

/// Checks cost / IPC and purchase rules; does not mutate. Returns total IPC cost.
pub fn validate(state: &GameState<'_>, action: &PurchaseAction<'_>) -> Result<u16, NextPhaseError> {
    validate_units(state, &action.orders)?;
    validate_structures(&action.orders)?;
    validate_repairs(state, &action.orders)?;
    let need = action.orders.total_cost()?;

    let have = state.ipc_of(state.current_power);
    if need > have {
        return Err(NextPhaseError::InsufficientIpc { need, have });
    }
    Ok(need)
}

/// Validate and apply purchase: spend IPC, repair structures, store pending orders.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    action: PurchaseAction<'a>,
) -> Result<(), NextPhaseError> {
    let need = validate(state, &action)?;
    if let Some(wallet) = state.ipc.get_mut(state.current_power.id.as_usize()) {
        *wallet -= need;
    }

    for ((territory, _structure), repair) in action.orders.repairs.iter() {
        if let Some(placement) = state.structures.get_mut(territory.id) {
            placement.damage -= repair;
        }
    }

    state.pending_purchases = action.orders;
    Ok(())
}

impl From<PurchaseCostError> for NextPhaseError {
    fn from(_: PurchaseCostError) -> Self {
        Self::UnitCountOverflow
    }
}
