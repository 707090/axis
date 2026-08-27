//! Helpers for building OpenAPI [`PhaseAction`](crate::openapi_gen::PhaseAction) values in tests
//! and demos from catalog ID stack/move DTOs.

use crate::api_convert::{
    placed_stacks_to_openapi, unit_movement_to_openapi, unit_stacks_to_openapi,
};
use crate::dto::stack::{PlacedUnitStacksIds, UnitMovementIds, UnitStacksIds};
use crate::ids::TerritoryId;
use crate::openapi_gen;

pub fn purchase(orders: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase {
        orders: Box::new(unit_stacks_to_openapi(&orders)),
    })
}

pub fn combat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_to_openapi(&movement);
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves: openapi.moves,
    })
}

pub fn noncombat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_to_openapi(&movement);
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
            select_aaa_casualties: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn select_attacker_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(
        openapi_gen::PhaseActionSelectAttackerSubmerge {
            select_attacker_submerge: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn select_defender_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(
        openapi_gen::PhaseActionSelectDefenderSubmerge {
            select_defender_submerge: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn select_defender_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(
        openapi_gen::PhaseActionSelectDefenderCasualties {
            select_defender_casualties: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn press(casualties: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(unit_stacks_to_openapi(&casualties)),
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
            casualties: Box::new(unit_stacks_to_openapi(&casualties)),
            order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
                territory: territory.into().get(),
            }),
        },
    )
}

pub fn mobilization(placements: impl Into<PlacedUnitStacksIds>) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: placed_stacks_to_openapi(&placements.into()),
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
