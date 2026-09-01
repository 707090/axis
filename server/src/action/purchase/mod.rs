mod error;

use crate::domain::purchases::Purchases;
use crate::domain::stack::from_power;
use crate::domain::state::GameState;
use crate::domain::structure::StructureRepairReason;

use super::error::NextPhaseError;

pub use error::PurchaseError;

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

fn map_stack_cost_err(err: NextPhaseError) -> PurchaseError {
    match err {
        NextPhaseError::CostOverflow { unit, count } => PurchaseError::CostOverflow { unit, count },
        other => panic!("unexpected stack cost error: {other:?}"),
    }
}

fn plan_purchase<'a>(state: &GameState<'a>, action: &PurchaseAction<'a>) -> Result<PlannedPurchase<'a>, PurchaseError> {
    // Unit orders must belong to the active power and carriers must have empty cargo.
    for stack in action.orders.units.iter() {
        if !from_power(state.current_power())(stack) {
            return Err(PurchaseError::ForeignPlacement);
        }
        if stack.abilities.cargo.as_ref().is_some_and(|cargo| !cargo.is_empty()) {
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
        NextPhaseError::UnitCountOverflow => PurchaseError::UnitCountOverflow,
        other => map_stack_cost_err(other),
    })?;
    let have = state.ipc_of(state.current_power());
    if ipc_cost > have {
        return Err(PurchaseError::InsufficientIpc { need: ipc_cost, have });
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
pub fn apply<'a>(state: &mut GameState<'a>, action: PurchaseAction<'a>) -> Result<(), PurchaseError> {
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

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::action::{NextPhaseError, PurchaseAction, PurchaseError, TurnPhase};
    use crate::domain::api::convert::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::stack::{UnitStack, UnitStacks};
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{purchase as wire_purchase, purchase_stack};

    #[test]
    fn purchase_spends_ipc_and_sets_pending() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1)).unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(RED))), 17);
        assert_eq!(
            state.pending_purchases.units,
            UnitStacks::single(UnitStack::new(catalogs.power_at(PowerId::new(RED)), catalogs.unit_at(UnitId::new(INFANTRY)), 1,))
        );
    }

    #[test]
    fn purchase_repairs_damaged_ic_immediately() {
        use crate::domain::catalog::StructureId;
        use crate::domain::purchases::{Purchases, StructureRepairs};

        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let ic = catalogs.structure_at(StructureId::new(0));
        state.structures.get_mut(eastland.id).expect("IC on Eastland").damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        apply(&mut state, purchase).unwrap();
        assert_eq!(state.ipc_of(state.current_power()), 18);
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 0);
    }

    #[test]
    fn purchase_rejects_over_repair() {
        use crate::domain::catalog::StructureId;
        use crate::domain::purchases::{Purchases, StructureRepairs};

        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let ic = catalogs.structure_at(StructureId::new(0));
        state.structures.get_mut(eastland.id).expect("IC on Eastland").damage = 1;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        let err = apply(&mut state, purchase).unwrap_err();
        assert!(matches!(err, PurchaseError::InvalidStructureRepair { .. }));
    }

    #[test]
    fn purchase_rejects_foreign_power_stacks() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state.play_wire(catalogs, ruleset, &purchase_stack(BLUE, INFANTRY, 2)).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ForeignPlacement));
    }

    #[test]
    fn purchase_rejects_carrier_with_cargo() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &wire_purchase(unit_stacks_single(wire_stack_carrier(
                    RED,
                    TRANSPORT,
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                ))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::NonEmptyCargo));
    }
}
