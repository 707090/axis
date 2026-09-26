//! Helpers for building OpenAPI [`PhaseAction`](crate::domain::api::openapi_gen::PhaseAction) values from wire stack/move models.

use std::collections::BTreeMap;

use crate::domain::api::convert::{
    WireMobilizationPlacements, layered_unit_stacks_on, phase_action_attacker_press, phase_action_attacker_retreat, phase_action_combat_move,
    phase_action_combat_move_disengaged, phase_action_commit_interceptors, phase_action_mobilization, phase_action_noncombat_move, phase_action_purchase,
    phase_action_resolve_combat, phase_action_select_aaa_casualties, phase_action_select_attacker_casualties, phase_action_select_attacker_submerge,
    phase_action_select_bombard_casualties, phase_action_select_bombardment, phase_action_select_defender_casualties, phase_action_select_defender_submerge,
    phase_action_select_strategic_bombing_aaa_casualties, phase_action_select_strategic_bombing_attacker_casualties,
    phase_action_select_strategic_bombing_defender_casualties, phase_action_stranded_aircraft_landing, purchases_from_units, unit_stacks_from_wire,
    unit_stacks_single, wire_stack_new,
};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::TerritoryId;
use crate::domain::combat::BattleKind;
use crate::domain::stack::BoardLayer;

pub use crate::domain::api::convert::{wire_stack_aircraft, wire_stack_carrier, wire_stack_new as wire_stack};

pub fn purchase(orders: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_purchase(purchases_from_units(orders))
}

pub fn purchase_orders(orders: openapi_gen::Purchases) -> openapi_gen::PhaseAction {
    phase_action_purchase(orders)
}

pub fn purchase_stacks(stacks: impl IntoIterator<Item = openapi_gen::UnitStack>) -> openapi_gen::PhaseAction {
    purchase(unit_stacks_from_wire(stacks))
}

pub fn purchase_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    purchase(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn combat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move(moves, Vec::new())
}

pub fn combat_move_disengaged(moves: Vec<openapi_gen::UnitMove>, disengaged_territories: Vec<u16>) -> openapi_gen::PhaseAction {
    phase_action_combat_move_disengaged(moves, Vec::new(), disengaged_territories)
}

pub fn combat_move_with_sbr(moves: Vec<openapi_gen::UnitMove>, strategic_bombing_moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_combat_move(moves, strategic_bombing_moves)
}

pub fn commit_interceptors(stacks: openapi_gen::TerritoryUnitStacks) -> openapi_gen::PhaseAction {
    phase_action_commit_interceptors(stacks)
}

pub fn commit_interceptors_empty() -> openapi_gen::PhaseAction {
    commit_interceptors(openapi_gen::TerritoryUnitStacks {
        additional_properties: BTreeMap::new(),
    })
}

pub fn commit_interceptor_at(territory: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::PhaseAction {
    let territory = territory.into().get().to_string();
    commit_interceptors(openapi_gen::TerritoryUnitStacks {
        additional_properties: BTreeMap::from([(territory, Box::new(unit_stacks_single(stack)))]),
    })
}

pub fn select_sbr_defender_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_defender_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_defender_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_defender_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_attacker_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_attacker_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_sbr_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_strategic_bombing_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_sbr_aaa_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_sbr_aaa_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn noncombat_move(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_noncombat_move(moves)
}

pub fn stranded_aircraft_landing(moves: Vec<openapi_gen::UnitMove>) -> openapi_gen::PhaseAction {
    phase_action_stranded_aircraft_landing(moves)
}

pub fn empty_stranded_aircraft_landing() -> openapi_gen::PhaseAction {
    stranded_aircraft_landing(Vec::new())
}

pub fn resolve_combat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    phase_action_resolve_combat(territory.into(), BattleKind::Regular)
}

pub fn resolve_combat_kind(territory: impl Into<TerritoryId>, kind: BattleKind) -> openapi_gen::PhaseAction {
    phase_action_resolve_combat(territory.into(), kind)
}

pub fn select_bombardment(selections: Vec<openapi_gen::BombardSelection>) -> openapi_gen::PhaseAction {
    phase_action_select_bombardment(selections)
}

pub fn bombard_selection(sea: impl Into<TerritoryId>, land: impl Into<TerritoryId>, stack: openapi_gen::UnitStack) -> openapi_gen::BombardSelection {
    openapi_gen::BombardSelection {
        sea: sea.into().get(),
        land: land.into().get(),
        stack: Box::new(stack),
    }
}

pub fn select_aaa_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_aaa_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_aaa_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_aaa_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_aaa_casualty_on(layer: BoardLayer, power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_aaa_casualties_on(layer, unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_submerge(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_submerge(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_attacker_submerge_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_attacker_submerge(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_submerge(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_defender_submerge(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_defender_submerge_stack(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_defender_submerge(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_defender_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_defender_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_defender_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_defender_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_bombard_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_bombard_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_bombard_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_bombard_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn select_attacker_casualties(stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(BoardLayer::Default, stacks))
}

pub fn select_attacker_casualties_on(layer: BoardLayer, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    phase_action_select_attacker_casualties(layered_unit_stacks_on(layer, stacks))
}

pub fn select_attacker_casualty(power: u16, unit: u16, count: u16) -> openapi_gen::PhaseAction {
    select_attacker_casualties(unit_stacks_single(wire_stack_new(power, unit, count)))
}

pub fn press() -> openapi_gen::PhaseAction {
    phase_action_attacker_press()
}

pub fn retreat(territory: impl Into<TerritoryId>) -> openapi_gen::PhaseAction {
    phase_action_attacker_retreat(Some(territory.into()))
}

pub fn retreat_in_place() -> openapi_gen::PhaseAction {
    phase_action_attacker_retreat(None)
}

pub fn mobilization(placements: WireMobilizationPlacements) -> openapi_gen::PhaseAction {
    phase_action_mobilization(placements, BTreeMap::new())
}

/// Place `stacks` on `territory` from the industrial complex in that same territory.
pub fn mobilization_on(territory: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    let territory = territory.into();
    mobilization_from(territory, territory, stacks)
}

/// Place `stacks` at `destination` produced by the industrial complex in `factory`.
pub fn mobilization_from(factory: impl Into<TerritoryId>, destination: impl Into<TerritoryId>, stacks: openapi_gen::UnitStacks) -> openapi_gen::PhaseAction {
    mobilization(BTreeMap::from([(factory.into(), BTreeMap::from([(destination.into(), stacks)]))]))
}

pub fn mobilization_with_structures(
    placements: WireMobilizationPlacements,
    structure_placements: BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> openapi_gen::PhaseAction {
    phase_action_mobilization(placements, structure_placements)
}

pub fn empty_purchase() -> openapi_gen::PhaseAction {
    phase_action_purchase(crate::domain::api::convert::empty_purchases())
}

pub fn empty_combat_move() -> openapi_gen::PhaseAction {
    combat_move(Vec::new())
}

pub fn empty_noncombat_move() -> openapi_gen::PhaseAction {
    noncombat_move(Vec::new())
}

pub fn empty_mobilization() -> openapi_gen::PhaseAction {
    mobilization(BTreeMap::new())
}
