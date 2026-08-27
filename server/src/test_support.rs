//! Helpers for building OpenAPI [`PhaseAction`](crate::openapi_gen::PhaseAction) values in tests
//! and demos from catalog ID stack/move DTOs.

use std::collections::BTreeMap;

use crate::dto::stack::{
    PlacedUnitStacksIds, UnitMoveIds, UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use crate::ids::TerritoryId;
use crate::openapi_gen;

fn generic_stack_openapi(stack: &crate::dto::stack::GenericStackIds) -> openapi_gen::GenericStack {
    openapi_gen::GenericStack {
        power: stack.power.get(),
        unit: stack.unit.get(),
        count: stack.count,
        moved: Some(stack.moved),
    }
}

fn unit_stack_openapi(stack: &UnitStackIds) -> openapi_gen::UnitStack {
    match stack {
        UnitStackIds::Generic(stack) => {
            openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                power: stack.power.get(),
                unit: stack.unit.get(),
                count: stack.count,
                moved: Some(stack.moved),
            })
        }
        UnitStackIds::Carrier(stack) => {
            openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
                power: stack.power.get(),
                unit: stack.unit.get(),
                cargo: Box::new(unit_stacks_openapi(&stack.cargo)),
                moved: Some(stack.moved),
            }))
        }
        UnitStackIds::Aircraft(stack) => {
            openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                stack: generic_stack_openapi(&stack.stack),
                fuel: stack.fuel,
            })
        }
    }
}

pub fn unit_stacks_openapi(stacks: &UnitStacksIds) -> openapi_gen::UnitStacks {
    stacks
        .iter()
        .map(|stack| Box::new(unit_stack_openapi(stack)))
        .collect()
}

fn unit_move_openapi(mv: &UnitMoveIds) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        path: mv.path.iter().map(|t| t.get()).collect(),
        unit: mv.unit.get(),
        count: mv.count,
    }
}

fn unit_movement_openapi(movement: &UnitMovementIds) -> openapi_gen::UnitMovement {
    openapi_gen::UnitMovement {
        moves: movement.moves.iter().map(unit_move_openapi).collect(),
    }
}

pub fn purchase(orders: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase {
        orders: Box::new(unit_stacks_openapi(&orders)),
    })
}

pub fn combat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_openapi(&movement);
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves: openapi.moves,
    })
}

pub fn noncombat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_openapi(&movement);
    openapi_gen::PhaseAction::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove {
        moves: openapi.moves,
    })
}

pub fn resolve_combat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: territory.into().get(),
    })
}

pub fn select_aaa_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(
        openapi_gen::PhaseActionSelectAaaCasualties {
            select_aaa_casualties: Box::new(unit_stacks_openapi(&stacks)),
        },
    )
}

pub fn select_attacker_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(
        openapi_gen::PhaseActionSelectAttackerSubmerge {
            select_attacker_submerge: Box::new(unit_stacks_openapi(&stacks)),
        },
    )
}

pub fn select_defender_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(
        openapi_gen::PhaseActionSelectDefenderSubmerge {
            select_defender_submerge: Box::new(unit_stacks_openapi(&stacks)),
        },
    )
}

pub fn select_defender_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(
        openapi_gen::PhaseActionSelectDefenderCasualties {
            select_defender_casualties: Box::new(unit_stacks_openapi(&stacks)),
        },
    )
}

pub fn press(casualties: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(unit_stacks_openapi(&casualties)),
            order: openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {}),
        },
    )
}

pub fn retreat(
    casualties: UnitStacksIds,
    territory: impl Into<TerritoryId>,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(unit_stacks_openapi(&casualties)),
            order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
                territory: territory.into().get(),
            }),
        },
    )
}

pub fn mobilization(placements: impl Into<PlacedUnitStacksIds>) -> openapi_gen::PhaseAction {
    let placements = placements.into();
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in &placements {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(unit_stacks_openapi(stacks)),
        );
    }
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: openapi_gen::MobilizationActionPlacements {
            additional_properties,
        },
    })
}

pub fn empty_combat_move() -> openapi_gen::PhaseAction {
    combat_move(UnitMovementIds::default())
}

pub fn empty_noncombat_move() -> openapi_gen::PhaseAction {
    noncombat_move(UnitMovementIds::default())
}

pub fn empty_mobilization() -> openapi_gen::PhaseAction {
    mobilization(PlacedUnitStacksIds::new())
}
