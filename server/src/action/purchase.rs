use crate::domain::purchases::Purchases;
use crate::domain::stack::from_power;
use crate::domain::state::GameState;
use crate::domain::structure::StructureRepairReason;

use super::error::PurchaseError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction<'a> {
    pub orders: Purchases<'a>,
}

impl<'a> PurchaseAction<'a> {
    pub fn new(orders: Purchases<'a>) -> Self {
        Self { orders }
    }
}

struct PlannedPurchase<'a> {
    ipc_cost: u16,
    pending: Purchases<'a>,
}

fn plan_purchase<'a>(
    state: &GameState<'a>,
    action: &PurchaseAction<'a>,
) -> Result<PlannedPurchase<'a>, PurchaseError> {
    // Unit orders must belong to the active power and carriers must have empty cargo.
    for stack in action.orders.units.iter() {
        if !from_power(state.current_power())(stack) {
            return Err(PurchaseError::ForeignPlacement);
        }
        if stack
            .abilities
            .cargo
            .as_ref()
            .is_some_and(|cargo| !cargo.is_empty())
        {
            return Err(PurchaseError::NonEmptyCargo);
        }
    }

    // Repairs must target an owned, damaged structure with a valid repair amount.
    for ((territory, structure), repair) in action.orders.repairs.iter() {
        match state.owner(territory.id) {
            Some(owner) if owner.id == state.current_power().id => {}
            _ => {
                return Err(PurchaseError::InvalidStructureRepair {
                    territory: territory.id,
                    structure: structure.id,
                    reason: StructureRepairReason::NotControlled,
                });
            }
        }
        if repair == 0 {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NoDamage,
            });
        }
        let Some(placement) = state.structures.get(territory.id) else {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NoStructure,
            });
        };
        if placement.structure != structure {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::StructureMismatch,
            });
        }
        if repair > placement.damage {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::OverRepair,
            });
        }
        // TODO(docs/backlog/game-history-for-logic.md): require control since turn start
    }

    // Total IPC cost must fit in the wallet.
    let ipc_cost = action.orders.total_cost().map_err(|err| match err {
        crate::action::error::NextPhaseError::UnitCountOverflow => PurchaseError::UnitCountOverflow,
        other => PurchaseError::from_stack_cost(other),
    })?;
    let have = state.ipc_of(state.current_power());
    if ipc_cost > have {
        return Err(PurchaseError::InsufficientIpc {
            need: ipc_cost,
            have,
        });
    }

    Ok(PlannedPurchase {
        ipc_cost,
        pending: action.orders.clone(),
    })
}

/// Spend IPC on unit/structure orders and repairs, storing unplaced orders as pending.
///
/// Purchase is atomic: orders and wallet balance are fully validated before any
/// mutation. Planning checks unit ownership, carrier cargo, repair eligibility,
/// and total IPC; commit deducts IPC, applies repairs, and records pending
/// mobilization orders only when planning succeeds.
pub fn apply<'a>(
    state: &mut GameState<'a>,
    action: PurchaseAction<'a>,
) -> Result<(), PurchaseError> {
    let planned = plan_purchase(state, &action)?;

    // Deduct IPC and apply immediate structure repairs.
    *state.ipc_mut_of(state.current_power()) -= planned.ipc_cost;
    for ((territory, _structure), repair) in planned.pending.repairs.iter() {
        if let Some(placement) = state.structures.get_mut(territory.id) {
            placement.damage -= repair;
        }
    }

    // Remaining orders are mobilized later in the turn.
    state.pending_purchases = planned.pending;
    Ok(())
}
