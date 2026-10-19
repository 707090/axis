mod error;

use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::catalog::Resolve;
use crate::domain::purchases::Purchases;
use crate::domain::research::ResearchRules;
use crate::domain::stack::UnitPred;
use crate::domain::state::GameState;
use crate::domain::structure::{StructureRepairReason, purchase_deploy_caps};
use crate::domain::tech::owned_techs;

pub use error::PurchaseError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurchaseAction {
    pub orders: Purchases,
}

impl PurchaseAction {
    pub fn new(orders: Purchases) -> Self {
        Self { orders }
    }
}

struct PlannedPurchase {
    ipc_cost: u16,
    mobilization_zone: Purchases,
}

fn plan_purchase(state: &GameState, action: &PurchaseAction, research: Option<&ResearchRules>) -> Result<PlannedPurchase, PurchaseError> {
    // Unit orders must belong to the active power and carriers must have empty cargo.
    for stack in action.orders.units.iter() {
        if !state.current_power().matches(&state.rules, stack) {
            return Err(PurchaseError::ForeignPlacement);
        }
        if stack.cargo(&state.rules).is_ok_and(|cargo| !cargo.is_empty()) {
            return Err(PurchaseError::NonEmptyCargo);
        }
    }

    // Repairs must target an owned, damaged structure with a valid repair amount.
    for (&(territory, structure), repair) in action.orders.repairs.iter() {
        if !state.is_territory_owned_by(territory, state.current_power) {
            return Err(PurchaseError::InvalidStructureRepair {
                territory,
                structure,
                reason: StructureRepairReason::NotControlled,
            });
        }
        if *repair == 0 {
            return Err(PurchaseError::InvalidStructureRepair {
                territory,
                structure,
                reason: StructureRepairReason::NoDamage,
            });
        }
        let Some(placement) = state.structures.get(&territory) else {
            return Err(PurchaseError::InvalidStructureRepair {
                territory,
                structure,
                reason: StructureRepairReason::NoStructure,
            });
        };
        if placement.structure != structure {
            return Err(PurchaseError::InvalidStructureRepair {
                territory,
                structure,
                reason: StructureRepairReason::StructureMismatch,
            });
        }
        if *repair > placement.damage {
            return Err(PurchaseError::InvalidStructureRepair {
                territory,
                structure,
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
        .filter(|stack| stack.unit.resolve(&state.rules).domain == UnitDomain::Sea)
        .try_fold(0u16, |acc, stack| acc.checked_add(stack.count))
        .ok_or(PurchaseError::UnitCountOverflow)?;
    let (total_cap, sea_cap) = purchase_deploy_caps(state, &action.orders.repairs);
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

    // Total IPC cost must fit in the wallet (Improved Shipyards discounts when owned).
    let owned = owned_techs(&state.techs, state.current_power);
    let ipc_cost = action.orders.total_cost(&state.rules, owned, research).ok_or(PurchaseError::CostOverflow)?;
    let have = state.ipc_of(state.current_power);
    if ipc_cost > have {
        return Err(PurchaseError::InsufficientIpc { need: ipc_cost, have });
    }

    Ok(PlannedPurchase {
        ipc_cost,
        mobilization_zone: action.orders.clone(),
    })
}

/// Spend IPC on unit/structure orders and repairs, storing unplaced orders in the mobilization zone.
///
/// Purchase is atomic: orders and wallet balance are fully validated before any
/// mutation. Planning checks unit ownership, carrier cargo, repair eligibility,
/// deploy capacity, and total IPC; commit deducts IPC, applies repairs, and records
/// the mobilization zone only when planning succeeds.
pub fn apply(state: &mut GameState, action: PurchaseAction, research: Option<&ResearchRules>) -> Result<(), PurchaseError> {
    let planned = plan_purchase(state, &action, research)?;

    // Deduct IPC and apply immediate structure repairs.
    *state.ipc_mut_of(state.current_power) -= planned.ipc_cost;
    for (&(territory, _structure), repair) in planned.mobilization_zone.repairs.iter() {
        if let Some(placement) = state.structures.get_mut(&territory) {
            placement.damage -= *repair;
        }
    }

    // Remaining orders are mobilized later in the turn.
    state.mobilization_zone = planned.mobilization_zone;
    Ok(())
}

#[cfg(test)]
mod tests {

    use super::apply;
    use crate::action::{NextPhaseError, PurchaseAction, PurchaseError};
    use crate::domain::api::convert::test::{purchase as wire_purchase, purchase_stack};
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::Resolve;
    use crate::domain::catalog::test::*;
    use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;
    use crate::domain::purchases::{Purchases, StructureRepairs};
    use crate::domain::stack::{UnitStack, UnitStacks};
    use crate::domain::state::GameState;
    use crate::random::test::TestGameRng;

    #[test]
    fn purchase_spends_ipc_and_sets_mobilization_zone() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 1), &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(PowerId::new(RED)), 17);
        assert_eq!(
            state.mobilization_zone.units,
            UnitStacks::single(UnitStack::new(
                *PowerId::new(RED).resolve(&rules),
                UnitId::new(INFANTRY).resolve(&rules).clone(),
                1,
            ))
        );
    }

    #[test]
    fn purchase_repairs_damaged_ic_immediately() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let eastland = TerritoryId::new(EASTLAND).resolve(&rules).clone();
        let ic = StructureId::new(0).resolve(&rules).clone();
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland.id, ic.id, 2),
        });
        apply(&mut state, purchase, None).unwrap();
        assert_eq!(state.ipc_of(state.current_power), 18);
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 0);
    }

    #[test]
    fn purchase_rejects_over_repair() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let eastland = TerritoryId::new(EASTLAND).resolve(&rules).clone();
        let ic = StructureId::new(0).resolve(&rules).clone();
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 1;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland.id, ic.id, 2),
        });
        let err = apply(&mut state, purchase, None).unwrap_err();
        assert!(matches!(err, PurchaseError::InvalidStructureRepair { .. }));
    }

    #[test]
    fn purchase_rejects_foreign_power_stacks() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let err = state.play_wire(&rules, &purchase_stack(BLUE, INFANTRY, 2), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ForeignPlacement));
    }

    #[test]
    fn purchase_rejects_carrier_with_cargo() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let err = state
            .play_wire(
                &rules,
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
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let err = state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 4), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 4, cap: 3 }));
    }

    #[test]
    fn purchase_allows_full_deploy_capacity() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 3), &mut rng).unwrap();
        assert_eq!(state.mobilization_zone.units.total_stacks_count(), Some(3));
    }

    #[test]
    fn increased_factory_production_raises_ipc_deploy_capacity() {
        use std::collections::BTreeSet;

        use crate::domain::tech::ids;

        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.techs.insert(PowerId::new(RED), BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]));
        // Eastland IPC 3 → 4 after 25% round-up.
        state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 4), &mut rng).unwrap();
        assert_eq!(state.mobilization_zone.units.total_stacks_count(), Some(4));

        let mut over = GameState::from_game_config(rules.clone(), &game_config.setup);
        over.techs.insert(PowerId::new(RED), BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]));
        let err = over.play_wire(&rules, &purchase_stack(RED, INFANTRY, 5), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 5, cap: 4 }));
    }

    #[test]
    fn increased_factory_production_raises_minor_ic_deploy_capacity() {
        use std::collections::{BTreeMap, BTreeSet};

        use crate::domain::api::openapi_gen;
        use crate::domain::rules::test::GameConfigBuilder;
        use crate::domain::structure::test::minor_industrial_complex;
        use crate::domain::tech::ids;

        let mut game_config = GameConfigBuilder::new("ifp-minor")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_INFANTRY])
            .land(2, RED)
            .structure(minor_industrial_complex())
            .structure_at(0, 0)
            .expect_build("ifp-minor");
        game_config.rules.techs = openapi_gen::RulesOverlayTechs {
            additional_properties: BTreeMap::from([(ids::INCREASED_FACTORY_PRODUCTION.get().to_string(), openapi_gen::Tech {})]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(ids::INCREASED_FACTORY_PRODUCTION.get(), "Increased Factory Production");
        }
        game_config.validate().expect("valid");
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut rng = TestGameRng::new();
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.techs.insert(PowerId::new(RED), BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]));
        // G40 minor mobilize 3 → 4.
        state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 4), &mut rng).unwrap();
        assert_eq!(state.mobilization_zone.units.total_stacks_count(), Some(4));

        let mut over = GameState::from_game_config(rules.clone(), &game_config.setup);
        over.techs.insert(PowerId::new(RED), BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]));
        let err = over.play_wire(&rules, &purchase_stack(RED, INFANTRY, 5), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 5, cap: 4 }));
    }

    #[test]
    fn increased_factory_production_halves_structure_repair_cost() {
        use std::collections::BTreeSet;

        use crate::domain::catalog::StructureId;
        use crate::domain::tech::ids;

        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let eastland = TerritoryId::new(EASTLAND).resolve(&rules).clone();
        let ic = StructureId::new(0).resolve(&rules).clone();
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 4;
        state.techs.insert(PowerId::new(RED), BTreeSet::from([ids::INCREASED_FACTORY_PRODUCTION]));

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland.id, ic.id, 4),
        });
        apply(&mut state, purchase, None).unwrap();
        // Half price: 4 damage for 2 IPC (starting wallet 20).
        assert_eq!(state.ipc_of(state.current_power), 18);
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 0);
    }

    #[test]
    fn purchase_rejects_exceeding_sea_deploy_capacity() {
        use crate::domain::catalog::test::{UNIT_DESTROYER, UNIT_INFANTRY, alliances_axis, powers_red};
        use crate::domain::rules::test::GameConfigBuilder;
        use crate::domain::structure::test::industrial_complex;

        let mut rng = TestGameRng::new();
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
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);

        let err = state.play_wire(&rules, &purchase_stack(RED, 1, 3), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsSeaDeployCapacity { count: 3, cap: 2 }));
    }

    #[test]
    fn purchase_allows_full_sea_deploy_capacity() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        // Destroyers cost 8 IPC; wallet is 20 so buy 2 (under Eastland sea cap of 3).
        state.play_wire(&rules, &purchase_stack(RED, DESTROYER, 2), &mut rng).unwrap();
        assert_eq!(state.mobilization_zone.units.total_stacks_count(), Some(2));
    }

    #[test]
    fn purchase_rejects_damage_reduced_capacity_without_repair() {
        use crate::domain::catalog::StructureId;

        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let eastland = TerritoryId::new(EASTLAND).resolve(&rules).clone();
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let err = state.play_wire(&rules, &purchase_stack(RED, INFANTRY, 2), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::ExceedsDeployCapacity { count: 2, cap: 1 }));

        let ic = StructureId::new(0).resolve(&rules).clone();
        let red = *PowerId::new(RED).resolve(&rules);
        let infantry = UnitId::new(INFANTRY).resolve(&rules).clone();
        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::single(UnitStack::new(red, infantry, 2)),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland.id, ic.id, 1),
        });
        apply(&mut state, purchase, None).unwrap();
        assert_eq!(state.mobilization_zone.units.total_stacks_count(), Some(2));
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 1);
    }

    #[test]
    fn purchase_repairs_only_succeed_without_unit_capacity() {
        use crate::domain::catalog::StructureId;

        let game_config = GameConfig::example_tiny();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let eastland = TerritoryId::new(EASTLAND).resolve(&rules).clone();
        let ic = StructureId::new(0).resolve(&rules).clone();
        state.structures.get_mut(&eastland.id).expect("IC on Eastland").damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland.id, ic.id, 2),
        });
        apply(&mut state, purchase, None).unwrap();
        assert!(state.mobilization_zone.units.is_empty());
    }

    fn shipyards_research_config() -> GameConfig {
        use crate::domain::api::openapi_gen::{self, Options, ResearchRules as WireResearchRules};
        use crate::domain::catalog::test::{UNIT_DESTROYER, alliances_axis, powers_red};
        use crate::domain::rules::test::GameConfigBuilder;
        use crate::domain::structure::test::industrial_complex;
        use crate::domain::tech::ids;
        use std::collections::BTreeMap;

        let mut game_config = GameConfigBuilder::new("shipyards-purchase")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_DESTROYER])
            .land(3, RED)
            .sea()
            .edge(0, 1)
            .structure(industrial_complex())
            .structure_at(0, 0)
            .expect_build("shipyards purchase");
        game_config.rules.techs = openapi_gen::RulesOverlayTechs {
            additional_properties: BTreeMap::from([(ids::IMPROVED_SHIPYARDS.get().to_string(), openapi_gen::Tech {})]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(ids::IMPROVED_SHIPYARDS.get(), "Improved Shipyards");
        }
        game_config.rules.options = Some(Options {
            research: Some(WireResearchRules {
                dice_cost: 5,
                success_threshold: 1,
                charts: vec![vec![ids::IMPROVED_SHIPYARDS.get()]],
                shipyard_discounts: Some(openapi_gen::ResearchRulesShipyardDiscounts {
                    additional_properties: BTreeMap::from([("0".into(), 2)]),
                }),
            }),
            ..Default::default()
        });
        game_config.validate().expect("shipyards purchase validates");
        game_config
    }

    #[test]
    fn improved_shipyards_discount_applies_when_tech_owned() {
        use crate::domain::catalog::CatalogResolved;
        use crate::domain::research::ResearchRules;
        use crate::domain::tech::ids;
        use std::collections::BTreeSet;

        let game_config = shipyards_research_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let research = ResearchRules::expect_from_wire(&rules, game_config.rules.options.as_ref().unwrap().research.as_ref().unwrap());
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        state.techs.insert(PowerId::new(RED), BTreeSet::from([ids::IMPROVED_SHIPYARDS]));
        let starting_ipc = state.ipc_of(PowerId::new(RED));
        let destroyer_cost = rules.expect_unit(UnitId::new(0)).stats.cost;
        let red = *PowerId::new(RED).resolve(&rules);
        let destroyer = UnitId::new(0).resolve(&rules).clone();
        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::single(UnitStack::new(red, destroyer, 1)),
            structures: Default::default(),
            repairs: StructureRepairs::new(),
        });
        apply(&mut state, purchase, Some(&research)).unwrap();
        assert_eq!(state.ipc_of(PowerId::new(RED)), starting_ipc - (destroyer_cost - 2));
    }

    #[test]
    fn improved_shipyards_no_discount_without_tech() {
        use crate::domain::catalog::CatalogResolved;
        use crate::domain::research::ResearchRules;

        let game_config = shipyards_research_config();
        let rules = std::sync::Arc::new(game_config.try_rules().expect("validated"));
        let research = ResearchRules::expect_from_wire(&rules, game_config.rules.options.as_ref().unwrap().research.as_ref().unwrap());
        let mut state = GameState::from_game_config(rules.clone(), &game_config.setup);
        let starting_ipc = state.ipc_of(PowerId::new(RED));
        let destroyer_cost = rules.expect_unit(UnitId::new(0)).stats.cost;
        let red = *PowerId::new(RED).resolve(&rules);
        let destroyer = UnitId::new(0).resolve(&rules).clone();
        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::single(UnitStack::new(red, destroyer, 1)),
            structures: Default::default(),
            repairs: StructureRepairs::new(),
        });
        apply(&mut state, purchase, Some(&research)).unwrap();
        assert_eq!(state.ipc_of(PowerId::new(RED)), starting_ipc - destroyer_cost);
    }
}
