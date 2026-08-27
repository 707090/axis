//! Helpers for building OpenAPI [`PhaseAction`](crate::openapi_gen::PhaseAction) values in tests
//! and demos from catalog ID stack/move DTOs.

use crate::api_convert::{
    phase_action_attacker_press, phase_action_attacker_retreat, phase_action_combat_move,
    phase_action_mobilization, phase_action_noncombat_move, phase_action_purchase,
    phase_action_resolve_combat, phase_action_select_aaa_casualties,
    phase_action_select_attacker_submerge, phase_action_select_defender_casualties,
    phase_action_select_defender_submerge,
};
use crate::dto::stack::{PlacedUnitStacksIds, UnitMovementIds, UnitStacksIds};
use crate::ids::TerritoryId;
use crate::openapi_gen;

pub fn purchase(orders: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_purchase(orders)
}

pub fn combat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    phase_action_combat_move(movement)
}

pub fn noncombat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    phase_action_noncombat_move(movement)
}

pub fn resolve_combat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    phase_action_resolve_combat(territory.into())
}

pub fn select_aaa_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(stacks)
}

pub fn select_attacker_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_submerge(stacks)
}

pub fn select_defender_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_select_defender_submerge(stacks)
}

pub fn select_defender_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_select_defender_casualties(stacks)
}

pub fn press(casualties: UnitStacksIds) -> openapi_gen::PhaseAction {
    phase_action_attacker_press(casualties)
}

pub fn retreat(
    casualties: UnitStacksIds,
    territory: impl Into<TerritoryId>,
) -> openapi_gen::PhaseAction {
    phase_action_attacker_retreat(casualties, territory.into())
}

pub fn mobilization(placements: impl Into<PlacedUnitStacksIds>) -> openapi_gen::PhaseAction {
    phase_action_mobilization(placements.into())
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
