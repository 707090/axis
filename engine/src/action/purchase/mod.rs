mod error;

use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::board::BoardTopology;
use crate::domain::purchases::Purchases;
use crate::domain::stack::UnitPred;
use crate::domain::state::GameState;
use crate::domain::structure::{StructureRepairReason, purchase_deploy_caps};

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

fn plan_purchase<'a>(state: &GameState<'a>, board: &BoardTopology<'_>, action: &PurchaseAction<'a>) -> Result<PlannedPurchase<'a>, PurchaseError> {
    // Unit orders must belong to the active power and carriers must have empty cargo.
    for stack in action.orders.units.iter() {
        if !state.current_power().matches(stack) {
            return Err(PurchaseError::ForeignPlacement);
        }
        if stack.abilities.cargo.as_ref().is_some_and(|cargo| !cargo.is_empty()) {
            return Err(PurchaseError::NonEmptyCargo);
        }
    }

    // Repairs must target an owned, damaged structure with a valid repair amount.
    for ((territory, structure), repair) in action.orders.repairs.iter() {
        if !state.is_territory_owned_by(territory.id, state.current_power()) {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NotControlled,
            });
        }
        if *repair == 0 {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NoDamage,
            });
        }
        let Some(placement) = state.structures.get(&territory.id) else {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::NoStructure,
            });
        };
        if placement.structure != *structure {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::StructureMismatch,
            });
        }
        if *repair > placement.damage {
            return Err(PurchaseError::InvalidStructureRepair {
                territory: territory.id,
                structure: structure.id,
                reason: StructureRepairReason::OverRepair,
            });
        }
    }

    // Aggregate unit count must fit IC deploy capacity (sea units also need coastal capacity).
    let unit_count = action.orders.units.total_stacks_count().ok_or(PurchaseError::UnitCountOverflow)?;
    let sea_count = action
        .orders
        .units
        .iter()
        .filter(|stack| stack.unit.domain == UnitDomain::Sea)
        .try_fold(0u16, |acc, stack| acc.checked_add(stack.count))
        .ok_or(PurchaseError::UnitCountOverflow)?;
    let (total_cap, sea_cap) = purchase_deploy_caps(state, board, &action.orders.repairs);
    if unit_count > total_cap {
        return Err(PurchaseError::ExceedsDeployCapacity {
            count: unit_count,
            cap: total_cap,
        });
    }
    if sea_count > sea_cap {
        return Err(PurchaseError::ExceedsSeaDeployCapacity {
            count: sea_count,
            cap: sea_cap,
        });
    }

    // Total IPC cost must fit in the wallet.
    let ipc_cost = action.orders.total_cost().ok_or(PurchaseError::CostOverflow)?;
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
/// deploy capacity, and total IPC; commit deducts IPC, applies repairs, and records
/// pending mobilization orders only when planning succeeds.
pub fn apply<'a>(state: &mut GameState<'a>, board: &BoardTopology<'_>, action: PurchaseAction<'a>) -> Result<(), PurchaseError> {
    let planned = plan_purchase(state, board, &action)?;

    // Deduct IPC and apply immediate structure repairs.
    *state.ipc_mut_of(state.current_power()) -= planned.ipc_cost;
    for ((territory, _structure), repair) in planned.pending.repairs.iter() {
        if let Some(placement) = state.structures.get_mut(&territory.id) {
            placement.damage -= *repair;
        }
    }

    // Remaining orders are mobilized later in the turn.
    state.pending_purchases = planned.pending;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::action::{NextPhaseError, PurchaseAction, PurchaseError};
    use crate::domain::api::convert::test::{purchase as wire_purchase, purchase_stack};
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, StructureDef, TerritoryDef, TerritoryId, UnitDef, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::purchases::{Purchases, StructureRepairs};
    use crate::domain::stack::{UnitStack, UnitStacks};
    use crate::domain::state::GameState;
    use crate::random::test::TestCombatRng;

    #[test]
    fn purchase_spends_ipc_and_sets_pending() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, INFANTRY, 1),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))), 17);
        assert_eq!(
            state.pending_purchases.units,
            UnitStacks::single(UnitStack::new(
                PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED))),
                UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY))),
                1,
            ))
        );
    }

    #[test]
    fn purchase_repairs_damaged_ic_immediately() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        apply(&mut state, &ruleset.board, purchase).unwrap();
        assert_eq!(state.ipc_of(state.current_power()), 18);
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 0);
    }

    #[test]
    fn purchase_rejects_over_repair() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 1;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        let err = apply(&mut state, &ruleset.board, purchase).unwrap_err();
        assert!(matches!(err, PurchaseError::InvalidStructureRepair { .. }));
    }

    #[test]
    fn purchase_rejects_foreign_power_stacks() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(BLUE, INFANTRY, 2),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ForeignPlacement));
    }

    #[test]
    fn purchase_rejects_carrier_with_cargo() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &wire_purchase(unit_stacks_single(wire_stack_carrier(
                    RED,
                    TRANSPORT,
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                ))),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::NonEmptyCargo));
    }

    #[test]
    fn purchase_rejects_exceeding_deploy_capacity() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, INFANTRY, 4),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 4, cap: 3 }));
    }

    #[test]
    fn purchase_allows_full_deploy_capacity() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, INFANTRY, 3),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.pending_purchases.units.total_stacks_count(), Some(3));
    }

    #[test]
    fn purchase_rejects_exceeding_sea_deploy_capacity() {
        use crate::domain::catalog::test::{UNIT_DESTROYER, UNIT_INFANTRY, alliances_axis, powers_red};
        use crate::domain::ruleset::test::GameConfigBuilder;
        use crate::domain::structure::test::industrial_complex;

        let mut rng = TestCombatRng::new();
        // Inland (id 0, IPC 3) landlocked + Coast (id 1, IPC 2) adjacent to sea → total 5, sea 2.
        let game_config = GameConfigBuilder::new("purchase-sea-cap")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY, &UNIT_DESTROYER])
            .land(3, RED)
            .land(2, RED)
            .sea()
            .edge(0, 1)
            .edge(1, 2)
            .structure(industrial_complex())
            .structure_at(0, 0)
            .structure_at(1, 0)
            .expect_build("purchase-sea-cap");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);

        let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &purchase_stack(RED, 1, 3), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsSeaDeployCapacity { count: 3, cap: 2 }));
    }

    #[test]
    fn purchase_allows_full_sea_deploy_capacity() {
        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        // Destroyers cost 8 IPC; wallet is 20 so buy 2 (under Eastland sea cap of 3).
        state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, DESTROYER, 2),
                &mut rng,
            )
            .unwrap();
        assert_eq!(state.pending_purchases.units.total_stacks_count(), Some(2));
    }

    #[test]
    fn purchase_rejects_damage_reduced_capacity_without_repair() {
        use crate::domain::catalog::StructureId;

        let mut rng = TestCombatRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let err = state
            .play_wire(
                &catalogs,
                &ruleset,
                &GameConfigOptionalRules::default(),
                &purchase_stack(RED, INFANTRY, 2),
                &mut rng,
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 2, cap: 1 }));

        let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::single(UnitStack::new(red, infantry, 2)),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 1),
        });
        apply(&mut state, &ruleset.board, purchase).unwrap();
        assert_eq!(state.pending_purchases.units.total_stacks_count(), Some(2));
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 1);
    }

    #[test]
    fn purchase_repairs_only_succeed_without_unit_capacity() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        apply(&mut state, &ruleset.board, purchase).unwrap();
        assert!(state.pending_purchases.units.is_empty());
    }
}
